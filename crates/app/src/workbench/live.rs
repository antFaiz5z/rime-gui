//! 鼠须管已选实例的配置工作台。耗时读取、试编译和写入在工作线程中执行。

use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use rime_gui_core::{
    config::{ConfigTarget, Frontend, Scope},
    config_store::{SnapshotVersion, StoreError},
    config_yaml::ConfigValue,
    deployment::DeploymentResult,
    deployment_observation::{BuildObservation, Observation, squirrel_running},
    frontend_deploy::{NativeDeployment, SelectedInstallation},
    frontend_discovery::Target,
    frontend_evidence::EvidenceKey,
    squirrel_settings::{
        LayoutImport, LayoutPreview, LayoutState, SquirrelSettings, state_directory,
    },
};
use slint::VecModel;

use super::{SettingRowData, Workbench, WorkbenchWindow, recovery, refresh_and_schedule, row};

pub(super) const FIELD: &str = "squirrel.style/candidate_list_layout";
const PATH: &str = "style/candidate_list_layout";
const FILE: &str = "squirrel.custom.yaml";
const TITLE: &str = "候选列表默认排列";
pub(super) const DESCRIPTION: &str =
    "配置鼠须管的默认排列。日间或夜间主题可覆盖该值。逐行排列对应 stacked，单行排列对应 linear。";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Stacked,
    Linear,
    Inherit,
}

impl Choice {
    fn value(self) -> Option<&'static str> {
        match self {
            Self::Stacked => Some("stacked"),
            Self::Linear => Some("linear"),
            Self::Inherit => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Live {
    session: Option<Session>,
    view: Option<View>,
    recovery_generation: u64,
    pub(super) recovery_needed: bool,
    pub(super) busy: bool,
}

struct Session {
    settings: SquirrelSettings,
    target: Target,
    current: LayoutState,
    draft: Option<(Choice, LayoutPreview)>,
    undo: Vec<Option<Choice>>,
    redo: Vec<Option<Choice>>,
    versions: Vec<SnapshotVersion>,
    recovery: Option<RecoveryPreview>,
    observation: Option<PendingObservation>,
}

struct RecoveryPreview {
    layout: LayoutPreview,
    importing: bool,
}

struct PendingObservation {
    target: ConfigTarget,
    artifact: BuildObservation,
    source: Option<Vec<u8>>,
}

struct View {
    explicit: bool,
    effective: String,
    theme_overrides: bool,
    draft: Option<String>,
    undo: bool,
    redo: bool,
    versions: Vec<SnapshotVersion>,
    recovery: Option<String>,
    importing: bool,
}

impl Live {
    pub(super) fn ready(&self) -> bool {
        self.view.is_some()
    }

    pub(super) fn draft_count(&self) -> i32 {
        i32::from(self.view.as_ref().is_some_and(|view| view.draft.is_some()))
    }

    pub(super) fn preview(&self) -> Option<&str> {
        self.view.as_ref()?.draft.as_deref()
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.busy && !self.recovery_needed && self.view.as_ref().is_some_and(|view| view.undo)
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.busy && !self.recovery_needed && self.view.as_ref().is_some_and(|view| view.redo)
    }

    pub(super) fn can_deploy(&self) -> bool {
        !self.busy
            && !self.recovery_needed
            && self
                .view
                .as_ref()
                .is_some_and(|view| view.recovery.is_none())
    }

    pub(super) fn rows(
        &self,
        page: i32,
        section: i32,
        scope: Option<Scope>,
        query: &str,
        enabled: bool,
    ) -> Vec<SettingRowData> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        if scope.is_some_and(|scope| scope != Scope::Frontend)
            || (query.is_empty() && !matches!((page, section), (3, 1) | (4, 0 | 3)))
            || (!query.is_empty()
                && ![TITLE, "候选列表排列", PATH, "鼠须管", "平台前端", "外观"]
                    .iter()
                    .any(|part| {
                        part.to_ascii_lowercase()
                            .contains(&query.to_ascii_lowercase())
                    }))
        {
            return Vec::new();
        }
        let editable = enabled && !self.busy && !self.recovery_needed;
        let mut setting = row(
            FIELD,
            TITLE,
            PATH,
            "enum",
            &view.effective,
            if view.draft.is_some() {
                "草稿"
            } else if view.explicit {
                "平台前端"
            } else {
                "继承 · 未覆盖"
            },
            editable,
        );
        setting.description = if view.theme_overrides {
            "已选主题含排列覆盖。下方配置决定鼠须管的默认排列。".into()
        } else {
            DESCRIPTION.into()
        };
        setting.options =
            Rc::new(VecModel::from(vec!["逐行排列".into(), "单行排列".into()])).into();
        setting.has_value = true;
        setting.option_index = if view.effective == "linear" { 1 } else { 0 };
        setting.can_inherit = editable && view.explicit;
        vec![setting]
    }

    pub(super) fn versions(&self) -> Option<&[SnapshotVersion]> {
        self.view.as_ref().map(|view| view.versions.as_slice())
    }

    pub(super) fn recovery(&self) -> Option<&str> {
        self.view.as_ref()?.recovery.as_deref()
    }

    pub(super) fn importing(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.importing)
    }

    pub(super) fn cancel_recovery(&mut self) {
        self.recovery_generation = self.recovery_generation.wrapping_add(1);
        if let Some(session) = self.session.as_mut() {
            session.recovery = None;
            self.view = Some(session.view());
        }
    }
}

fn diff(preview: &LayoutPreview) -> String {
    let change = preview.change();
    let display = |bytes: Option<&[u8]>| {
        let Some(bytes) = bytes else {
            return "（文件不存在）".into();
        };
        let text = String::from_utf8_lossy(bytes);
        let mut lines = text.lines();
        let body = lines.by_ref().take(180).collect::<Vec<_>>().join("\n");
        if lines.next().is_some() {
            format!("{body}\n…")
        } else {
            body
        }
    };
    format!(
        "{}\n默认排列 → {}\n\n应用前\n{}\n\n应用后\n{}",
        change.file,
        preview.effective,
        display(change.before.as_deref()),
        display(change.after.as_deref()),
    )
}

impl Session {
    fn read_override(&self) -> Result<Option<Vec<u8>>, String> {
        self.settings
            .store()
            .read(&[FILE.into()])
            .map(|mut snapshot| snapshot.files.remove(FILE).flatten())
            .map_err(|error| error.to_string())
    }

    fn current_choice(&self) -> Option<Choice> {
        self.draft.as_ref().map(|(choice, _)| *choice)
    }

    fn view(&self) -> View {
        View {
            explicit: self
                .current_choice()
                .map_or(self.current.explicit.is_some(), |choice| {
                    choice != Choice::Inherit
                }),
            effective: self
                .draft
                .as_ref()
                .map_or(&self.current.effective, |(_, preview)| &preview.effective)
                .clone(),
            theme_overrides: self.current.theme_overrides,
            draft: self.draft.as_ref().map(|(_, preview)| diff(preview)),
            undo: !self.undo.is_empty(),
            redo: !self.redo.is_empty(),
            versions: self.versions.clone(),
            recovery: self.recovery.as_ref().map(|preview| diff(&preview.layout)),
            importing: self
                .recovery
                .as_ref()
                .is_some_and(|preview| preview.importing),
        }
    }

    fn preview_package(&mut self, path: &Path, replace: bool) -> Result<String, String> {
        if self.recovery.is_some() {
            return Err("请先关闭当前差异预览".into());
        }
        match self
            .settings
            .preview_import(&recovery::read_package(path)?, replace)?
        {
            LayoutImport::Ready(layout) => {
                self.recovery = Some(RecoveryPreview {
                    layout,
                    importing: true,
                });
                Ok("请核对候选列表默认排列的导入差异".into())
            }
            LayoutImport::KeepLocal { local, incoming } => Ok(format!(
                "保留本地候选列表默认排列（{local}），配置包内的值为 {incoming}。"
            )),
            LayoutImport::Unchanged => Ok("候选列表默认排列已与配置包一致".into()),
        }
    }

    fn export_package(&self, path: &Path, version: Option<&str>) -> Result<String, String> {
        if !path.is_absolute()
            || !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".rime-config.json"))
        {
            return Err("请选择以 .rime-config.json 结尾的完整文件路径".into());
        }
        let directory = path
            .parent()
            .and_then(|path| path.canonicalize().ok())
            .ok_or("配置包的保存目录不可用")?;
        if directory.starts_with(self.settings.store().root()) {
            return Err("请选择输入法配置目录外的保存位置".into());
        }
        let output = directory.join(path.file_name().ok_or("请填写配置包文件名")?);
        let bytes = self.settings.export_layout(version)?;
        recovery::write_new_package(&output, &bytes)?;
        Ok("已导出候选列表默认排列".into())
    }

    fn set_draft(&mut self, choice: Option<Choice>) -> Result<(), String> {
        self.draft = match choice {
            Some(choice) if choice.value() != self.current.explicit.as_deref() => {
                let preview = self.settings.preview_layout(choice.value())?;
                Some((choice, preview))
            }
            _ => None,
        };
        Ok(())
    }

    fn edit(&mut self, choice: Choice) -> Result<(), String> {
        let previous = self.current_choice();
        self.set_draft(Some(choice))?;
        if self.current_choice() != previous {
            self.undo.push(previous);
            self.redo.clear();
        }
        Ok(())
    }

    fn transfer(&mut self, redo: bool) -> Result<(), String> {
        let history = if redo { &self.redo } else { &self.undo };
        let Some(next) = history.last().copied() else {
            return Ok(());
        };
        let previous = self.current_choice();
        self.set_draft(next)?;
        if redo {
            self.redo.pop();
            self.undo.push(previous);
        } else {
            self.undo.pop();
            self.redo.push(previous);
        }
        Ok(())
    }

    fn refresh_versions(&mut self) -> Result<(), String> {
        self.versions = self
            .settings
            .store()
            .versions()
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn refresh_after_save(&mut self, preview: &LayoutPreview) -> Result<(), String> {
        self.draft = None;
        self.undo.clear();
        self.redo.clear();
        self.recovery = None;
        self.observation = None;
        let result = self.settings.layout().and_then(|layout| {
            self.current = layout;
            self.refresh_versions()
        });
        if let Err(error) = result {
            self.current.effective = preview.effective.clone();
            return Err(error);
        }
        Ok(())
    }

    fn request_reload(&mut self) -> String {
        self.observation = None;
        let result = (|| -> Result<DeploymentResult, String> {
            let target = ConfigTarget::new(
                self.settings.store(),
                Frontend::Squirrel,
                "squirrel",
                &self.target.id,
            )
            .map_err(|error| error.to_string())?;
            let source = self.read_override()?;
            let current = self.settings.layout()?;
            if current.effective != self.current.effective
                || current.explicit != self.current.explicit
            {
                return Err("源配置已变化，请重新读取后再部署".into());
            }
            let artifact = BuildObservation::capture_squirrel(
                &target,
                BTreeMap::from([(PATH.into(), ConfigValue::String(current.effective))]),
            )?;
            if self.read_override()? != source {
                return Err("源补丁在部署前发生变化，请重新读取".into());
            }
            self.observation = Some(PendingObservation {
                target: target.clone(),
                artifact,
                source,
            });
            let selected = SelectedInstallation::from_discovery(target.clone(), &self.target)?;
            let mut deployment = NativeDeployment::new(selected, Duration::from_secs(5))?;
            Ok(deployment.request_target(&target))
        })();
        match result {
            Ok(DeploymentResult::Accepted) => {
                for _ in 0..10 {
                    if let Some(message) = self.observed_message() {
                        return format!("重载请求已受理 · {message}");
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                "重载请求已受理 · 运行态待确认".into()
            }
            Ok(DeploymentResult::Failed) => "重载请求失败 · 可从鼠须管菜单重新部署".into(),
            Ok(_) => "重载结果待确认 · 可从鼠须管菜单重新部署".into(),
            Err(error) => format!("可从鼠须管菜单重新部署 · {error}"),
        }
    }

    fn observed_message(&self) -> Option<&'static str> {
        let observation = self.observation.as_ref()?;
        if !self
            .read_override()
            .is_ok_and(|source| source == observation.source)
        {
            return Some("部署期间源配置发生变化，产物待核对");
        }
        match observation.artifact.observe(&observation.target) {
            Ok(Observation::Pending) => None,
            Ok(Observation::CompatibleArtifact) => Some("新编译产物与预期一致 · 运行态待确认"),
            Ok(Observation::IncompatibleArtifact) => {
                Some("新编译产物与预期不一致 · 请核对输入法配置")
            }
            _ => Some("无法核对本次编译产物 · 运行态待确认"),
        }
    }

    fn deploy(&mut self, action: i32) -> Result<String, String> {
        if self.recovery.is_some() {
            return Err("请先关闭恢复预览".into());
        }
        if action == 3 {
            return Ok(self
                .observed_message()
                .unwrap_or(if self.observation.is_some() {
                    "尚未发现本次的新编译产物 · 运行态待确认"
                } else {
                    "请先发起部署以记录产物基线"
                })
                .into());
        }
        if action != 2 {
            let Some((_, preview)) = self.draft.as_ref() else {
                return Err("尚无待应用的配置草稿".into());
            };
            let preview = preview.clone();
            self.settings.apply(preview.clone())?;
            if let Err(error) = self.refresh_after_save(&preview) {
                return Ok(format!("已写入配置 · 重新读取失败：{error}"));
            }
            return Ok(if action == 1 {
                "已保存配置 · 等待部署".into()
            } else {
                format!("已保存配置 · {}", self.request_reload())
            });
        }
        Ok(self.request_reload())
    }
}

fn state_base() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("无法定位当前用户的应用状态目录")?;
    Ok(home.join("Library/Application Support/rime-gui/targets"))
}

pub(super) fn load_selected(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
) {
    open(window, shared, false);
}

fn open(window: &slint::Weak<WorkbenchWindow>, shared: &Rc<RefCell<Workbench>>, recover: bool) {
    let (target, evidence_key) = {
        let state = shared.borrow();
        let Some(target) = state.targets.selected().cloned() else {
            return;
        };
        (
            target,
            state
                .targets
                .evidence()
                .map(|evidence| evidence.key().clone()),
        )
    };
    if target.frontend != Frontend::Squirrel || !cfg!(target_os = "macos") {
        return;
    }
    {
        let mut state = shared.borrow_mut();
        if state.live.busy || state.live.draft_count() > 0 {
            return;
        }
        state.live = Live {
            busy: true,
            ..Live::default()
        };
        state.status = "正在核对鼠须管配置和配套工具".into();
    }
    start(window, shared, false, move || {
        let mut recovery_needed = recover;
        let mut probe = None;
        let result = (|| -> Result<Session, String> {
            let settings =
                SquirrelSettings::open(&target, &state_directory(&target, &state_base()?)?)?;
            probe = evidence_key.map(|key| Probe {
                key,
                version: settings.engine_version().into(),
                running: squirrel_running(&target).ok(),
            });
            if recover {
                settings
                    .store()
                    .recover()
                    .map_err(|error| error.to_string())?;
                recovery_needed = false;
            }
            let versions = settings.store().versions().map_err(|error| {
                recovery_needed = matches!(error, StoreError::PendingRecovery);
                error.to_string()
            })?;
            let current = settings.layout()?;
            Ok(Session {
                settings,
                target,
                current,
                draft: None,
                undo: Vec::new(),
                redo: Vec::new(),
                versions,
                recovery: None,
                observation: None,
            })
        })();
        match result {
            Ok(session) => Completion {
                session: Some(session),
                message: if recover {
                    "已恢复未完成的写入 · 等待部署"
                } else {
                    "已读取鼠须管配置 · 运行态待确认"
                }
                .into(),
                recovery_needed,
                probe,
            },
            Err(error) => Completion {
                session: None,
                message: format!("鼠须管配置待核对 · {error}"),
                recovery_needed,
                probe,
            },
        }
    });
}

struct Completion {
    session: Option<Session>,
    message: String,
    recovery_needed: bool,
    probe: Option<Probe>,
}

struct Probe {
    key: EvidenceKey,
    version: String,
    running: Option<bool>,
}

fn start(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    recovery: bool,
    run: impl FnOnce() -> Completion + Send + 'static,
) {
    refresh_and_schedule(window, shared);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(run());
    });
    let generation = shared.borrow().live.recovery_generation;
    poll(
        window.clone(),
        shared.clone(),
        receiver,
        recovery,
        generation,
    );
}

fn poll(
    window: slint::Weak<WorkbenchWindow>,
    shared: Rc<RefCell<Workbench>>,
    receiver: mpsc::Receiver<Completion>,
    recovery: bool,
    generation: u64,
) {
    slint::Timer::single_shot(Duration::from_millis(20), move || {
        let mut completion = match receiver.try_recv() {
            Ok(completion) => completion,
            Err(mpsc::TryRecvError::Empty) => {
                if window.upgrade().is_some() {
                    poll(window, shared, receiver, recovery, generation);
                }
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Completion {
                session: None,
                message: "配置任务中断 · 请重新读取".into(),
                recovery_needed: false,
                probe: None,
            },
        };
        {
            let mut state = shared.borrow_mut();
            if let Some(probe) = completion.probe {
                state
                    .targets
                    .record_probe(&probe.key, &probe.version, probe.running);
            }
            let selected = state
                .recovery
                .selection
                .and_then(|index| state.live.versions()?.get(index))
                .map(|version| version.id.clone());
            if generation != state.live.recovery_generation
                && let Some(session) = completion.session.as_mut()
            {
                session.recovery = None;
            }
            state.live.busy = false;
            state.live.recovery_needed = completion.recovery_needed;
            state.live.view = completion.session.as_ref().map(Session::view);
            state.live.session = completion.session;
            state.recovery.selection = state.live.versions().and_then(|versions| {
                versions
                    .iter()
                    .position(|version| Some(&version.id) == selected.as_ref())
                    .or_else(|| versions.iter().position(|version| version.initial))
                    .or_else(|| (!versions.is_empty()).then_some(0))
            });
            if recovery && generation == state.live.recovery_generation {
                state.recovery.status = completion.message;
            } else if !recovery {
                state.status = completion.message;
            }
        }
        refresh_and_schedule(&window, &shared);
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Settings,
    Backup,
    Resume,
}

fn operate(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    operation_type: Operation,
    operation: impl FnOnce(&mut Session) -> Result<String, String> + Send + 'static,
) {
    let mut session = {
        let mut state = shared.borrow_mut();
        if state.targets.loading
            || (state.removal_in_progress() && operation_type != Operation::Backup)
            || (state.live.recovery_needed && operation_type != Operation::Resume)
        {
            return;
        }
        let Some(session) = state.live.session.take() else {
            return;
        };
        state.live.busy = true;
        if operation_type == Operation::Backup {
            state.recovery.status = "正在核对配置版本".into();
        } else {
            state.status = "正在核对配置".into();
        }
        session
    };
    start(
        window,
        shared,
        operation_type == Operation::Backup,
        move || {
            let result = operation(&mut session);
            let recovery_needed = result.is_err()
                && matches!(
                    session.settings.store().versions(),
                    Err(StoreError::PendingRecovery)
                );
            Completion {
                session: Some(session),
                message: result.unwrap_or_else(|error| error),
                recovery_needed,
                probe: None,
            }
        },
    );
}

pub(super) fn retry(window: &slint::Weak<WorkbenchWindow>, shared: &Rc<RefCell<Workbench>>) {
    if shared.borrow().live.session.is_none() {
        open(window, shared, true);
        return;
    }
    operate(window, shared, Operation::Resume, |session| {
        session
            .settings
            .store()
            .recover()
            .map_err(|error| error.to_string())?;
        session.current = session.settings.layout()?;
        session.refresh_versions()?;
        Ok("未完成的写入已恢复 · 已保留当前草稿".into())
    });
}

pub(super) fn choose(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    index: i32,
) {
    let choice = match index {
        0 => Choice::Stacked,
        1 => Choice::Linear,
        -1 => Choice::Inherit,
        _ => return,
    };
    operate(window, shared, Operation::Settings, move |session| {
        session.edit(choice)?;
        Ok(draft_status(session))
    });
}

fn draft_status(session: &Session) -> String {
    if session.draft.is_some() {
        "草稿未生效".into()
    } else {
        "没有待应用草稿".into()
    }
}

pub(super) fn transfer(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    redo: bool,
) {
    operate(window, shared, Operation::Settings, move |session| {
        session.transfer(redo)?;
        Ok(draft_status(session))
    });
}

pub(super) fn deploy(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    action: i32,
) {
    if (0..=3).contains(&action) {
        operate(window, shared, Operation::Settings, move |session| {
            session.deploy(action)
        });
    }
}

pub(super) fn recovery_action(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    action: &str,
) {
    match action {
        "open" | "refresh" | "backup" | "review" | "confirm" => {}
        "close" | "cancel-review" => {
            let mut state = shared.borrow_mut();
            state.live.cancel_recovery();
            state.recovery.status.clear();
            drop(state);
            refresh_and_schedule(window, shared);
            return;
        }
        _ => return,
    }
    let selection = {
        let mut state = shared.borrow_mut();
        if action == "confirm" && state.removal_in_progress() {
            state.recovery.status = "当前实例正在等待卸载复检，请先完成或取消核验。".into();
            drop(state);
            refresh_and_schedule(window, shared);
            return;
        }
        if action == "open" {
            state.recovery.selection = None;
        }
        state.recovery.selection
    };
    let action = action.to_owned();
    operate(
        window,
        shared,
        Operation::Backup,
        move |session| match action.as_str() {
            "backup" => {
                session
                    .settings
                    .store()
                    .snapshot(&[FILE.into()], "manual")
                    .map_err(|error| error.to_string())?;
                session.refresh_versions()?;
                Ok("已备份鼠须管前端配置".into())
            }
            "review" => {
                let version = selection
                    .and_then(|index| session.versions.get(index))
                    .ok_or("请选择配置备份")?;
                session.recovery = Some(RecoveryPreview {
                    layout: session.settings.preview_restore(&version.id)?,
                    importing: false,
                });
                Ok("请核对恢复前后的鼠须管补丁".into())
            }
            "confirm" => {
                if session.draft.is_some() {
                    return Err("请先应用或撤销现有草稿".into());
                }
                let review = session.recovery.as_ref().ok_or("请先预览配置差异")?;
                let importing = review.importing;
                let preview = review.layout.clone();
                session.settings.apply(preview.clone())?;
                let action = if importing {
                    "已合并导入配置"
                } else {
                    "已恢复源配置"
                };
                Ok(match session.refresh_after_save(&preview) {
                    Ok(()) => format!("{action} · 等待部署"),
                    Err(error) => format!("{action} · 重新读取失败：{error}"),
                })
            }
            _ => {
                session.refresh_versions()?;
                Ok("备份范围 · 鼠须管前端配置。配置包仅迁移候选列表默认排列。".into())
            }
        },
    );
}

pub(super) fn package_action(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    path: PathBuf,
    policy: i32,
    importing: bool,
) {
    let selection = shared.borrow().recovery.selection;
    operate(window, shared, Operation::Backup, move |session| {
        if importing {
            return session.preview_package(&path, policy == 1);
        }
        let version = if policy == 1 {
            Some(
                selection
                    .and_then(|index| session.versions.get(index))
                    .ok_or("请选择要导出的备份版本")?
                    .id
                    .as_str(),
            )
        } else {
            None
        };
        session.export_package(&path, version)
    });
}
