use std::{collections::BTreeMap, path::PathBuf, time::Duration};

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
    collapsed: std::collections::BTreeSet<String>,
    list_example: Vec<String>,
    pub status: String,
    pub history: Vec<String>,
    pub directory: Option<PathBuf>,
    sample: Option<Sample>,
    busy: bool,
}
struct Sample {
    _fixture: tempfile::TempDir,
    store: Store,
    target: ConfigTarget,
    plan: Option<ChangePlan>,
    deployments: DeploymentBook,
    sources: BTreeMap<String, String>,
    edits: BTreeMap<String, ConfigValue>,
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
                plan: Some(plan),
                deployments: DeploymentBook::default(),
                edits: BTreeMap::new(),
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
    pub fn edit(&mut self, path: &str, value: ConfigValue) {
        let result = self
            .sample
            .as_mut()
            .and_then(|s| s.plan.as_mut())
            .map(|p| p.edit(Scope::Schema, &field(path), &PatchEdit::Set(value.clone())));
        match result {
            Some(Ok(())) => {
                self.sample
                    .as_mut()
                    .unwrap()
                    .edits
                    .insert(path.into(), value);
                self.status = "草稿未生效".into();
            }
            Some(Err(e)) => self.status = e.to_string(),
            None => self.status = "请先选择并验证管理目标".into(),
        }
    }
    pub fn deploy(&mut self, action: i32) {
        let Some(sample) = self.sample.as_mut() else {
            self.status = "请先选择并验证管理目标".into();
            return;
        };
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            self.status = "隔离试编译工具未配置".into();
            return;
        };
        let Ok(version) = std::env::var("RIME_GUI_TEST_ENGINE_VERSION") else {
            self.status = "隔离试编译引擎版本待确认".into();
            return;
        };
        let identity = EngineIdentity {
            version,
            modules: Vec::new(),
        };
        let result = (|| -> Result<(), String> {
            let compiler =
                EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(5))
                    .map_err(|e| e.to_string())?;
            if action != 2 {
                let plan = sample.plan.take().ok_or("没有可用的配置计划")?;
                let valid = plan
                    .try_compile(&compiler, &identity, &sample.sources)
                    .map_err(|e| e.to_string())?;
                sample
                    .deployments
                    .apply(&sample.store, valid)
                    .map_err(|e| e.to_string())?;
                sample.edits.clear();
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
        if sample.plan.is_none() {
            sample.plan = ChangePlan::capture(&sample.store, sample.target.clone(), &names()).ok();
            if let Some(plan) = sample.plan.as_mut() {
                for (path, value) in &sample.edits {
                    let _ = plan.edit(Scope::Schema, &field(path), &PatchEdit::Set(value.clone()));
                }
            }
        }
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
    window.set_can_retry(state.state() == TargetState::Unavailable);
    window.set_draft_count(state.draft_count());
    window.set_preview_text(state.preview().into());
    window.set_task_status(state.status.as_str().into());
    window.set_history_text(state.history.join("\n").into());
    window.set_deploy_enabled(state.sample_mode() && !state.busy);
    if state.busy {
        return;
    }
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
            "menu/cycle",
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
            "style/font_face",
            "候选字体",
            "style/font_face",
            "text",
            "",
            "未设置",
            enabled,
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
    if let Some(sample) = state.sample.as_ref()
        && let Some(plan) = sample.plan.as_ref()
    {
        use rime_gui_core::config::ValueSource;
        for row in rows.iter_mut().filter(|r| r.kind != "group") {
            let current = plan.inspect(Scope::Schema, &field(row.path.as_str()), None);

            let value = match current.source {
                ValueSource::Explicit { value, .. } => {
                    row.status = "本级覆盖".into();
                    Some(value)
                }
                ValueSource::Inherited { value, .. } => Some(value),
                _ => None,
            };
            if let Some(value) = value {
                match value {
                    ConfigValue::Integer(n) => {
                        row.number = n as i32;
                        row.value = n.to_string().into();
                    }
                    ConfigValue::Bool(v) => {
                        row.checked = v;
                        row.value = v.to_string().into();
                    }
                    ConfigValue::String(s) => {
                        row.option_index = ["system", "light", "dark"]
                            .iter()
                            .position(|v| *v == s)
                            .unwrap_or(0) as i32;
                        row.value = s.into();
                    }
                    _ => {}
                }
            }
            if sample.edits.contains_key(row.path.as_str()) {
                row.status = "待修改".into();
            }
        }
    }
    for row in &mut rows {
        if row.kind == "group" {
            row.expanded = !state.collapsed.contains(row.id.as_str());
        }
    }
    for row in &mut rows {
        if row.id == "model" {
            row.depth = 1;
        } else if row.id == "grammar/language" {
            row.depth = 2;
        }
    }
    let mut collapsed_depth = None;
    rows.retain(|row| {
        if collapsed_depth.is_some_and(|depth| row.depth > depth) {
            return false;
        }
        collapsed_depth = (row.kind == "group" && !row.expanded).then_some(row.depth);
        true
    });
    if !state.query.is_empty() {
        rows.retain(|r| {
            r.kind == "group" || r.title.contains(&state.query) || r.path.contains(&state.query)
        });
    }
    window.set_rows(Rc::new(VecModel::from(rows)).into());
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
            s.query = value.to_string();
        }
    );
    {
        let weak = window.as_weak();
        let shared = state.clone();
        window.on_deploy(move |action| {
            let mut state = shared.borrow_mut();
            if state.busy {
                return;
            }
            let Some(sample) = state.sample.take() else {
                state.deploy(action);
                if let Some(window) = weak.upgrade() {
                    render(&window, &state);
                }
                return;
            };
            state.busy = true;
            state.status = "正在校验隔离配置…".into();
            if let Some(window) = weak.upgrade() {
                window.set_task_status(state.status.as_str().into());
                window.set_deploy_enabled(false);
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
                let mut job = Workbench {
                    page: 3,
                    section: 0,
                    query: String::new(),
                    collapsed: Default::default(),
                    list_example: Vec::new(),
                    status: String::new(),
                    history: Vec::new(),
                    directory: None,
                    sample: Some(sample),
                    busy: false,
                };
                job.deploy(action);
                let _ = sender.send(job);
            });
            poll_job(receiver, weak.clone(), shared.clone());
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
            let raw = ["system", "light", "dark"]
                .get(value as usize)
                .unwrap_or(&"system");
            state.edit(&id, ConfigValue::String((*raw).into()));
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
                w.set_inspector_title(id.clone());
                w.set_inspector_description("当前字段的来源、作用域及补丁".into());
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
            if let Some(w) = weak.upgrade() {
                render(&w, &shared.borrow());
            }
        });
    }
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
