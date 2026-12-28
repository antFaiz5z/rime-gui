//! 已选前端的显式部署请求和编译产物核对。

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
    frontend_deploy::{NativeDeployment, RequestOutcome, SelectedInstallation},
    frontend_discovery::Target,
    squirrel_settings::state_directory,
};

use super::{Workbench, WorkbenchWindow, refresh_and_schedule, startup};

const IBUS_FILES: [&str; 2] = ["ibus_rime.yaml", "ibus_rime.custom.yaml"];
const WEASEL_FILES: [&str; 2] = ["weasel.yaml", "weasel.custom.yaml"];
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
            || cfg!(target_os = "windows") && target.frontend == Frontend::Weasel
    }

    pub(super) fn observation_available(target: &Target) -> bool {
        Self::available(target) && matches!(target.frontend, Frontend::IBus | Frontend::Weasel)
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
    weasel_binding: Option<SelectedInstallation>,
}

fn state_base() -> Result<PathBuf, String> {
    if cfg!(target_os = "windows") {
        return startup::app_profile()
            .map(|root| root.join("targets"))
            .ok_or_else(|| "无法定位当前用户的状态目录（LOCALAPPDATA）".into());
    }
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
        if discovered.frontend == Frontend::Weasel && !discovered.user_dir.is_dir() {
            return Err("小狼毫用户目录尚不可访问，请先在当前会话启动小狼毫".into());
        }
        let state_dir = state_directory(discovered, &state_base()?)?;
        let store =
            Store::open(&discovered.user_dir, &state_dir).map_err(|error| error.to_string())?;
        store.last_expected().map_err(|error| error.to_string())?;
        let target = ConfigTarget::new(&store, discovered.frontend, "frontend", &discovered.id)
            .map_err(|error| error.to_string())?;
        let source_names = match discovered.frontend {
            Frontend::IBus => IBUS_FILES.as_slice(),
            Frontend::Weasel => WEASEL_FILES.as_slice(),
            _ => &[],
        };
        let files = store
            .read(
                &source_names
                    .iter()
                    .map(|name| (*name).into())
                    .collect::<Vec<_>>(),
            )
            .map_err(|error| error.to_string())?
            .files;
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
                weasel_binding: None,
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

    fn capture_observation(&mut self, store: &Store, patch: &str) -> Result<(), String> {
        self.unchanged(store)?;
        self.observation = explicit_expected(&self.files, patch)?
            .map(|expected| BuildObservation::capture_frontend(&self.target, expected))
            .transpose()?;
        Ok(())
    }

    fn prepare_manual(&mut self, store: &Store) -> Result<String, String> {
        self.capture_observation(store, IBUS_FILES[1])?;
        Ok(if self.observation.is_some() {
            "请从 IBus-Rime 菜单执行重新部署，完成后选择「核对编译产物」。当前仅核对明确设置的行内预编辑值，运行态待确认。"
        } else {
            "请从 IBus-Rime 菜单执行重新部署。当前补丁没有可比对的行内预编辑布尔值，完成情况需在输入法中确认。"
        }.into())
    }

    fn request_weasel(&mut self, store: &Store, discovered: &Target) -> Result<String, String> {
        let selected = SelectedInstallation::from_discovery(self.target.clone(), discovered)?;
        let mut deployment = NativeDeployment::new(selected.clone(), Duration::from_secs(60))?;
        self.capture_observation(store, WEASEL_FILES[1])?;
        deployment.request_target(&self.target);
        let outcome = deployment.last_outcome();
        if outcome != Some(RequestOutcome::Accepted) {
            self.observation = None;
        } else if self.observation.is_some() {
            self.weasel_binding = Some(selected);
        }
        Ok(weasel_request_message(outcome, self.observation.is_some()).into())
    }

    fn observe(&self) -> Result<String, String> {
        let weasel = self.target.frontend == Frontend::Weasel;
        let Some(observation) = &self.observation else {
            return Ok(if weasel {
                "当前没有可核对的小狼毫部署基线。需要一次已受理的部署及明确设置的行内预编辑值。"
            } else {
                "当前没有可核对的部署基线，请先选择重新部署并按 IBus-Rime 菜单指引操作。"
            }
            .into());
        };
        let store = Store::open(self.target.directory(), &self.state_dir)
            .map_err(|error| error.to_string())?;
        if weasel
            && !self
                .weasel_binding
                .as_ref()
                .is_some_and(SelectedInstallation::is_current)
        {
            return Err("小狼毫运行实例或安装登记已变化，请重新部署后再核对产物".into());
        }
        self.unchanged(&store)?;
        let observed = observation.observe(&self.target)?;
        self.unchanged(&store)?;
        Ok(match observed {
            Observation::Pending => "尚未发现本次的新编译产物 · 运行态待确认",
            Observation::CompatibleArtifact if weasel => {
                "新编译产物与预期一致 · 小狼毫运行态待确认"
            }
            Observation::CompatibleArtifact => "新编译产物与预期一致 · IBus 运行态待确认",
            Observation::IncompatibleArtifact if weasel => {
                "新编译产物与预期不一致 · 请核对小狼毫配置"
            }
            Observation::IncompatibleArtifact => "新编译产物与预期不一致 · 请核对 IBus 配置",
            Observation::TargetChanged => "部署目标已变化，请重新准备部署",
        }
        .into())
    }
}

fn explicit_expected(
    files: &BTreeMap<String, Option<Vec<u8>>>,
    patch: &str,
) -> Result<Option<BTreeMap<String, ConfigValue>>, String> {
    let Some(bytes) = files.get(patch).and_then(Option::as_deref) else {
        return Ok(None);
    };
    let yaml = std::str::from_utf8(bytes).map_err(|_| "前端补丁需要 UTF-8")?;
    match patch_value(yaml, FIELD).map_err(|error| error.to_string())? {
        Some(value @ ConfigValue::Bool(_)) => Ok(Some(BTreeMap::from([(FIELD.into(), value)]))),
        _ => Ok(None),
    }
}

fn weasel_request_message(outcome: Option<RequestOutcome>, has_baseline: bool) -> &'static str {
    match outcome {
        Some(RequestOutcome::Accepted) if has_baseline => {
            "小狼毫部署器已退出 · 可核对编译产物，运行态待确认"
        }
        Some(RequestOutcome::Accepted) => {
            "小狼毫部署器已退出 · 无可比对的行内预编辑值，请在输入法中确认"
        }
        Some(RequestOutcome::PermissionDenied) => "小狼毫部署器启动被系统拒绝 · 请核对部署工具权限",
        Some(RequestOutcome::CompileFailed) => "小狼毫本次部署日志报告编译异常 · 请核对配置后重试",
        Some(RequestOutcome::TimedOut) => "小狼毫部署超时 · 结果待确认，请在输入法中检查",
        Some(RequestOutcome::Failed) => "小狼毫部署器未正常完成 · 请核对部署日志",
        _ => "小狼毫部署未能确认 · 请检查所选实例及当前会话",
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
            || (action == 3 && !State::observation_available(&target))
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
                let current = session
                    .as_ref()
                    .ok_or("请先执行重新部署，记录本次产物基线")?;
                return current.observe();
            }
            // 每次重新部署都重新读取源文件，并建立本次观察基线。
            drop(session.take());
            let (mut current, store) = Session::open(&target)?;
            let message = match target.frontend {
                Frontend::IBus | Frontend::Weasel => {
                    let message = if target.frontend == Frontend::IBus {
                        current.prepare_manual(&store)?
                    } else {
                        current.request_weasel(&store, &target)?
                    };
                    session = Some(current);
                    message
                }
                Frontend::Fcitx5 => {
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
                }
                Frontend::Squirrel => return Err("请从鼠须管配置会话发起部署".into()),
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
        let patch = IBUS_FILES[1];
        let mut files = BTreeMap::from([(patch.into(), None)]);
        assert!(explicit_expected(&files, patch).unwrap().is_none());
        files.insert(
            patch.into(),
            Some(b"patch:\n  style/inline_preedit: false\n".to_vec()),
        );
        assert_eq!(
            explicit_expected(&files, patch).unwrap().unwrap()[FIELD],
            ConfigValue::Bool(false)
        );
        files.insert(
            patch.into(),
            Some(b"patch:\n  style/inline_preedit: 'false'\n".to_vec()),
        );
        assert!(explicit_expected(&files, patch).unwrap().is_none());
    }

    #[test]
    fn weasel_observation_uses_only_the_weasel_patch() {
        let files = BTreeMap::from([
            (
                IBUS_FILES[1].into(),
                Some(b"patch:\n  style/inline_preedit: true\n".to_vec()),
            ),
            (
                WEASEL_FILES[1].into(),
                Some(b"patch:\n  style/inline_preedit: false\n".to_vec()),
            ),
        ]);
        assert_eq!(
            explicit_expected(&files, WEASEL_FILES[1]).unwrap().unwrap()[FIELD],
            ConfigValue::Bool(false)
        );
    }

    #[test]
    fn weasel_process_and_compiler_failures_are_distinct_from_acceptance() {
        for (outcome, message) in [
            (RequestOutcome::Accepted, "运行态待确认"),
            (RequestOutcome::TimedOut, "超时"),
            (RequestOutcome::PermissionDenied, "系统拒绝"),
            (RequestOutcome::CompileFailed, "编译异常"),
        ] {
            assert!(weasel_request_message(Some(outcome), true).contains(message));
        }
        assert!(weasel_request_message(Some(RequestOutcome::Accepted), false).contains("无可比对"));
    }

    #[test]
    fn manual_observation_requires_fresh_artifact_and_unchanged_source() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("user");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(
            root.join(IBUS_FILES[1]),
            "patch:\n  style/inline_preedit: false\n",
        )
        .unwrap();
        let state_dir = temporary.path().join("state");
        let store = Store::open(&root, &state_dir).unwrap();
        let target = ConfigTarget::new(&store, Frontend::IBus, "frontend", "fixture").unwrap();
        let files = store.read(&IBUS_FILES.map(str::to_owned)).unwrap().files;
        let mut session = Session {
            state_dir,
            target,
            installation: temporary.path().into(),
            files,
            observation: None,
            weasel_binding: None,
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
            root.join(IBUS_FILES[1]),
            "patch:\n  style/inline_preedit: true\n",
        )
        .unwrap();
        assert!(session.observe().unwrap_err().contains("源配置已变化"));
    }
}
