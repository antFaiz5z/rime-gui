use std::{collections::BTreeMap, path::PathBuf, time::Duration};

mod catalog;
mod recovery;

use rime_gui_core::{
    TargetState,
    config::{ChangePlan, ConfigTarget, Field, Frontend, Scope},
    config_engine::{EngineCompiler, EngineIdentity},
    config_store::Store,
    config_yaml::{ConfigValue, PatchEdit},
    deployment::{DeploymentAdapter, DeploymentBook, DeploymentResult, DeploymentTicket},
};

pub struct Workbench {
    pub page: i32,
    pub section: i32,
    pub query: String,
    scope_filter: Option<Scope>,
    candidate_scope: Scope,
    collapsed: std::collections::BTreeSet<String>,
    list_example: Vec<String>,
    pub status: String,
    pub history: Vec<String>,
    pub directory: Option<PathBuf>,
    sample: Option<Sample>,
    busy: bool,
    recovery: recovery::Dialog,
}
type DraftEdits = BTreeMap<(Scope, String), PatchEdit>;

struct Sample {
    _fixture: tempfile::TempDir,
    store: Store,
    target: ConfigTarget,
    baseline: Option<ChangePlan>,
    plan: Option<ChangePlan>,
    deployments: DeploymentBook,
    sources: BTreeMap<String, String>,
    edits: DraftEdits,
    undo: Vec<DraftEdits>,
    redo: Vec<DraftEdits>,
    recovery_blocked: bool,
}
const NAMES: [&str; 2] = ["default.custom.yaml", "synthetic.custom.yaml"];
fn names() -> Vec<String> {
    NAMES.map(str::to_owned).into()
}
fn field(path: &str) -> Field {
    Field {
        path: path.into(),
        component: "synthetic".into(),
        inherits_global: true,
    }
}
impl Workbench {
    pub fn new(directory: Option<PathBuf>, sample_mode: bool) -> Result<Self, String> {
        let sample = if sample_mode {
            let fixture = tempfile::tempdir().map_err(|e| e.to_string())?;
            let root = fixture.path().join("user");
            std::fs::create_dir(&root).map_err(|e| e.to_string())?;
            std::fs::write(root.join(NAMES[0]), "patch:\n  menu/page_size: 5\n")
                .map_err(|e| e.to_string())?;
            let store =
                Store::open(&root, fixture.path().join("state")).map_err(|e| e.to_string())?;
            let target = ConfigTarget::new(&store, Frontend::Squirrel, "synthetic", "workbench")
                .map_err(|e| e.to_string())?;
            let plan =
                ChangePlan::capture(&store, target.clone(), &names()).map_err(|e| e.to_string())?;
            Some(Sample {
                _fixture: fixture,
                store,
                target,
                baseline: Some(plan.clone()),
                plan: Some(plan),
                deployments: DeploymentBook::default(),
                edits: BTreeMap::new(),
                undo: Vec::new(),
                redo: Vec::new(),
                recovery_blocked: false,
                sources: BTreeMap::from([(
                    "synthetic.schema.yaml".into(),
                    "schema:\n  schema_id: synthetic\n  name: Workbench\nmenu:\n  page_size: 5\n"
                        .into(),
                )]),
            })
        } else {
            None
        };
        Ok(Self {
            page: 3,
            section: 0,
            query: String::new(),
            scope_filter: None,
            candidate_scope: Scope::Schema,
            collapsed: Default::default(),
            list_example: vec!["匹配规则".into(), "转换规则".into()],
            status: if sample_mode {
                "隔离配置 · 尚未部署"
            } else {
                "尚无可部署的目标"
            }
            .into(),
            history: Vec::new(),
            directory,
            sample,
            busy: false,
            recovery: recovery::Dialog::default(),
        })
    }
    pub fn sample_mode(&self) -> bool {
        self.sample.is_some() || self.busy
    }
    pub fn state(&self) -> TargetState {
        TargetState::inspect(self.directory.as_deref())
    }
    pub fn target_title(&self) -> &str {
        if self.sample.is_some() || self.busy {
            "隔离配置 · 合成方案"
        } else {
            match self.state() {
                TargetState::NoTarget => "尚无可管理的输入法",
                TargetState::Unavailable => "无法访问配置目录",
                TargetState::PendingValidation => "目录可读，输入法待识别",
            }
        }
    }
    pub fn preview(&self) -> String {
        self.sample
            .as_ref()
            .and_then(|s| s.plan.as_ref())
            .map(|p| {
                p.preview()
                    .map(|c| {
                        format!(
                            "{}\n{}",
                            c.file,
                            String::from_utf8_lossy(c.after.as_deref().unwrap_or_default())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "尚无待应用的补丁".into())
    }
    pub fn draft_count(&self) -> i32 {
        self.sample
            .as_ref()
            .map_or(0, |sample| sample.edits.len() as i32)
    }
    fn setting_for_edit(&self, id: &str) -> Option<(Scope, Field)> {
        if let Some(setting) = catalog::metadata(id) {
            let scope = catalog::writable_scope(setting)?;
            return Some((
                self.write_scope(&setting.path, scope),
                catalog::field(setting),
            ));
        }
        match id {
            "menu/page_size" => Some((self.candidate_scope, field(id))),
            "menu/cycle" => Some((Scope::Schema, field("menu/page_down_cycle"))),
            "style/theme" => Some((Scope::Schema, field(id))),
            _ => None,
        }
    }

    fn write_scope(&self, path: &str, original: Scope) -> Scope {
        if path == "menu/page_size" {
            self.candidate_scope
        } else {
            original
        }
    }

    pub fn edit(&mut self, id: &str, value: ConfigValue) {
        let Some((scope, field)) = self.setting_for_edit(id) else {
            self.status = "此字段在当前目标上不可写".into();
            return;
        };
        if field.path == "menu/page_size" && !matches!(value, ConfigValue::Integer(1..=10)) {
            self.status = "每页候选数应为 1 到 10 的整数".into();
            return;
        }
        self.edit_scoped(scope, &field, PatchEdit::Set(value));
    }

    fn restore_inheritance(&mut self, id: &str) {
        if let Some((Scope::Schema, field)) = self.setting_for_edit(id)
            && field.inherits_global
        {
            self.edit_scoped(Scope::Schema, &field, PatchEdit::Inherit);
        }
    }

    fn edit_scoped(&mut self, scope: Scope, field: &Field, action: PatchEdit) {
        use rime_gui_core::config::ValueSource;
        let Some(sample) = self.sample.as_mut() else {
            self.status = "请先选择并验证管理目标".into();
            return;
        };
        if sample.recovery_blocked {
            return;
        }
        let Some(base) = sample.baseline.as_ref() else {
            self.status = "请重新读取隔离配置后编辑".into();
            return;
        };
        let key = (scope, field.path.clone());
        let baseline = base.inspect(scope, field, None).source;
        let unchanged = match (&baseline, &action) {
            (ValueSource::Explicit { value, .. }, PatchEdit::Set(new)) => value == new,
            (ValueSource::Inherited { .. } | ValueSource::Unset, PatchEdit::Inherit) => true,
            _ => false,
        };
        let mut edits = sample.edits.clone();
        if unchanged {
            edits.remove(&key);
        } else {
            edits.insert(key, action);
        }
        if edits == sample.edits {
            return;
        }
        match sample.install_drafts(edits) {
            Ok(previous) => {
                sample.undo.push(previous);
                sample.redo.clear();
                self.status = draft_status(&sample.edits).into();
            }
            Err(error) => self.status = error,
        }
    }

    fn transfer_history(&mut self, redo: bool) {
        let Some(sample) = self.sample.as_mut() else {
            return;
        };
        if sample.recovery_blocked {
            return;
        }
        let next = if redo {
            sample.redo.last()
        } else {
            sample.undo.last()
        };
        let Some(next) = next.cloned() else { return };
        match sample.install_drafts(next) {
            Ok(previous) => {
                if redo {
                    sample.redo.pop();
                    sample.undo.push(previous);
                } else {
                    sample.undo.pop();
                    sample.redo.push(previous);
                }
                self.status = draft_status(&sample.edits).into();
            }
            Err(error) => self.status = error,
        }
    }

    fn choose_option(&mut self, id: &str, index: i32) {
        let value = usize::try_from(index).ok().and_then(|index| {
            if let Some(setting) = catalog::metadata(id) {
                let catalog = rime_gui_core::settings_catalog::Catalog::bundled();
                catalog.options(id).get(index)?.typed_value(setting)
            } else if id == "style/theme" {
                Some(ConfigValue::String(
                    ["system", "light", "dark"].get(index)?.to_string(),
                ))
            } else {
                None
            }
        });
        if let Some(value) = value {
            self.edit(id, value);
        }
    }
    pub fn deploy(&mut self, action: i32) {
        let Some(sample) = self.sample.as_mut() else {
            self.status = "请先选择并验证管理目标".into();
            return;
        };
        if sample.recovery_blocked {
            return;
        }
        let result = (|| -> Result<(), String> {
            let (compiler, identity) = sample_compiler()?;
            if action != 2 {
                let plan = sample.plan.clone().ok_or("没有可用的配置计划")?;
                let valid = plan
                    .try_compile(&compiler, &identity, &sample.sources)
                    .map_err(|e| e.to_string())?;
                sample
                    .deployments
                    .apply(&sample.store, valid)
                    .map_err(|error| sample.recover_failed_write(error.to_string()))?;
                sample.recapture_saved()?;
            }
            if action != 1 {
                struct Accepted;
                impl DeploymentAdapter for Accepted {
                    fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                        DeploymentResult::Accepted
                    }
                }
                sample
                    .deployments
                    .request_saved(&sample.store, &sample.target, &mut Accepted)
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        })();
        self.status = match result {
            Ok(()) => {
                if action == 1 {
                    "隔离配置已保存".into()
                } else {
                    "模拟请求已受理 · 生效待确认".into()
                }
            }
            Err(e) => e,
        };
        self.history.push(self.status.clone());
    }

    fn restore(&mut self, review: recovery::Review) {
        let Some(sample) = self.sample.as_mut() else {
            return;
        };
        let token = review.maintenance;
        let result = (|| -> Result<(), String> {
            let plan = review.plan.ok_or("当前版本无法恢复")?;
            let (compiler, identity) = sample_compiler()?;
            let valid = plan
                .try_compile(&compiler, &identity, &sample.sources)
                .map_err(|error| error.to_string())?;
            sample
                .deployments
                .apply_maintenance(&token, &sample.store, valid)
                .map_err(|error| sample.recover_failed_write(error.to_string()))?;
            Ok(())
        })();
        self.status = match result {
            Ok(()) => {
                struct Unknown;
                impl DeploymentAdapter for Unknown {
                    fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                        DeploymentResult::Unknown
                    }
                }
                let deployment =
                    sample
                        .deployments
                        .finish_maintenance(&sample.store, token, true, &mut Unknown);
                match (sample.recapture_saved(), deployment) {
                    (Ok(()), Ok(_)) => "隔离配置已回滚 · 模拟部署生效未知".into(),
                    (Ok(()), Err(error)) => format!("隔离配置已回滚，部署请求失败：{error}"),
                    (Err(error), _) => error,
                }
            }
            Err(error) => match sample.deployments.cancel_maintenance(token) {
                Ok(()) => error,
                Err(cancel) => format!("{error} · 维护暂停需处理：{cancel}"),
            },
        };
        self.history.push(self.status.clone());
    }
}

fn sample_compiler() -> Result<(EngineCompiler, EngineIdentity), String> {
    let binary = std::env::var_os("RIME_GUI_TEST_DEPLOYER").ok_or("隔离试编译工具未配置")?;
    let version =
        std::env::var("RIME_GUI_TEST_ENGINE_VERSION").map_err(|_| "隔离试编译引擎版本待确认")?;
    let identity = EngineIdentity {
        version,
        modules: Vec::new(),
    };
    let compiler = EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(5))
        .map_err(|error| error.to_string())?;
    Ok((compiler, identity))
}

impl Sample {
    fn recover_failed_write(&mut self, error: String) -> String {
        match self.store.recover() {
            Ok(()) => error,
            Err(recovery) => {
                self.recovery_blocked = true;
                format!("{error} · 配置事务待恢复：{recovery}")
            }
        }
    }

    fn recapture_saved(&mut self) -> Result<(), String> {
        self.edits.clear();
        self.undo.clear();
        self.redo.clear();
        self.plan = None;
        self.baseline = None;
        let fresh = ChangePlan::capture(&self.store, self.target.clone(), &names())
            .map_err(|error| format!("配置已保存，重新读取失败：{error}"))?;
        self.baseline = Some(fresh.clone());
        self.plan = Some(fresh);
        Ok(())
    }

    fn install_drafts(&mut self, edits: DraftEdits) -> Result<DraftEdits, String> {
        let mut plan = self.baseline.clone().ok_or("需要重新读取当前配置")?;
        for ((scope, path), action) in &edits {
            plan.edit(*scope, &field(path), action)
                .map_err(|error| error.to_string())?;
        }
        self.plan = Some(plan);
        Ok(std::mem::replace(&mut self.edits, edits))
    }
}

fn draft_status(edits: &DraftEdits) -> &'static str {
    if edits.is_empty() {
        "没有待应用草稿"
    } else {
        "草稿未生效"
    }
}

use crate::{SettingRowData, WorkbenchWindow};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};

fn row(
    id: &str,
    title: &str,
    path: &str,
    kind: &str,
    value: &str,
    status: &str,
    editable: bool,
) -> SettingRowData {
    SettingRowData {
        id: id.into(),
        title: title.into(),
        path: path.into(),
        description: "".into(),
        status: status.into(),
        kind: kind.into(),
        depth: 1,
        value: value.into(),
        number: 5,
        checked: false,
        has_value: false,
        scope_choice: -1,
        can_inherit: false,
        expanded: true,
        editable,
        options: ModelRc::default(),
        option_index: 0,
        minimum: 1,
        maximum: 10,
    }
}
fn render(window: &WorkbenchWindow, state: &Workbench) {
    window.set_selected_page(state.page);
    window.set_active_section(state.section);
    if state.busy {
        window.set_task_status(state.status.as_str().into());
        window.set_deploy_enabled(false);
        return;
    }
    window.set_target_title(state.target_title().into());
    window.set_target_description(
        if state.sample_mode() {
            "隔离工作区，使用合成配置"
        } else {
            "当前目标尚未验证，配置操作不可用"
        }
        .into(),
    );
    window.set_sample_mode(state.sample_mode());
    window.set_has_selection(state.sample_mode() || state.directory.is_some());
    window.set_can_retry(
        state.state() == TargetState::Unavailable
            || state
                .sample
                .as_ref()
                .is_some_and(|sample| sample.plan.is_none() || sample.recovery_blocked),
    );
    window.set_draft_count(state.draft_count());
    window.set_preview_text(state.preview().into());
    window.set_task_status(state.status.as_str().into());
    window.set_history_text(state.history.join("\n").into());
    render_recovery(window, state);
    let can_apply = state
        .sample
        .as_ref()
        .is_some_and(|sample| sample.plan.is_some() && !sample.recovery_blocked);
    window.set_deploy_enabled(can_apply);
    window.set_can_undo(
        state
            .sample
            .as_ref()
            .is_some_and(|sample| !sample.undo.is_empty()),
    );
    window.set_can_redo(
        state
            .sample
            .as_ref()
            .is_some_and(|sample| !sample.redo.is_empty()),
    );
    window.set_search_active(!state.query.is_empty());
    window.set_scope_index(match state.scope_filter {
        None => 0,
        Some(Scope::Global) => 1,
        Some(Scope::Schema) => 2,
        Some(Scope::Frontend) => 3,
    });
    let all = state.page == 4 || !state.query.is_empty();
    let mut rows = if all {
        catalog::rows(state)
    } else {
        common_rows(state)
    };
    update_row_values(&mut rows, state);
    let mut collapsed_depth = None;
    rows.retain(|row| {
        if collapsed_depth.is_some_and(|depth| row.depth > depth) {
            return false;
        }
        collapsed_depth = (row.kind == "group" && !row.expanded).then_some(row.depth);
        true
    });
    window.set_rows(Rc::new(VecModel::from(rows)).into());
}

fn render_recovery(window: &WorkbenchWindow, state: &Workbench) {
    let dialog = &state.recovery;
    let versions = dialog
        .versions
        .iter()
        .map(|version| {
            if version.initial {
                "初始版本".into()
            } else {
                let kind = if version.kind == "manual" {
                    "手动备份"
                } else {
                    "变更前备份"
                };
                format!("{kind} · {}", version.id).into()
            }
        })
        .collect::<Vec<slint::SharedString>>();
    let selected = dialog
        .selection
        .and_then(|index| dialog.versions.get(index));
    window.set_versions(Rc::new(VecModel::from(versions)).into());
    window.set_selected_version(dialog.selection.map_or(-1, |index| index as i32));
    window.set_version_summary(
        selected
            .map_or_else(
                || "首次应用前将固定初始版本。".into(),
                |version| format!("版本 {} · {} 个受管文件", version.id, version.file_count),
            )
            .into(),
    );
    window.set_recovery_status(dialog.status.as_str().into());
    window.set_recovery_preview_open(dialog.review.is_some());
    window.set_recovery_preview(
        dialog
            .review
            .as_ref()
            .map_or("", |review| &review.text)
            .into(),
    );
    window.set_recovery_busy(state.busy);
    let available = state
        .sample
        .as_ref()
        .is_some_and(|sample| !sample.recovery_blocked);
    window.set_can_backup(available);
    window.set_can_review_recovery(available && selected.is_some());
    window.set_can_confirm_recovery(
        available
            && state.draft_count() == 0
            && dialog
                .review
                .as_ref()
                .is_some_and(|review| review.plan.is_some()),
    );
}

fn common_rows(state: &Workbench) -> Vec<SettingRowData> {
    let enabled = state.sample_mode();
    let mut rows = vec![
        row("menu", "候选菜单", "menu", "group", "", "", false),
        row(
            "menu/page_size",
            "每页候选数",
            "menu/page_size",
            "number",
            "5",
            "· 继承全局默认",
            enabled,
        ),
        row(
            "menu/cycle",
            "循环翻页",
            "menu/page_down_cycle",
            "bool",
            "false",
            "未设置",
            enabled,
        ),
        row("appearance", "外观与输入", "style", "group", "", "", false),
        row(
            "style/theme",
            "候选窗外观",
            "style/theme",
            "enum",
            "跟随系统",
            "未设置",
            enabled,
        ),
        row(
            "squirrel.style/font_face",
            "候选字体",
            "style/font_face",
            "readonly",
            "未确认",
            "只读",
            false,
        ),
        row(
            "schema/name",
            "方案标识",
            "schema/schema_id",
            "readonly",
            "synthetic",
            "只读 · 方案元信息",
            false,
        ),
        row(
            "engine/filters",
            "规则列表",
            "sample/rules",
            "list",
            "",
            "控件样本 · 仅保存在当前窗口",
            enabled,
        ),
        row("model", "模型和资源", "grammar", "group", "", "", false),
        row(
            "grammar/language",
            "候选排序使用的语言模型资源",
            "grammar/language",
            "readonly",
            "未检测到",
            "缺依赖",
            false,
        ),
    ];
    if let Some(example) = rows.iter_mut().find(|row| row.id == "engine/filters") {
        example.value = format!("{} 条规则", state.list_example.len()).into();
    }
    rows[4].options = Rc::new(VecModel::from(vec![
        "跟随系统".into(),
        "浅色".into(),
        "深色".into(),
    ]))
    .into();
    if state.section > 0 {
        let groups = match state.section {
            1 => &["menu"][..],
            2 => &["menu", "appearance"],
            3 => &["appearance"],
            _ => &[],
        };
        let mut keep = false;
        rows.retain(|row| {
            if row.kind == "group" {
                keep = groups.contains(&row.id.as_str());
            }
            keep
        });
    }
    rows
}

fn update_row_values(rows: &mut [SettingRowData], state: &Workbench) {
    use rime_gui_core::{config::ValueSource, settings_catalog::Catalog};
    for row in rows {
        if row.kind == "group" {
            row.expanded = !state.collapsed.contains(row.id.as_str());
            row.depth = 0;
            continue;
        }
        if row.id == "grammar/language" {
            row.depth = 2;
        }
        let Some(sample) = state.sample.as_ref() else {
            continue;
        };
        let Some(plan) = sample.plan.as_ref() else {
            row.editable = false;
            row.status = "只读 · 需重读".into();
            continue;
        };
        if sample.recovery_blocked {
            row.editable = false;
        }
        let setting = catalog::metadata(&row.id);
        let scope = state.write_scope(
            &row.path,
            setting
                .and_then(|metadata| metadata.editing_scope())
                .unwrap_or(Scope::Schema),
        );
        if row.path == "menu/page_size" && row.editable {
            row.scope_choice = if scope == Scope::Global { 0 } else { 1 };
        }
        let field = setting.map_or_else(|| field(&row.path), catalog::field);
        if scope == Scope::Frontend && !row.editable {
            continue;
        }
        let source = plan
            .inspect(scope, &field, sample.deployments.confirmed(&sample.target))
            .source;
        let value = match source {
            ValueSource::Explicit { value, .. } => {
                row.can_inherit = row.editable && scope == Scope::Schema && field.inherits_global;
                if row.editable {
                    row.status = "本级覆盖".into();
                }
                Some(value)
            }
            ValueSource::Inherited { value, .. } => {
                if row.editable {
                    row.status = "继承".into();
                }
                Some(value)
            }
            ValueSource::ReadOnly(reason) if setting.is_some() => {
                row.editable = false;
                row.kind = "readonly".into();
                row.status = "只读".into();
                row.description = reason.into();
                None
            }
            _ => None,
        };
        if let Some(value) = value {
            row.has_value = true;
            let wrong_type = match row.kind.as_str() {
                "number" => !matches!(value, ConfigValue::Integer(_)),
                "bool" => !matches!(value, ConfigValue::Bool(_)),
                "text" => !matches!(value, ConfigValue::String(_)),
                _ => false,
            };
            if wrong_type {
                row.editable = false;
                row.status = "只读 · 保留原值".into();
            }
            match &value {
                ConfigValue::Integer(n) => {
                    row.number = (*n).try_into().unwrap_or_default();
                    row.value = n.to_string().into();
                    if i32::try_from(*n).is_err() {
                        row.editable = false;
                        row.status = "只读 · 超出输入范围".into();
                    }
                }
                ConfigValue::Bool(v) => {
                    row.checked = *v;
                    row.value = v.to_string().into();
                }
                ConfigValue::String(s) => row.value = s.as_str().into(),
                ConfigValue::EmptyList => row.value = "[]".into(),
                ConfigValue::EmptyMap => row.value = "{}".into(),
            }
            if row.kind == "enum" {
                let index = setting
                    .and_then(|metadata| Catalog::bundled().selected_option(metadata, &value))
                    .or_else(|| {
                        (row.id == "style/theme")
                            .then(|| {
                                ["system", "light", "dark"]
                                    .iter()
                                    .position(|raw| *raw == row.value.as_str())
                            })
                            .flatten()
                    });
                row.option_index = index.map_or(-1, |index| index as i32);
            }
        }
        if sample.edits.contains_key(&(scope, field.path)) {
            row.status = "待修改".into();
        }
    }
}

pub fn bind(window: &WorkbenchWindow, state: Rc<RefCell<Workbench>>) {
    window.set_native_title_buttons(cfg!(target_os = "macos"));
    crate::window_chrome::observe_decoration(window);
    window.set_host_style(match env!("RIME_GUI_WORKBENCH_HOST") {
        "1" => 1,
        "2" => 2,
        _ => 0,
    });
    render(window, &state.borrow());
    macro_rules! handler {
        ($method:ident, $action:expr) => {{
            let weak = window.as_weak();
            let shared = state.clone();
            window.$method(move |value| {
                let mut state = shared.borrow_mut();
                ($action)(&mut state, value);
                if let Some(window) = weak.upgrade() {
                    render(&window, &state);
                }
            });
        }};
    }
    handler!(on_navigate, |s: &mut Workbench, value: i32| {
        s.page = value;
        s.section = 0;
    });
    handler!(on_section, |s: &mut Workbench, value: i32| {
        s.section = value;
    });
    handler!(
        on_search,
        |s: &mut Workbench, value: slint::SharedString| {
            s.query = value.trim().to_owned();
        }
    );
    handler!(on_filter_scope, |s: &mut Workbench, index: i32| {
        s.scope_filter = match index {
            1 => Some(Scope::Global),
            2 => Some(Scope::Schema),
            3 => Some(Scope::Frontend),
            _ => None,
        };
    });
    handler!(on_candidate_write_scope, |s: &mut Workbench, index: i32| {
        if !s.busy {
            s.candidate_scope = if index == 0 {
                Scope::Global
            } else {
                Scope::Schema
            };
        }
    });
    handler!(
        on_recovery_action,
        |s: &mut Workbench, action: slint::SharedString| {
            let Some(sample) = s.sample.as_mut() else {
                return;
            };
            let dialog = &mut s.recovery;
            let result = match action.as_str() {
                "open" | "refresh" => dialog.refresh(sample).map(|_| String::new()),
                "close" | "cancel-review" => dialog.close_review(sample).map(|_| String::new()),
                "backup" | "review" if sample.recovery_blocked => Err("请先恢复配置事务".into()),
                "backup" => recovery::backup(sample)
                    .and_then(|version| dialog.refresh(sample).map(|_| version))
                    .map(|version| format!("已备份已保存配置 · {}", version.id)),
                "review" => dialog.review(sample).map(|_| String::new()),
                _ => return,
            };
            dialog.status = result.unwrap_or_else(|error| error);
        }
    );
    handler!(on_recovery_select, |s: &mut Workbench, index: i32| {
        if let Some(sample) = s.sample.as_mut() {
            let dialog = &mut s.recovery;
            let selection = usize::try_from(index)
                .ok()
                .filter(|index| *index < dialog.versions.len());
            match dialog.close_review(sample) {
                Ok(()) => {
                    dialog.selection = selection;
                    dialog.status.clear();
                }
                Err(error) => dialog.status = error,
            }
        }
    });
    window.on_recovery_confirm({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            let review = {
                let mut state = shared.borrow_mut();
                if state.busy
                    || state.draft_count() > 0
                    || state.sample.is_none()
                    || !state
                        .recovery
                        .review
                        .as_ref()
                        .is_some_and(|review| review.plan.is_some())
                {
                    return;
                }
                state.recovery.review.take().unwrap()
            };
            start_job(&weak, &shared, move |job| job.restore(review));
        }
    });
    handler!(
        on_restore_inheritance,
        |s: &mut Workbench, id: slint::SharedString| {
            s.restore_inheritance(&id);
        }
    );
    window.on_draft_undo({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            let mut state = shared.borrow_mut();
            state.transfer_history(false);
            if let Some(window) = weak.upgrade() {
                render(&window, &state);
            }
        }
    });
    window.on_draft_redo({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            let mut state = shared.borrow_mut();
            state.transfer_history(true);
            if let Some(window) = weak.upgrade() {
                render(&window, &state);
            }
        }
    });
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_deploy(move |action| {
            start_job(&weak, &shared, move |job| job.deploy(action));
        });
    }
    handler!(
        on_toggle_group,
        |s: &mut Workbench, value: slint::SharedString| {
            if !s.collapsed.remove(value.as_str()) {
                s.collapsed.insert(value.to_string());
            }
        }
    );
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_change_number(move |id, value| {
            let mut state = shared.borrow_mut();
            state.edit(&id, ConfigValue::Integer(value.into()));
            if let Some(w) = weak.upgrade() {
                render(&w, &state);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_change_bool(move |id, value| {
            let mut state = shared.borrow_mut();
            state.edit(&id, ConfigValue::Bool(value));
            if let Some(w) = weak.upgrade() {
                render(&w, &state);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_select_option(move |id, value| {
            let mut state = shared.borrow_mut();
            state.choose_option(&id, value);
            if let Some(w) = weak.upgrade() {
                render(&w, &state);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_edit_text(move |id, value| {
            let mut state = shared.borrow_mut();
            state.edit(&id, ConfigValue::String(value.to_string()));
            if let Some(w) = weak.upgrade() {
                render(&w, &state);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_open_list(move |_| {
            if let Some(w) = weak.upgrade() {
                let current = shared.borrow();
                w.set_list_title("样本规则列表".into());
                w.set_list_value(current.list_example.join("\n").into());
            }
        });
    }
    handler!(
        on_save_list,
        |s: &mut Workbench, text: slint::SharedString| {
            if s.sample_mode() && !s.busy {
                s.list_example = text
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
    );
    {
        let weak = window.as_weak();
        window.on_inspect_field(move |id| {
            if let Some(w) = weak.upgrade() {
                if let Some(setting) = catalog::metadata(&id) {
                    w.set_inspector_title(setting.label.as_str().into());
                    w.set_inspector_description(catalog::inspector_details(setting).into());
                } else {
                    w.set_inspector_title(id.clone());
                    w.set_inspector_description("当前字段的来源、作用域及补丁".into());
                }
                w.set_inspector_open(true);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_clear_selection(move || {
            let mut s = shared.borrow_mut();
            if s.busy {
                return;
            }
            s.directory = None;
            s.sample = None;
            s.status = "尚无可管理的输入法".into();
            if let Some(w) = weak.upgrade() {
                render(&w, &s);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_retry(move || {
            let mut state = shared.borrow_mut();
            if let Some(sample) = state.sample.as_mut() {
                if sample.recovery_blocked {
                    state.status = match sample.store.recover() {
                        Ok(()) => {
                            sample.recovery_blocked = false;
                            "已恢复隔离配置事务".into()
                        }
                        Err(error) => format!("配置事务待恢复：{error}"),
                    };
                } else if sample.plan.is_none() {
                    state.status = match sample.recapture_saved() {
                        Ok(()) => "已重新读取隔离配置".into(),
                        Err(error) => error,
                    };
                }
            }
            if let Some(w) = weak.upgrade() {
                render(&w, &state);
            }
        });
    }
}

fn start_job(
    weak: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    run: impl FnOnce(&mut Workbench) + Send + 'static,
) {
    let mut state = shared.borrow_mut();
    if state.busy {
        return;
    }
    let Some(sample) = state.sample.take() else {
        return;
    };
    state.busy = true;
    state.status = "正在校验隔离配置…".into();
    if let Some(window) = weak.upgrade() {
        window.set_task_status(state.status.as_str().into());
        window.set_deploy_enabled(false);
        render_recovery(&window, &state);
        let rows = window.get_rows();
        let mut frozen = Vec::new();
        use slint::Model;
        for mut row in rows.iter() {
            row.editable = false;
            frozen.push(row);
        }
        window.set_rows(Rc::new(VecModel::from(frozen)).into());
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut job = Workbench::new(None, false).expect("未选择目标时无需读取文件");
        job.sample = Some(sample);
        run(&mut job);
        let _ = sender.send(job);
    });
    poll_job(receiver, weak.clone(), shared.clone());
}

fn poll_job(
    receiver: std::sync::mpsc::Receiver<Workbench>,
    window: slint::Weak<WorkbenchWindow>,
    state: Rc<RefCell<Workbench>>,
) {
    slint::Timer::single_shot(Duration::from_millis(20), move || {
        match receiver.try_recv() {
            Ok(job) => {
                let mut current = state.borrow_mut();
                current.sample = job.sample;
                current.busy = false;
                current.status = job.status;
                current.history.extend(job.history);
                let Workbench {
                    sample,
                    recovery,
                    status,
                    ..
                } = &mut *current;
                if let Some(sample) = sample
                    && recovery.review.is_none()
                {
                    recovery.status = recovery
                        .refresh(sample)
                        .err()
                        .unwrap_or_else(|| status.clone());
                }
                if let Some(window) = window.upgrade() {
                    render(&window, &current);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => poll_job(receiver, window, state),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                let mut current = state.borrow_mut();
                current.busy = false;
                current.status = "隔离配置任务已中止".into();
                if let Some(window) = window.upgrade() {
                    render(&window, &current);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_retains_real_plan_and_preview_does_not_write() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        let preview = state.preview();
        state.page = 0;
        state.page = 4;
        assert_eq!(state.preview(), preview);
        assert_eq!(state.draft_count(), 1);
        let sample = state.sample.as_ref().unwrap();
        assert!(!sample.store.root().join("synthetic.custom.yaml").exists());
    }
    #[test]
    fn sample_edits_keep_distinct_values_and_group_changes_preserve_drafts() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        state.edit("menu/cycle", ConfigValue::Bool(false));
        assert_eq!(state.draft_count(), 2);
        let preview = state.preview();
        assert!(preview.contains("page_size") && preview.contains("false"));
        state.collapsed.insert("menu".into());
        state.query = "中文搜索".into();
        assert_eq!(state.preview(), preview);
        let sample = state.sample.as_ref().unwrap();
        assert!(!sample.store.root().join("synthetic.custom.yaml").exists());
    }

    #[test]
    fn catalog_search_and_common_rows_share_the_same_draft() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        state.edit("engine-002", ConfigValue::Integer(8));
        assert_eq!(state.draft_count(), 1);
        let mut common = common_rows(&state);
        update_row_values(&mut common, &state);
        let current = common
            .iter()
            .find(|row| row.id == "menu/page_size")
            .unwrap();
        assert_eq!(current.number, 8);

        state.query = "menu/page_size".into();
        let mut found = catalog::rows(&state);
        update_row_values(&mut found, &state);
        let current = found.iter().find(|row| row.id == "engine-002").unwrap();
        assert_eq!(current.number, 8);
        assert_eq!(current.status, "待修改");

        state.query.clear();
        state.scope_filter = Some(Scope::Frontend);
        let frontend = catalog::rows(&state);
        assert!(
            frontend
                .iter()
                .any(|row| row.id == "squirrel.style/font_face")
        );
        assert!(frontend.iter().all(|row| !row.editable));
        assert!(!frontend.iter().any(|row| row.id.starts_with("weasel.")));
    }

    #[test]
    fn restoring_one_draft_keeps_other_dirty_fields() {
        let mut state = Workbench::new(None, true).unwrap();
        state.candidate_scope = Scope::Global;
        state.edit("menu/page_size", ConfigValue::Integer(6));
        state.edit("menu/cycle", ConfigValue::Bool(false));
        assert_eq!(state.draft_count(), 2);
        state.edit("menu/page_size", ConfigValue::Integer(5));
        assert_eq!(state.draft_count(), 1);
        assert!(!state.preview().contains("page_size"));
        assert!(state.preview().contains("false"));
        state.transfer_history(false);
        assert_eq!(state.draft_count(), 2);
        assert!(state.preview().contains("page_size"));
        state.transfer_history(true);
        assert_eq!(state.draft_count(), 1);
    }

    #[test]
    fn recovery_previews_initial_and_history_then_preserves_learning_data() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        let sample = state.sample.as_ref().unwrap();
        let manual = recovery::backup(sample).unwrap();
        assert!(manual.files[NAMES[1]].is_none(), "手动备份不包含草稿");
        let learning = sample.store.root().join("synthetic.userdb");
        std::fs::write(&learning, b"synthetic learning data").unwrap();

        state.deploy(1);
        assert_eq!(state.status, "隔离配置已保存");
        let sample = state.sample.as_mut().unwrap();
        state.recovery.refresh(sample).unwrap();
        let initial = state.recovery.selection.unwrap();
        assert!(state.recovery.versions[initial].initial);
        state.recovery.selection = state
            .recovery
            .versions
            .iter()
            .position(|version| version.id == manual.id);
        state.recovery.review(sample).unwrap();
        assert!(
            state
                .recovery
                .review
                .as_ref()
                .unwrap()
                .text
                .contains("page_size\": 7")
        );
        state.recovery.close_review(sample).unwrap();
        let before_restore = std::fs::read(sample.store.root().join(NAMES[1])).unwrap();

        state.recovery.selection = Some(initial);
        state.recovery.review(sample).unwrap();
        let review = state.recovery.review.take().unwrap();
        assert_eq!(
            std::fs::read(sample.store.root().join(NAMES[1])).unwrap(),
            before_restore
        );
        state.restore(review);
        assert_eq!(state.status, "隔离配置已回滚 · 模拟部署生效未知");
        let sample = state.sample.as_ref().unwrap();
        assert!(!sample.store.root().join(NAMES[1]).exists());
        assert_eq!(std::fs::read(learning).unwrap(), b"synthetic learning data");
        let previous = sample.store.versions().unwrap().remove(0);
        let saved = sample.store.load_snapshot(&previous.id).unwrap();
        assert_eq!(saved.files[NAMES[1]].as_ref(), Some(&before_restore));
    }

    #[test]
    fn unreadable_maintenance_journal_blocks_further_draft_changes() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        let preview = state.preview();
        let sample = state.sample.as_mut().unwrap();
        std::fs::write(
            sample._fixture.path().join("state/journal.json"),
            b"damaged",
        )
        .unwrap();
        let failure = sample.recover_failed_write("配置写入失败".into());
        assert!(failure.contains("配置事务待恢复"));
        state.edit("menu/page_size", ConfigValue::Integer(8));
        state.transfer_history(false);
        assert_eq!(state.preview(), preview);
        assert_eq!(state.draft_count(), 1);
    }

    #[test]
    fn two_layers_restore_inheritance_without_changing_confirmed_value() {
        use rime_gui_core::config::{EffectiveValue, ValueSource};
        let Some(executable) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let identity = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap(),
            modules: Vec::new(),
        };
        let compiler =
            EngineCompiler::new(executable.into(), identity.clone(), Duration::from_secs(6))
                .unwrap();
        let mut state = Workbench::new(None, true).unwrap();
        let sample = state.sample.as_mut().unwrap();
        let schema_path = sample.store.root().join(NAMES[1]);
        let original = b"# local override\npatch:\n  menu/page_size: 5\n  custom/unknown: 'keep'\n";
        std::fs::write(&schema_path, original).unwrap();
        sample
            .sources
            .insert("default.yaml".into(), "menu:\n  page_size: 5\n".into());
        sample.sources.insert("synthetic.schema.yaml".into(),
            "schema:\n  schema_id: synthetic\n  name: Workbench\nmenu:\n  __include: default:/menu\n".into());
        let initial = ChangePlan::capture(&sample.store, sample.target.clone(), &names()).unwrap();
        sample.baseline = Some(initial.clone());
        sample.plan = Some(initial.clone());
        let validated = initial
            .try_compile(&compiler, &identity, &sample.sources)
            .unwrap();
        let observed_yaml = validated.preview().compiled_yaml.clone();
        sample.deployments.apply(&sample.store, validated).unwrap();
        struct Confirmed(Option<String>);
        impl DeploymentAdapter for Confirmed {
            fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                DeploymentResult::Confirmed {
                    observed_yaml: self.0.take().unwrap(),
                }
            }
        }
        sample
            .deployments
            .request_saved(
                &sample.store,
                &sample.target,
                &mut Confirmed(Some(observed_yaml)),
            )
            .unwrap();

        state.candidate_scope = Scope::Global;
        state.edit("menu/page_size", ConfigValue::Integer(6));
        state.candidate_scope = Scope::Schema;
        state.edit("engine-002", ConfigValue::Integer(7));
        assert_eq!(state.draft_count(), 2);
        state.transfer_history(false);
        assert_eq!(state.draft_count(), 1);
        state.restore_inheritance("engine-002");

        let sample = state.sample.as_ref().unwrap();
        let field = field("menu/page_size");
        let plan = sample.plan.as_ref().unwrap();
        let inspected = plan.inspect(
            Scope::Schema,
            &field,
            sample.deployments.confirmed(&sample.target),
        );
        assert!(matches!(
            inspected.source,
            ValueSource::Inherited {
                value: ConfigValue::Integer(6),
                ..
            }
        ));
        assert_eq!(
            inspected.effective,
            EffectiveValue::Confirmed(Some(ConfigValue::Integer(5)))
        );
        assert_eq!(std::fs::read(&schema_path).unwrap(), original);
        let adjusted = plan
            .clone()
            .try_compile(&compiler, &identity, &sample.sources)
            .unwrap();
        assert_eq!(
            rime_gui_core::config_yaml::compiled_value(
                &adjusted.preview().compiled_yaml,
                &field.path
            )
            .unwrap(),
            Some(ConfigValue::Integer(6))
        );
        let schema_patch = plan.bytes(NAMES[1]).unwrap().unwrap();
        assert_eq!(
            schema_patch,
            b"# local override\npatch:\n  custom/unknown: 'keep'\n"
        );
    }

    #[test]
    fn unknown_enum_stays_raw_and_out_of_range_selection_does_not_write() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("style/theme", ConfigValue::String("future-theme".into()));
        let preview = state.preview();
        state.choose_option("style/theme", 999);
        assert_eq!(state.preview(), preview);
        let mut common = common_rows(&state);
        update_row_values(&mut common, &state);
        let appearance = common.iter().find(|row| row.id == "style/theme").unwrap();
        assert_eq!(appearance.option_index, -1);
        assert_eq!(appearance.value, "future-theme");
    }

    #[test]
    fn sample_submit_uses_transactions_and_does_not_confirm_simulated_deployment() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        state.deploy(0);
        assert!(state.status.contains("生效待确认"), "{}", state.status);
        assert_eq!(state.draft_count(), 0);
        let sample = state.sample.as_ref().unwrap();
        assert!(sample.store.initial().unwrap().is_some());
        let saved = std::fs::read_to_string(sample.store.root().join(NAMES[1])).unwrap();
        assert!(saved.contains("page_size") && saved.contains('7'));
        assert!(sample.deployments.confirmed(&sample.target).is_none());
    }

    #[test]
    fn sample_conflict_keeps_external_edit_and_local_draft() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut state = Workbench::new(None, true).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        let path = state.sample.as_ref().unwrap().store.root().join(NAMES[1]);
        let external = "patch:\n  menu/page_size: 9\n";
        std::fs::write(&path, external).unwrap();
        state.deploy(0);
        assert!(state.status.starts_with("发现外部修改"), "{}", state.status);
        assert_eq!(state.draft_count(), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
        state.deploy(0);
        assert!(state.status.starts_with("发现外部修改"), "{}", state.status);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    }

    #[test]
    fn missing_target_cannot_edit_or_deploy() {
        let mut state = Workbench::new(None, false).unwrap();
        state.edit("menu/page_size", ConfigValue::Integer(7));
        state.deploy(0);
        assert_eq!(state.draft_count(), 0);
        assert!(!state.status.contains("已保存"));
    }
}
