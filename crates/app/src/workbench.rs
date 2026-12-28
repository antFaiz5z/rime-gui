use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

mod about;
mod appearance;
mod automatic;
mod bindings;
mod catalog;
mod extensions;
mod guided;
mod installations;
mod learning;
mod live;
mod phrases;
mod platform_deployment;
mod recovery;
mod resources;
mod startup;
mod targets;

use rime_gui_core::{
    TargetState,
    config::{ChangePlan, ConfigTarget, Field, Frontend, Scope},
    config_engine::{EngineCompiler, EngineIdentity},
    config_store::Store,
    config_yaml::{ConfigValue, PatchEdit},
    deployment::{
        ConfirmedConfig, DeploymentAdapter, DeploymentBook, DeploymentResult, DeploymentTicket,
    },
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
    guided: guided::Editors,
    automatic: automatic::Automatic,
    active_auto: Option<Arc<AtomicBool>>,
    flight: Option<InFlightDraft>,
    saved_by_job: bool,
    deploy_issue: Option<&'static str>,
    phrases: phrases::Dialog,
    selected_dictionary: Option<String>,
    extension_review: Option<extensions::Review>,
    targets: targets::Picker,
    installations: installations::State,
    live: live::Live,
    platform_deployment: platform_deployment::State,
    resource_cancel: Option<Arc<AtomicBool>>,
}
type DraftEdits = BTreeMap<(Scope, String), PatchEdit>;

#[derive(Clone, Default)]
struct Draft {
    baseline: Option<ChangePlan>,
    plan: Option<ChangePlan>,
    edits: DraftEdits,
    undo: Vec<DraftEdits>,
    redo: Vec<DraftEdits>,
}

struct InFlightDraft {
    submitted: DraftEdits,
    draft: Draft,
    confirmed: Option<ConfirmedConfig>,
}

struct Sample {
    _fixture: tempfile::TempDir,
    store: Store,
    target: ConfigTarget,
    draft: Draft,
    deployments: DeploymentBook,
    sources: BTreeMap<String, String>,
    recovery_blocked: bool,
    resource_review: Option<resources::Review>,
    learning: learning::Learning,
    extensions: Option<extensions::Fixture>,
}
const NAMES: [&str; 3] = [
    "default.custom.yaml",
    "synthetic.custom.yaml",
    "squirrel.custom.yaml",
];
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
            std::fs::write(
                root.join(NAMES[0]),
                "patch:\n  menu/page_size: 5\n  schema_list:\n    - schema: synthetic\n",
            )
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
                draft: Draft::new(plan),
                deployments: DeploymentBook::default(),
                recovery_blocked: false,
                resource_review: None,
                learning: learning::Learning::default(),
                extensions: extensions::Fixture::selected(),
                sources: guided::sample_sources(),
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
            guided: guided::Editors::default(),
            automatic: automatic::Automatic::default(),
            active_auto: None,
            flight: None,
            saved_by_job: false,
            deploy_issue: None,
            phrases: phrases::Dialog::default(),
            selected_dictionary: None,
            extension_review: None,
            targets: targets::Picker::default(),
            installations: installations::State::default(),
            live: live::Live::default(),
            platform_deployment: platform_deployment::State::default(),
            resource_cancel: None,
        })
    }

    fn draft(&self) -> Option<&Draft> {
        self.sample
            .as_ref()
            .map(|sample| &sample.draft)
            .or_else(|| self.flight.as_ref().map(|flight| &flight.draft))
    }

    fn draft_for_edit(&mut self) -> Option<&mut Draft> {
        if let Some(sample) = self.sample.as_mut() {
            return (!sample.recovery_blocked).then_some(&mut sample.draft);
        }
        self.flight.as_mut().map(|flight| &mut flight.draft)
    }

    fn changed_draft(&mut self) {
        let has_drafts = self.draft_count() > 0;
        if !self.busy {
            self.status = if has_drafts {
                "草稿未生效"
            } else {
                "没有待应用草稿"
            }
            .into();
        }
        self.automatic.edited(Instant::now(), has_drafts);
    }
    pub fn sample_mode(&self) -> bool {
        self.sample.is_some() || self.busy
    }
    fn frontend_tasks_busy(&self) -> bool {
        self.live.busy || self.platform_deployment.busy()
    }
    fn clear_selection(&mut self) {
        if self.busy
            || self.live.busy
            || self.platform_deployment.busy()
            || self.live.draft_count() > 0
        {
            return;
        }
        self.directory = None;
        self.targets.clear();
        self.platform_deployment.clear();
        self.live = live::Live::default();
        self.sample = None;
        self.automatic.set_enabled(false, false);
        self.recovery = recovery::Dialog::default();
        self.guided = guided::Editors::default();
        self.status = "尚无可管理的输入法".into();
    }
    pub fn state(&self) -> TargetState {
        TargetState::inspect(self.directory.as_deref())
    }
    pub fn target_title(&self) -> &str {
        if self.sample.is_some() || self.busy {
            "隔离配置 · 合成方案"
        } else if let Some(target) = self.targets.selected() {
            targets::name(target.frontend)
        } else if self.targets.has_entries() && self.directory.is_none() {
            "选择输入法"
        } else {
            match self.state() {
                TargetState::NoTarget => "尚无可管理的输入法",
                TargetState::Unavailable => "无法访问配置目录",
                TargetState::PendingValidation => "目录可读，输入法待识别",
            }
        }
    }
    pub fn preview(&self) -> String {
        if let Some(preview) = self.live.preview() {
            return preview.into();
        }
        self.draft()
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
        self.draft()
            .map_or(self.live.draft_count(), |draft| draft.edits.len() as i32)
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
        if let Err(error) = self.install_edits([(scope, field.clone(), action)]) {
            self.status = error;
        }
    }

    fn install_edits(
        &mut self,
        changes: impl IntoIterator<Item = (Scope, Field, PatchEdit)>,
    ) -> Result<(), String> {
        use rime_gui_core::config::ValueSource;
        if self.removal_in_progress() {
            return Err("当前实例正在等待卸载复检，请先完成或取消核验。".into());
        }
        let Some(draft) = self.draft_for_edit() else {
            return Err(if self.sample.is_some() {
                "请先恢复配置事务"
            } else {
                "请先选择并验证管理目标"
            }
            .into());
        };
        let Some(base) = draft.baseline.as_ref() else {
            return Err("请重新读取隔离配置后编辑".into());
        };
        let mut edits = draft.edits.clone();
        for (scope, field, action) in changes {
            let key = (scope, field.path.clone());
            let baseline = base.inspect(scope, &field, None).source;
            let unchanged = match (&baseline, &action) {
                (ValueSource::Explicit { value, .. }, PatchEdit::Set(new)) => value == new,
                (ValueSource::Inherited { .. } | ValueSource::Unset, PatchEdit::Inherit) => true,
                _ => false,
            };
            if unchanged {
                edits.remove(&key);
            } else {
                edits.insert(key, action);
            }
        }
        if edits != draft.edits {
            let previous = draft.install(edits)?;
            draft.undo.push(previous);
            draft.redo.clear();
            self.changed_draft();
        }
        Ok(())
    }

    fn removal_in_progress(&self) -> bool {
        self.targets
            .selected()
            .is_some_and(|target| self.installations.locks_target(target))
    }

    fn transfer_history(&mut self, redo: bool) {
        let Some(draft) = self.draft_for_edit() else {
            return;
        };
        let next = if redo {
            draft.redo.last()
        } else {
            draft.undo.last()
        };
        let Some(next) = next.cloned() else { return };
        match draft.install(next) {
            Ok(previous) => {
                if redo {
                    draft.redo.pop();
                    draft.undo.push(previous);
                } else {
                    draft.undo.pop();
                    draft.redo.push(previous);
                }
                self.changed_draft();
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
        self.deploy_with_cancel(action, None);
    }

    fn deploy_with_cancel(&mut self, action: i32, cancelled: Option<&AtomicBool>) {
        let Some(sample) = self.sample.as_mut() else {
            self.status = "请先选择并验证管理目标".into();
            return;
        };
        if sample.recovery_blocked {
            return;
        }
        if action != 2 && extensions::blocked_deployment(sample) {
            self.status = "扩展样本只验证引用草稿。撤销样本引用后可应用其余配置。".into();
            self.deploy_issue = Some("自动部署已暂停 · 扩展样本待处理");
            return;
        }
        let result = (|| -> Result<(), String> {
            if action != 2 {
                let (compiler, identity) = sample_compiler()?;
                let plan = sample.draft.plan.clone().ok_or("没有可用的配置计划")?;
                let valid = plan
                    .try_compile_with_frontend(
                        &compiler,
                        &identity,
                        &sample.sources,
                        appearance::VERIFIED_FIELDS,
                    )
                    .map_err(|e| e.to_string())?;
                if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                    return Err("写入前已取消自动部署，草稿保留".into());
                }
                sample
                    .deployments
                    .apply(&sample.store, valid)
                    .map_err(|error| sample.recover_failed_write(error.to_string()))?;
                self.saved_by_job = true;
                sample.recapture_saved()?;
            }
            if action != 1 {
                struct Accepted;
                impl DeploymentAdapter for Accepted {
                    fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                        DeploymentResult::Accepted
                    }
                }
                let ticket = sample
                    .deployments
                    .request_saved(&sample.store, &sample.target, &mut Accepted)
                    .map_err(|e| e.to_string())?;
                // 隔离样本只能确认请求，不具备真实前端的生效证据。
                sample
                    .deployments
                    .complete(&ticket, DeploymentResult::Unknown);
                self.deploy_issue = Some("自动部署已暂停 · 生效待确认");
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
            Err(e) => {
                self.deploy_issue = Some("自动部署已暂停 · 请处理任务错误");
                e
            }
        };
        self.history.push(self.status.clone());
    }

    fn restore(&mut self, review: recovery::Review) {
        let Some(sample) = self.sample.as_mut() else {
            return;
        };
        let token = review.maintenance;
        let completed = if review.importing {
            "隔离配置已导入"
        } else {
            "隔离配置已回滚"
        };
        let result = (|| -> Result<(), String> {
            let plan = review.plan.ok_or("当前版本无法恢复")?;
            let (compiler, identity) = sample_compiler()?;
            let valid = plan
                .try_compile_with_frontend(
                    &compiler,
                    &identity,
                    &sample.sources,
                    appearance::VERIFIED_FIELDS,
                )
                .map_err(|error| error.to_string())?;
            sample
                .deployments
                .apply_maintenance(&token, &sample.store, valid)
                .map_err(|error| sample.recover_failed_write(error.to_string()))?;
            Ok(())
        })();
        self.status = match result {
            Ok(()) => {
                self.saved_by_job = true;
                self.deploy_issue = Some("自动部署已暂停 · 生效待确认");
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
                    (Ok(()), Ok(_)) => format!("{completed} · 模拟部署生效未知"),
                    (Ok(()), Err(error)) => format!("{completed}，部署请求失败：{error}"),
                    (Err(error), _) => error,
                }
            }
            Err(error) => {
                self.deploy_issue = Some("自动部署已暂停 · 请处理维护错误");
                match sample.deployments.cancel_maintenance(token) {
                    Ok(()) => error,
                    Err(cancel) => format!("{error} · 维护暂停需处理：{cancel}"),
                }
            }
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
        self.draft = Draft::default();
        let fresh = ChangePlan::capture(&self.store, self.target.clone(), &names())
            .map_err(|error| format!("配置已保存，重新读取失败：{error}"))?;
        self.draft = Draft::new(fresh);
        Ok(())
    }
}

impl Draft {
    fn new(plan: ChangePlan) -> Self {
        Self {
            baseline: Some(plan.clone()),
            plan: Some(plan),
            ..Self::default()
        }
    }

    fn install(&mut self, edits: DraftEdits) -> Result<DraftEdits, String> {
        let mut plan = self.baseline.clone().ok_or("需要重新读取当前配置")?;
        for ((scope, path), action) in &edits {
            plan.edit(*scope, &field(path), action)
                .map_err(|error| error.to_string())?;
        }
        self.plan = Some(plan);
        Ok(std::mem::replace(&mut self.edits, edits))
    }
}

impl InFlightDraft {
    fn rebase(&self, edits: &DraftEdits) -> DraftEdits {
        use rime_gui_core::config::ValueSource;
        let mut remaining = DraftEdits::new();
        for (key, action) in edits {
            if self.submitted.get(key) != Some(action) {
                remaining.insert(key.clone(), action.clone());
            }
        }
        for (scope, path) in self
            .submitted
            .keys()
            .filter(|key| !edits.contains_key(*key))
        {
            // 写入期间恢复旧值时，原基线中的显式覆盖与继承状态都需要保留。
            let original = self
                .draft
                .baseline
                .as_ref()
                .map(|baseline| baseline.inspect(*scope, &field(path), None).source);
            let action = match original {
                Some(ValueSource::Explicit { value, .. }) => PatchEdit::Set(value),
                _ => PatchEdit::Inherit,
            };
            remaining.insert((*scope, path.clone()), action);
        }
        remaining
    }

    fn merge(self, sample: &mut Sample, saved: bool) -> Result<(), String> {
        if saved {
            let edits = self.rebase(&self.draft.edits);
            let undo = self
                .draft
                .undo
                .iter()
                .map(|steps| self.rebase(steps))
                .collect();
            let redo = self
                .draft
                .redo
                .iter()
                .map(|steps| self.rebase(steps))
                .collect();
            if edits.is_empty() {
                return Ok(());
            }
            if let Err(error) = sample.draft.install(edits.clone()) {
                sample.draft.edits = edits;
                return Err(format!("新草稿已保留，请重新读取配置：{error}"));
            }
            sample.draft.undo = undo;
            sample.draft.redo = redo;
        } else {
            let mut previous = std::mem::take(&mut sample.draft.undo);
            previous.extend(self.draft.undo);
            sample.draft.baseline = self.draft.baseline;
            sample.draft.plan = self.draft.plan;
            sample.draft.edits = self.draft.edits;
            sample.draft.undo = previous;
            if sample.draft.edits != self.submitted || !self.draft.redo.is_empty() {
                sample.draft.redo = self.draft.redo;
            }
        }
        Ok(())
    }
}

use crate::{AboutComponentData, SettingRowData, WorkbenchWindow};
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
    startup::render(window, state);
    window.set_selected_page(state.page);
    window.set_active_section(state.section);
    window.set_target_title(state.target_title().into());
    window.set_target_description(
        if state.sample_mode() {
            "隔离工作区，使用合成配置"
        } else if state.live.ready() {
            "所选前端设置可在常用配置或全部配置查看。"
        } else if state.live.busy
            || state
                .targets
                .selected()
                .is_some_and(|target| live::supported(target.frontend))
        {
            &state.status
        } else if let Some(target) = state.targets.selected() {
            rime_gui_core::frontend_deploy::guidance(target.frontend)
        } else {
            "请选择输入法并核对安装实例。"
        }
        .into(),
    );
    window.set_sample_mode(state.sample_mode());
    window.set_settings_available(state.sample_mode() || state.live.ready());
    window.set_has_selection(state.sample_mode() || state.directory.is_some());
    window.set_live_recovery_required(state.live.recovery_needed);
    window.set_can_retry(
        !state.frontend_tasks_busy()
            && !state.targets.loading
            && (state.live.recovery_needed
                || state.live.draft_count() == 0
                    && (state.state() == TargetState::Unavailable
                        || (!state.live.ready()
                            && state
                                .targets
                                .selected()
                                .is_some_and(|target| live::supported(target.frontend)))
                        || state.sample.as_ref().is_some_and(|sample| {
                            sample.draft.plan.is_none() || sample.recovery_blocked
                        }))),
    );
    window.set_draft_count(state.draft_count());
    window.set_preview_text(state.preview().into());
    window.set_task_status(state.status.as_str().into());
    window.set_history_text(state.history.join("\n").into());
    window.set_auto_enabled(state.automatic.enabled);
    window.set_auto_status(state.automatic.status(state.busy).into());
    window.set_auto_available(
        state.sample_mode()
            && std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_some()
            && std::env::var_os("RIME_GUI_TEST_ENGINE_VERSION").is_some(),
    );
    render_recovery(window, state);
    render_about(window, state);
    window.set_resource_rows(Rc::new(VecModel::from(resources::rows(state))).into());
    resources::render(window, state);
    extensions::render(window, state);
    targets::render(window, state);
    installations::render(window, state);
    learning::render(window, state);
    let can_apply = state.sample.as_ref().is_some_and(|sample| {
        sample.draft.plan.is_some()
            && !sample.recovery_blocked
            && state.recovery.review.is_none()
            && !extensions::blocked_deployment(sample)
    });
    let platform_deploy = state.targets.selected().is_some_and(|target| {
        platform_deployment::State::available(target)
            && !(target.frontend == Frontend::IBus && state.live.ready())
    });
    let platform_observation = state
        .targets
        .selected()
        .is_some_and(platform_deployment::State::observation_available);
    window.set_platform_deploy_only(platform_deploy);
    window.set_platform_deploy_manual(
        platform_deploy
            && state
                .targets
                .selected()
                .is_some_and(|target| target.frontend == Frontend::IBus),
    );
    window.set_deploy_enabled(
        !state.frontend_tasks_busy()
            && (can_apply
                || !state.targets.loading
                    && !state.removal_in_progress()
                    && (state.live.can_deploy()
                        || platform_deploy && !state.platform_deployment.busy())),
    );
    window.set_deploy_observation_available(state.live.ready() || platform_observation);
    window.set_can_undo(
        state.live.can_undo() && !state.targets.loading
            || state.draft().is_some_and(|draft| !draft.undo.is_empty()),
    );
    window.set_can_redo(
        state.live.can_redo() && !state.targets.loading
            || state.draft().is_some_and(|draft| !draft.redo.is_empty()),
    );
    window.set_search_active(!state.query.is_empty());
    window.set_scope_index(match state.scope_filter {
        None => 0,
        Some(Scope::Global) => 1,
        Some(Scope::Schema) => 2,
        Some(Scope::Frontend) => 3,
    });
    let all = state.page == 4 || !state.query.is_empty();
    let mut rows = if !state.sample_mode() {
        state.live.rows(
            state.page,
            state.section,
            state.scope_filter,
            &state.query,
            !state.targets.loading && !state.removal_in_progress(),
        )
    } else if all {
        catalog::rows(state)
    } else {
        common_rows(state)
    };
    if state.sample_mode() {
        update_row_values(&mut rows, state);
    }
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

fn render_about(window: &WorkbenchWindow, state: &Workbench) {
    window.set_about_read_time(state.targets.version_read_at().into());
    let plan = state.draft().and_then(|draft| draft.plan.as_ref());
    let target = plan.map(ChangePlan::target);
    let discovered = state.targets.version_target();
    let frontend = target
        .map(|target| target.frontend)
        .or_else(|| discovered.map(|target| target.frontend));
    let confirmed = state
        .sample
        .as_ref()
        .and_then(|sample| sample.deployments.confirmed(&sample.target))
        .or_else(|| {
            state
                .flight
                .as_ref()
                .and_then(|flight| flight.confirmed.as_ref())
        });
    let pending = state.draft_count() > 0
        || state.busy
        || state.sample.as_ref().is_some_and(|sample| {
            sample.deployments.status(&sample.target)
                != Some(rime_gui_core::deployment::DeploymentStatus::Confirmed)
        });
    let mut components = about::components(frontend);
    extensions::fill_about(state, &mut components);
    if let Some(target) = discovered {
        targets::fill_about(target, state.targets.version_evidence(), &mut components);
    }
    window.set_about_version_summary(about::version_summary(&components).into());
    components.sort_by_key(about::component_group);
    let mut previous_group = None;
    let rows = components
        .into_iter()
        .map(|row| {
            let group = about::component_group(&row);
            let heading = if previous_group == Some(group) {
                ""
            } else {
                ["前端与引擎", "原生插件", "配方与工具", "脚本与模型"][group]
            };
            previous_group = Some(group);
            AboutComponentData {
                group: heading.into(),
                name: row.name.into(),
                version: row.version.into(),
                evidence: row.evidence.into(),
                project: row.project,
            }
        })
        .collect::<Vec<_>>();
    window.set_about_components(Rc::new(VecModel::from(rows)).into());
    window.set_about_tool_shortcuts(about::tool_shortcuts().into());
    window.set_about_input_shortcuts(
        target
            .map_or_else(
                || "尚无已验证目标，输入法快捷键生效待确认。".into(),
                |target| about::input_shortcuts(target, confirmed, pending),
            )
            .into(),
    );
}

fn render_recovery(window: &WorkbenchWindow, state: &Workbench) {
    let dialog = &state.recovery;
    let history = state.live.versions().unwrap_or(&dialog.versions);
    let versions = history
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
    let selected = dialog.selection.and_then(|index| history.get(index));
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
    window.set_recovery_preview_open(state.live.recovery().is_some() || dialog.review.is_some());
    window.set_recovery_preview(
        state
            .live
            .recovery()
            .unwrap_or_else(|| dialog.review.as_ref().map_or("", |review| &review.text))
            .into(),
    );
    window.set_recovery_busy(state.busy || state.live.busy);
    let available = state
        .sample
        .as_ref()
        .is_some_and(|sample| !sample.recovery_blocked);
    let live_available = state.live.ready() && !state.live.busy && !state.live.recovery_needed;
    window.set_can_backup(available || live_available);
    window.set_can_export_package(available || live_available);
    window.set_can_import_package(available || live_available);
    window.set_importing_recovery(
        state.live.importing()
            || dialog
                .review
                .as_ref()
                .is_some_and(|review| review.importing),
    );
    window.set_can_review_recovery((available || live_available) && selected.is_some());
    window.set_can_confirm_recovery(
        state.draft_count() == 0
            && (live_available && state.live.recovery().is_some()
                || available
                    && dialog
                        .review
                        .as_ref()
                        .is_some_and(|review| review.plan.is_some())),
    );
}

fn common_rows(state: &Workbench) -> Vec<SettingRowData> {
    let enabled = state.sample_mode();
    let guided = enabled && !state.busy;
    match state.section {
        0 => vec![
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
            row(
                "guide/menu",
                "候选选择键和标签",
                "menu",
                "list",
                "预览候选位置",
                "方案",
                guided,
            ),
        ],
        1 => {
            let mut theme = row(
                "style/theme",
                "候选窗外观",
                "style/theme",
                "enum",
                "跟随系统",
                "未设置",
                enabled,
            );
            theme.options = Rc::new(VecModel::from(vec![
                "跟随系统".into(),
                "浅色".into(),
                "深色".into(),
            ]))
            .into();
            vec![
                row("appearance", "候选窗外观", "style", "group", "", "", false),
                theme,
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
                    "guide/appearance",
                    "候选窗布局与配色",
                    "preset_color_schemes",
                    "list",
                    "编辑候选主题",
                    "平台前端",
                    guided,
                ),
            ]
        }
        2 => vec![
            row("input", "拼写与输入", "speller", "group", "", "", false),
            row(
                "engine-042",
                "拼写规则",
                "speller/algebra",
                "list",
                "编辑规则",
                "方案",
                guided,
            ),
            row(
                "guide/dictionary",
                "词典加载与用户学习",
                "translator",
                "list",
                "配置词典",
                "方案",
                guided,
            ),
            row(
                "engine/filters",
                "样本规则列表",
                "sample/rules",
                "list",
                &format!("{} 条规则", state.list_example.len()),
                "控件样本 · 仅保存在当前窗口",
                enabled,
            ),
        ],
        3 => vec![
            row("keys", "按键与切换", "key_binder", "group", "", "", false),
            row(
                "engine-121",
                "按键绑定与冲突",
                "key_binder/bindings",
                "list",
                "编辑规则",
                "方案",
                guided,
            ),
        ],
        4 => vec![
            row(
                "symbols",
                "转换与标点",
                "punctuator",
                "group",
                "",
                "",
                false,
            ),
            row(
                "guide/opencc",
                "繁简与区域转换",
                "engine/filters",
                "list",
                "配置转换",
                "方案",
                guided,
            ),
        ],
        _ => Vec::new(),
    }
}

fn update_row_values(rows: &mut [SettingRowData], state: &Workbench) {
    use rime_gui_core::{config::ValueSource, settings_catalog::Catalog};
    for row in rows {
        if row.kind == "group" {
            row.expanded = !state.collapsed.contains(row.id.as_str());
            row.depth = 0;
            continue;
        }
        let Some(draft) = state.draft() else {
            continue;
        };
        let Some(plan) = draft.plan.as_ref() else {
            row.editable = false;
            row.status = "只读 · 需重读".into();
            continue;
        };
        if state
            .sample
            .as_ref()
            .is_some_and(|sample| sample.recovery_blocked)
        {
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
        let source = plan.inspect(scope, &field, None).source;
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
                ConfigValue::List(items) => row.value = format!("{} 项", items.len()).into(),
                ConfigValue::Map(items) => row.value = format!("{} 个键", items.len()).into(),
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
        if draft.edits.contains_key(&(scope, field.path)) {
            row.status = "待修改".into();
        }
    }
}

pub fn bind(window: &WorkbenchWindow, state: Rc<RefCell<Workbench>>) {
    if !state.borrow().sample_mode() && startup::first_prompt() {
        window.invoke_show_startup_prompt();
    }
    window.set_native_title_buttons(cfg!(target_os = "macos"));
    crate::window_chrome::observe_decoration(window);
    window.set_host_style(match env!("RIME_GUI_WORKBENCH_HOST") {
        "1" => 1,
        "2" => 2,
        _ => 0,
    });
    render(window, &state.borrow());
    guided::bind(window, &state);
    window.on_about_project_url(|id| about::project_url(id).unwrap_or_default().into());
    window.on_about_refresh({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            if shared.borrow().sample_mode() {
                if let Some(window) = weak.upgrade() {
                    startup::render(&window, &shared.borrow());
                    render_about(&window, &shared.borrow());
                }
            } else {
                targets::refresh_versions(&weak, &shared);
            }
        }
    });
    window.on_auto_wake({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            let weak = weak.clone();
            let shared = shared.clone();
            slint::Timer::single_shot(Duration::ZERO, move || arm_automatic(weak, shared));
        }
    });
    macro_rules! handler {
        ($method:ident, $action:expr) => {{
            let weak = window.as_weak();
            let shared = state.clone();
            window.$method(move |value| {
                let mut state = shared.borrow_mut();
                ($action)(&mut state, value);
                drop(state);
                refresh_and_schedule(&weak, &shared);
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
    resources::bind(window, state.clone());
    extensions::bind(window, state.clone());
    targets::bind(window, state.clone());
    installations::bind(window, state.clone());
    learning::bind(window, state.clone());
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
    handler!(on_auto_set, |s: &mut Workbench, enabled: bool| {
        if enabled
            && (!s.sample_mode()
                || std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none()
                || std::env::var_os("RIME_GUI_TEST_ENGINE_VERSION").is_none())
        {
            return;
        }
        s.automatic.set_enabled(enabled, s.draft_count() > 0);
        if !enabled && let Some(flag) = &s.active_auto {
            flag.store(true, Ordering::Release);
        }
    });
    window.on_recovery_action({
        let weak = window.as_weak();
        let shared = state.clone();
        move |action| {
            if !shared.borrow().sample_mode() {
                live::recovery_action(&weak, &shared, &action);
                return;
            }
            let mut s = shared.borrow_mut();
            let Workbench {
                sample,
                recovery: dialog,
                automatic,
                ..
            } = &mut *s;
            let Some(sample) = sample.as_mut() else {
                return;
            };
            if action == "review" || action == "import" {
                automatic.deadline = None;
            }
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
            drop(s);
            refresh_and_schedule(&weak, &shared);
        }
    });
    handler!(on_recovery_select, |s: &mut Workbench, index: i32| {
        if s.live.ready() && !s.live.busy {
            s.live.cancel_recovery();
            s.recovery.selection = usize::try_from(index).ok().filter(|index| {
                s.live
                    .versions()
                    .is_some_and(|versions| *index < versions.len())
            });
            s.recovery.status.clear();
        }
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
    window.on_recovery_package({
        let weak = window.as_weak();
        let shared = state.clone();
        move |path, policy, importing| {
            if !shared.borrow().sample_mode() {
                live::package_action(
                    &weak,
                    &shared,
                    PathBuf::from(path.as_str()),
                    policy,
                    importing,
                );
                return;
            }
            let mut state = shared.borrow_mut();
            let Workbench {
                sample,
                recovery,
                automatic,
                ..
            } = &mut *state;
            let Some(sample) = sample.as_mut().filter(|sample| !sample.recovery_blocked) else {
                return;
            };
            let path = std::path::Path::new(path.as_str());
            let result = if importing {
                automatic.deadline = None;
                recovery
                    .import_package(sample, path, policy == 1)
                    .map(|()| "配置包差异已生成".into())
            } else {
                let version = recovery
                    .selection
                    .and_then(|index| recovery.versions.get(index));
                let revision = if policy == 1 {
                    version.map(|version| version.id.as_str())
                } else {
                    None
                };
                recovery::export_package(sample, path, revision).map(|omitted| {
                    if omitted.is_empty() {
                        "已导出已保存配置".into()
                    } else {
                        format!("已导出已保存配置 · 省略 {}", omitted.join("、"))
                    }
                })
            };
            recovery.status = result.unwrap_or_else(|error| error);
            drop(state);
            refresh_and_schedule(&weak, &shared);
        }
    });
    window.on_recovery_confirm({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            if !shared.borrow().sample_mode() {
                live::recovery_action(&weak, &shared, "confirm");
                return;
            }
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
            start_job(&weak, &shared, true, move |job| job.restore(review));
        }
    });
    window.on_restore_inheritance({
        let weak = window.as_weak();
        let shared = state.clone();
        move |id| {
            if !shared.borrow().sample_mode() && (id == live::FIELD || id == live::IBUS_FIELD) {
                if !shared.borrow().targets.loading && shared.borrow().live.accepts_field(&id) {
                    live::choose(&weak, &shared, -1);
                }
                return;
            }
            let mut s = shared.borrow_mut();
            s.restore_inheritance(&id);
            drop(s);
            refresh_and_schedule(&weak, &shared);
        }
    });
    window.on_draft_undo({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            if !shared.borrow().sample_mode() {
                live::transfer(&weak, &shared, false);
                return;
            }
            let mut state = shared.borrow_mut();
            state.transfer_history(false);
            drop(state);
            refresh_and_schedule(&weak, &shared);
        }
    });
    window.on_draft_redo({
        let weak = window.as_weak();
        let shared = state.clone();
        move || {
            if !shared.borrow().sample_mode() {
                live::transfer(&weak, &shared, true);
                return;
            }
            let mut state = shared.borrow_mut();
            state.transfer_history(true);
            drop(state);
            refresh_and_schedule(&weak, &shared);
        }
    });
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_deploy(move |action| {
            let (sample, platform) = {
                let state = shared.borrow();
                (
                    state.sample_mode(),
                    state.targets.selected().is_some_and(|target| {
                        platform_deployment::State::available(target)
                            && !(target.frontend == Frontend::IBus && state.live.ready())
                    }),
                )
            };
            if !sample {
                if platform {
                    platform_deployment::run(&weak, &shared, action);
                } else {
                    live::deploy(&weak, &shared, action);
                }
                return;
            }
            start_job(&weak, &shared, action != 2, move |job| job.deploy(action));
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
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_change_bool(move |id, value| {
            if !shared.borrow().sample_mode() && id == live::IBUS_FIELD {
                if !shared.borrow().targets.loading && shared.borrow().live.accepts_field(&id) {
                    live::choose_bool(&weak, &shared, value);
                }
                return;
            }
            let mut state = shared.borrow_mut();
            state.edit(&id, ConfigValue::Bool(value));
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_select_option(move |id, value| {
            if !shared.borrow().sample_mode() && (id == live::FIELD || id == live::IBUS_FIELD) {
                if id == live::FIELD
                    && !shared.borrow().targets.loading
                    && shared.borrow().live.accepts_field(&id)
                {
                    live::choose(&weak, &shared, value);
                }
                return;
            }
            let mut state = shared.borrow_mut();
            state.choose_option(&id, value);
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_edit_text(move |id, value| {
            let mut state = shared.borrow_mut();
            state.edit(&id, ConfigValue::String(value.to_string()));
            drop(state);
            refresh_and_schedule(&weak, &shared);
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
        let shared = state.clone();
        window.on_inspect_field(move |id| {
            if let Some(w) = weak.upgrade() {
                if id == live::FIELD && !shared.borrow().sample_mode() {
                    w.set_inspector_title("候选列表默认排列".into());
                    w.set_inspector_description(live::DESCRIPTION.into());
                } else if let Some(setting) = catalog::metadata(&id) {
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
            s.clear_selection();
            if let Some(w) = weak.upgrade() {
                render(&w, &s);
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_retry(move || {
            if shared.borrow().live.recovery_needed {
                live::retry(&weak, &shared);
                return;
            }
            if shared.borrow().sample.is_none() {
                targets::refresh(&weak, &shared);
                return;
            }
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
                } else if sample.draft.plan.is_none() {
                    let edits = sample.draft.edits.clone();
                    let result =
                        ChangePlan::capture(&sample.store, sample.target.clone(), &names())
                            .map_err(|error| error.to_string())
                            .and_then(|plan| {
                                let mut fresh = Draft::new(plan);
                                fresh.install(edits)?;
                                sample.draft = fresh;
                                Ok(())
                            });
                    state.status = match result {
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

fn refresh_and_schedule(weak: &slint::Weak<WorkbenchWindow>, shared: &Rc<RefCell<Workbench>>) {
    if let Some(window) = weak.upgrade() {
        render(&window, &shared.borrow());
        arm_automatic(weak.clone(), shared.clone());
    }
}

fn arm_automatic(weak: slint::Weak<WorkbenchWindow>, shared: Rc<RefCell<Workbench>>) {
    if !weak
        .upgrade()
        .is_some_and(|window| window.get_automatic_input_idle())
    {
        return;
    }
    let delay = {
        let mut state = shared.borrow_mut();
        let Some(deadline) = state.automatic.deadline else {
            return;
        };
        if state.automatic.wake_pending || state.busy {
            return;
        }
        state.automatic.wake_pending = true;
        deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1))
    };
    slint::Timer::single_shot(delay, move || {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let should_start = {
            let mut state = shared.borrow_mut();
            state.automatic.wake_pending = false;
            !state.busy
                && state.draft_count() > 0
                && state.recovery.review.is_none()
                && state
                    .automatic
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
                && window.get_automatic_input_idle()
        };
        if should_start {
            let cancel = Arc::new(AtomicBool::new(false));
            shared.borrow_mut().active_auto = Some(cancel.clone());
            start_job(&weak, &shared, true, move |job| {
                job.deploy_with_cancel(0, Some(&cancel))
            });
        } else {
            arm_automatic(weak, shared);
        }
    });
}

fn start_job(
    weak: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    consumes_draft: bool,
    run: impl FnOnce(&mut Workbench) + Send + 'static,
) {
    let mut state = shared.borrow_mut();
    if state.busy || state.recovery.review.is_some() {
        return;
    }
    let Some(sample) = state.sample.take() else {
        return;
    };
    if consumes_draft {
        state.automatic.deadline = None;
    }
    let mut draft = sample.draft.clone();
    draft.undo.clear();
    draft.redo.clear();
    state.flight = Some(InFlightDraft {
        submitted: if consumes_draft {
            draft.edits.clone()
        } else {
            DraftEdits::new()
        },
        draft,
        confirmed: sample.deployments.confirmed(&sample.target).cloned(),
    });
    state.busy = true;
    state.status = "正在校验隔离配置…".into();
    if let Some(window) = weak.upgrade() {
        render(&window, &state);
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
            Ok(mut job) => {
                let mut current = state.borrow_mut();
                if let (Some(flight), Some(sample)) = (current.flight.take(), job.sample.as_mut())
                    && let Err(error) = flight.merge(sample, job.saved_by_job)
                {
                    job.status = error;
                    job.deploy_issue = Some("自动部署已暂停 · 新草稿需要重新读取");
                }
                current.sample = job.sample;
                current.busy = false;
                current.active_auto = None;
                current.resource_cancel = None;
                if let Some(issue) = job.deploy_issue {
                    current.automatic.pause(issue);
                } else if job.saved_by_job {
                    current.automatic.paused = None;
                }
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
                drop(current);
                refresh_and_schedule(&window, &state);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => poll_job(receiver, window, state),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                let mut current = state.borrow_mut();
                current.busy = false;
                current.active_auto = None;
                current.resource_cancel = None;
                current.automatic.pause("自动部署已暂停 · 任务中止");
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
    fn common_sections_have_one_home_for_each_field() {
        let mut state = Workbench::new(None, true).unwrap();
        let mut paths = std::collections::BTreeSet::new();
        for (section, expected) in [
            (0, &["menu/page_size", "menu/page_down_cycle", "menu"][..]),
            (
                1,
                &["style/theme", "style/font_face", "preset_color_schemes"],
            ),
            (2, &["speller/algebra", "translator", "sample/rules"]),
            (3, &["key_binder/bindings"]),
            (4, &["engine/filters"]),
        ] {
            state.section = section;
            let rows = common_rows(&state);
            let actual: Vec<_> = rows
                .iter()
                .filter(|row| row.kind != "group")
                .map(|row| row.path.as_str())
                .collect();
            assert_eq!(actual, expected);
            for path in actual {
                assert!(paths.insert(path.to_owned()), "{path} 出现在多个常用分类");
            }
        }
        let all = catalog::rows(&state);
        assert!(all.iter().any(|row| row.path == "grammar/language"));
        assert!(all.iter().any(|row| row.path == "schema/schema_id"));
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
        assert!(
            frontend
                .iter()
                .filter(|row| row.editable)
                .all(|row| matches!(
                    row.id.as_str(),
                    "squirrel.style/candidate_list_layout"
                        | "squirrel.style/text_orientation"
                        | "squirrel.preset_color_schemes/{theme}/back_color"
                ))
        );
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
    fn clearing_the_management_target_cancels_the_waiting_auto_submission() {
        let mut state = Workbench::new(None, true).unwrap();
        state.automatic.set_enabled(true, false);
        state.edit("menu/page_size", ConfigValue::Integer(7));
        assert!(state.automatic.deadline.is_some());
        state.clear_selection();
        assert!(state.automatic.deadline.is_none());
        assert!(!state.automatic.enabled && state.sample.is_none());
    }

    #[test]
    fn saving_older_revision_keeps_new_drafts_and_explicit_reversion() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut workspace = Workbench::new(None, true).unwrap();
        workspace.candidate_scope = Scope::Global;
        workspace.edit("menu/page_size", ConfigValue::Integer(7));
        let sample = workspace.sample.take().unwrap();
        let mut draft = sample.draft.clone();
        draft.undo.clear();
        let mut flight = InFlightDraft {
            submitted: draft.edits.clone(),
            draft,
            confirmed: None,
        };
        workspace.busy = true;
        workspace.flight = Some(flight);
        workspace.edit("menu/page_size", ConfigValue::Integer(5));
        workspace.edit("menu/cycle", ConfigValue::Bool(false));
        flight = workspace.flight.take().unwrap();

        let mut worker = Workbench::new(None, false).unwrap();
        worker.sample = Some(sample);
        worker.deploy(1);
        assert!(worker.saved_by_job);
        let mut sample = worker.sample.take().unwrap();
        flight.merge(&mut sample, true).unwrap();
        workspace.sample = Some(sample);
        workspace.busy = false;
        assert_eq!(workspace.draft_count(), 2);
        assert!(workspace.preview().contains("menu/page_size: 5"));
        assert!(workspace.preview().contains("menu/page_down_cycle"));
        workspace.transfer_history(false);
        assert_eq!(workspace.draft_count(), 1);
        assert!(workspace.preview().contains("menu/page_size: 5"));
    }

    #[test]
    fn package_merges_through_isolated_transaction_and_keeps_learning_data() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let outbound = tempfile::tempdir().unwrap();
        let path = outbound.path().join("sample.rime-config.json");
        let mut source = Workbench::new(None, true).unwrap();
        source.edit("menu/page_size", ConfigValue::Integer(7));
        source.deploy(1);
        assert!(source.saved_by_job);
        recovery::export_package(source.sample.as_ref().unwrap(), &path, None).unwrap();

        let mut target = Workbench::new(None, true).unwrap();
        let sample = target.sample.as_mut().unwrap();
        let userdb = sample.store.root().join("synthetic.userdb");
        std::fs::write(&userdb, b"learning").unwrap();
        target
            .recovery
            .import_package(sample, &path, false)
            .unwrap();
        assert!(!sample.store.root().join(NAMES[1]).exists());
        let review = target.recovery.review.take().unwrap();
        target.restore(review);
        assert_eq!(target.status, "隔离配置已导入 · 模拟部署生效未知");
        let sample = target.sample.as_ref().unwrap();
        assert!(sample.store.initial().unwrap().unwrap().files[NAMES[1]].is_none());
        assert!(
            std::fs::read_to_string(sample.store.root().join(NAMES[1]))
                .unwrap()
                .contains("menu/page_size\": 7")
        );
        assert_eq!(std::fs::read(&userdb).unwrap(), b"learning");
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
        sample.draft = Draft::new(initial.clone());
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
        let plan = sample.draft.plan.as_ref().unwrap();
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
        state.section = 1;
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
