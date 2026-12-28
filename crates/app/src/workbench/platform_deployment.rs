//! Linux 前端的显式部署请求及 IBus 手动部署后的只读核对。

use std::{
    cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, sync::mpsc, time::Duration,
};

use rime_gui_core::{
    config::{ConfigTarget, Frontend},
    config_store::Store,
    config_yaml::{ConfigValue, patch_value},
    deployment::DeploymentResult,
    deployment_observation::{BuildObservation, Observation},
    fcitx_deploy::{FcitxDeployment, GdbusTransport},
    frontend_discovery::Target,
    squirrel_settings::state_directory,
};

use super::{Workbench, WorkbenchWindow, refresh_and_schedule};

const FILES: [&str; 2] = ["ibus_rime.yaml", "ibus_rime.custom.yaml"];
const FIELD: &str = "style/inline_preedit";

#[derive(Default)]
pub(super) struct State {
    busy: bool,
    generation: u64,
    session: Option<Session>,
}

impl State {
    #[cfg(all(test, unix))]
    pub(super) fn active_for_test() -> Self {
        Self {
            busy: true,
            ..Self::default()
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.busy
    }

    pub(super) fn available(target: &Target) -> bool {
        cfg!(target_os = "linux") && matches!(target.frontend, Frontend::Fcitx5 | Frontend::IBus)
    }

    pub(super) fn observation_available(target: &Target) -> bool {
        cfg!(target_os = "linux") && target.frontend == Frontend::IBus
    }

    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.busy = false;
        self.session = None;
    }
}

struct Session {
    state_dir: PathBuf,
    target: ConfigTarget,
    installation: PathBuf,
    files: BTreeMap<String, Option<Vec<u8>>>,
    observation: Option<BuildObservation>,
}

fn state_base() -> Result<PathBuf, String> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(path) => {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                return Err("XDG_STATE_HOME 需要完整路径".into());
            }
            path
        }
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or("无法定位当前用户的状态目录")?;
            home.join(".local/state")
        }
    };
    Ok(base.join("rime-gui/targets"))
}

impl Session {
    fn open(discovered: &Target) -> Result<(Self, Store), String> {
        let state_dir = state_directory(discovered, &state_base()?)?;
        let store =
            Store::open(&discovered.user_dir, &state_dir).map_err(|error| error.to_string())?;
        store.last_expected().map_err(|error| error.to_string())?;
        let target = ConfigTarget::new(&store, discovered.frontend, "frontend", &discovered.id)
            .map_err(|error| error.to_string())?;
        let files = if discovered.frontend == Frontend::IBus {
            store
                .read(&FILES.map(str::to_owned))
                .map_err(|error| error.to_string())?
                .files
        } else {
            BTreeMap::new()
        };
        let installation = discovered
            .installation
            .canonicalize()
            .map_err(|_| "安装实例不可访问")?;
        Ok((
            Self {
                state_dir,
                target,
                installation,
                files,
                observation: None,
            },
            store,
        ))
    }

    fn matches(&self, discovered: &Target) -> bool {
        self.target.instance == discovered.id
            && self.target.frontend == discovered.frontend
            && discovered.user_dir.canonicalize().as_deref().ok() == Some(self.target.directory())
            && discovered.installation.canonicalize().as_ref().ok() == Some(&self.installation)
    }

    fn unchanged(&self, store: &Store) -> Result<(), String> {
        if self.target.directory().canonicalize().as_deref().ok() != Some(store.root())
            || store.root() != self.target.directory()
        {
            return Err("目标目录身份已变化，请重新选择输入法".into());
        }
        let names = self.files.keys().cloned().collect::<Vec<_>>();
        if store.read(&names).map_err(|error| error.to_string())?.files != self.files {
            return Err("部署期间源配置已变化，请重新准备部署".into());
        }
        Ok(())
    }

    fn prepare_manual(&mut self, store: &Store) -> Result<String, String> {
        self.unchanged(store)?;
        self.observation = match explicit_expected(&self.files)? {
            Some(expected) => Some(BuildObservation::capture_frontend(&self.target, expected)?),
            None => None,
        };
        Ok(if self.observation.is_some() {
            "请从 IBus-Rime 菜单执行重新部署，完成后选择「核对编译产物」。当前仅核对明确设置的行内预编辑值，运行态待确认。"
        } else {
            "请从 IBus-Rime 菜单执行重新部署。当前补丁没有可比对的行内预编辑布尔值，完成情况需在输入法中确认。"
        }.into())
    }

    fn observe(&self) -> Result<String, String> {
        let store = Store::open(self.target.directory(), &self.state_dir)
            .map_err(|error| error.to_string())?;
        self.unchanged(&store)?;
        let Some(observation) = &self.observation else {
            return Ok(
                "当前没有可核对的部署基线，请先选择重新部署并按 IBus-Rime 菜单指引操作。".into(),
            );
        };
        let observed = observation.observe(&self.target)?;
        self.unchanged(&store)?;
        Ok(match observed {
            Observation::Pending => "尚未发现本次的新编译产物 · 运行态待确认",
            Observation::CompatibleArtifact => "新编译产物与预期一致 · IBus 运行态待确认",
            Observation::IncompatibleArtifact => "新编译产物与预期不一致 · 请核对 IBus 配置",
            Observation::TargetChanged => "部署目标已变化，请重新准备部署",
        }
        .into())
    }
}

fn explicit_expected(
    files: &BTreeMap<String, Option<Vec<u8>>>,
) -> Result<Option<BTreeMap<String, ConfigValue>>, String> {
    let Some(bytes) = files.get(FILES[1]).and_then(Option::as_deref) else {
        return Ok(None);
    };
    let yaml = std::str::from_utf8(bytes).map_err(|_| "IBus 补丁需要 UTF-8")?;
    match patch_value(yaml, FIELD).map_err(|error| error.to_string())? {
        Some(value @ ConfigValue::Bool(_)) => Ok(Some(BTreeMap::from([(FIELD.into(), value)]))),
        _ => Ok(None),
    }
}

pub(super) fn run(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    action: i32,
) {
    let (target, session, generation) = {
        let mut state = shared.borrow_mut();
        let Some(target) = state.targets.selected().cloned() else {
            return;
        };
        if !State::available(&target)
            || state.targets.loading
            || state.removal_in_progress()
            || state.frontend_tasks_busy()
            || !matches!(action, 2 | 3)
        {
            return;
        }
        state.platform_deployment.busy = true;
        state.platform_deployment.generation = state.platform_deployment.generation.wrapping_add(1);
        let generation = state.platform_deployment.generation;
        let session = state.platform_deployment.session.take();
        state.status = "正在核对前端部署条件".into();
        (target, session, generation)
    };
    refresh_and_schedule(window, shared);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut session = session.filter(|session| session.matches(&target));
        let result = (|| {
            if action == 3 {
                return session
                    .as_ref()
                    .ok_or("请先准备手动部署，记录本次产物基线")?
                    .observe();
            }
            // 每次重新部署都重新读取源文件，并建立本次观察基线。
            drop(session.take());
            let (mut current, store) = Session::open(&target)?;
            let message = if target.frontend == Frontend::IBus {
                let message = current.prepare_manual(&store)?;
                session = Some(current);
                message
            } else {
                let transport =
                    GdbusTransport::connect(&current.target, &target, Duration::from_secs(3))?;
                let mut deployment = FcitxDeployment::new(current.target.clone(), transport)?;
                match deployment.request_target(&current.target) {
                    DeploymentResult::Accepted => {
                        "Rime 专用部署请求已受理 · Fcitx5 运行态待确认".into()
                    }
                    DeploymentResult::Failed => "Rime 专用部署请求失败 · 请检查前端会话".into(),
                    _ => "Rime 专用部署结果待确认 · 请检查前端会话".into(),
                }
            };
            Ok::<String, String>(message)
        })();
        let _ = sender.send((session, result));
    });
    poll(window.clone(), shared.clone(), receiver, generation);
}

type Completion = (Option<Session>, Result<String, String>);

fn poll(
    window: slint::Weak<WorkbenchWindow>,
    shared: Rc<RefCell<Workbench>>,
    receiver: mpsc::Receiver<Completion>,
    generation: u64,
) {
    slint::Timer::single_shot(Duration::from_millis(30), move || {
        let completion = match receiver.try_recv() {
            Ok(completion) => completion,
            Err(mpsc::TryRecvError::Empty) => {
                if window.upgrade().is_some() {
                    poll(window, shared, receiver, generation);
                }
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => (None, Err("前端部署任务中断，请重试".into())),
        };
        {
            let mut state = shared.borrow_mut();
            if state.platform_deployment.generation != generation {
                return;
            }
            let (session, result) = completion;
            state.platform_deployment.busy = false;
            if session.as_ref().is_some_and(|session| {
                !state
                    .targets
                    .selected()
                    .is_some_and(|target| session.matches(target))
            }) {
                state.status = "部署目标在核对期间发生变化，请重新选择输入法".into();
            } else {
                state.platform_deployment.session = session;
                state.status = result.unwrap_or_else(|error| error);
            }
        }
        refresh_and_schedule(&window, &shared);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_expected_value_requires_an_explicit_boolean() {
        let mut files = BTreeMap::from([(FILES[1].into(), None)]);
        assert!(explicit_expected(&files).unwrap().is_none());
        files.insert(
            FILES[1].into(),
            Some(b"patch:\n  style/inline_preedit: false\n".to_vec()),
        );
        assert_eq!(
            explicit_expected(&files).unwrap().unwrap()[FIELD],
            ConfigValue::Bool(false)
        );
        files.insert(
            FILES[1].into(),
            Some(b"patch:\n  style/inline_preedit: 'false'\n".to_vec()),
        );
        assert!(explicit_expected(&files).unwrap().is_none());
    }
    #[test]
    fn manual_observation_requires_fresh_artifact_and_unchanged_source() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("user");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(
            root.join(FILES[1]),
            "patch:\n  style/inline_preedit: false\n",
        )
        .unwrap();
        let state_dir = temporary.path().join("state");
        let store = Store::open(&root, &state_dir).unwrap();
        let target = ConfigTarget::new(&store, Frontend::IBus, "frontend", "fixture").unwrap();
        let files = store.read(&FILES.map(str::to_owned)).unwrap().files;
        let mut session = Session {
            state_dir,
            target,
            installation: temporary.path().into(),
            files,
            observation: None,
        };
        drop(store);
        assert!(session.observe().unwrap().contains("基线"));
        let store = Store::open(&root, &session.state_dir).unwrap();
        assert!(
            session
                .prepare_manual(&store)
                .unwrap()
                .contains("IBus-Rime")
        );
        drop(store);
        assert!(session.observe().unwrap().contains("尚未发现"));
        std::fs::create_dir(root.join("build")).unwrap();
        std::fs::write(
            root.join("build/ibus_rime.yaml"),
            "style:\n  inline_preedit: false\n",
        )
        .unwrap();
        assert!(session.observe().unwrap().contains("运行态待确认"));
        std::fs::write(
            root.join(FILES[1]),
            "patch:\n  style/inline_preedit: true\n",
        )
        .unwrap();
        assert!(session.observe().unwrap_err().contains("源配置已变化"));
    }
}
