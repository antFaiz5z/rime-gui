//! 前端安装管理窗口。平台探测及交接在后台执行，扫描只消费经核对的结果。

use std::{cell::RefCell, rc::Rc, sync::mpsc, time::Duration};

use rime_gui_core::{
    config::Frontend,
    frontend_discovery::{Host, Target},
    frontend_installation::{
        installer::{Handoff, NativeInstaller},
        linux::{self, LinuxInstallCheck},
        removal::RemovalCheck,
        squirrel::{self, SquirrelInstallCheck},
        supported_frontends,
        weasel::{self, WeaselInstallCheck},
    },
};
use slint::{ComponentHandle, VecModel};

use super::{Workbench, refresh_and_schedule, startup, targets};
use crate::{InstallationChoiceData, WorkbenchWindow};

#[derive(Default)]
pub(super) struct State {
    busy: bool,
    status: String,
    guide: &'static str,
    current: Option<Operation>,
    checking_removal: Option<Target>,
    handed_off: bool,
    installer_files: Vec<tempfile::TempDir>,
}

impl State {
    pub(super) fn locks_target(&self, target: &Target) -> bool {
        self.checking_removal
            .as_ref()
            .or_else(|| self.current.as_ref().and_then(Operation::removal_target))
            .is_some_and(|planned| RemovalCheck::targets_overlap(planned, target))
    }
}

enum Operation {
    Squirrel(SquirrelInstallCheck),
    Weasel(WeaselInstallCheck),
    Linux(LinuxInstallCheck),
    Remove(RemovalCheck),
}

impl Operation {
    fn install(frontend: Frontend) -> Result<Self, String> {
        match frontend {
            Frontend::Squirrel => SquirrelInstallCheck::prepare().map(Self::Squirrel),
            Frontend::Weasel => WeaselInstallCheck::prepare().map(Self::Weasel),
            Frontend::Fcitx5 | Frontend::IBus => {
                LinuxInstallCheck::prepare(frontend).map(Self::Linux)
            }
        }
    }

    fn can_recheck(&self) -> bool {
        match self {
            Self::Squirrel(check) => check.can_recheck(),
            Self::Weasel(check) => check.can_recheck(),
            Self::Linux(check) => check.can_recheck(),
            Self::Remove(check) => check.can_recheck(),
        }
    }

    fn removal_target(&self) -> Option<&Target> {
        match self {
            Self::Remove(check) => check.pending_target(),
            _ => None,
        }
    }

    fn prepared_message(&self) -> String {
        match self {
            Self::Squirrel(check) => format!(
                "官方 PKG {} · arm64 / x86_64 · 系统授权后可能需要注销。\n{}",
                squirrel::EXPECTED_VERSION,
                check.status_message()
            ),
            Self::Weasel(check) => format!(
                "官方安装包 {} · 摘要可核验 · 手动运行需 Windows 管理员授权。\n{}",
                weasel::EXPECTED_VERSION,
                check.status_message()
            ),
            Self::Linux(check) => format!(
                "{}\n{} 请核对 APT 将安装的框架与依赖再确认。",
                check.description(),
                check.status_message()
            ),
            Self::Remove(check) => check.description(),
        }
    }

    fn command(&self) -> String {
        match self {
            Self::Linux(check) => check.manual_install_command(),
            Self::Remove(check) => check.preview_command().unwrap_or_default().into(),
            _ => String::new(),
        }
    }

    fn native(&self) -> Option<NativeInstaller> {
        match self {
            Self::Squirrel(_) => Some(NativeInstaller::Squirrel),
            Self::Weasel(_) => Some(NativeInstaller::Weasel),
            _ => None,
        }
    }

    fn cancel(&mut self) -> String {
        match self {
            Self::Squirrel(check) => check.cancel(),
            Self::Weasel(check) => check.cancel(),
            Self::Linux(check) => check.cancel(),
            Self::Remove(check) => check.cancel(),
        }
    }

    fn recheck(&mut self) -> String {
        match self {
            Self::Squirrel(check) => check.recheck(),
            Self::Weasel(check) => check.recheck(),
            Self::Linux(check) => check.recheck(),
            Self::Remove(check) => check.recheck(),
        }
    }
}

enum Update {
    Prepared(Operation),
    Rechecked(Operation, String),
    Native(Handoff),
}

fn host() -> Host {
    if cfg!(target_os = "macos") {
        Host::MacOS
    } else if cfg!(target_os = "windows") {
        Host::Windows
    } else {
        Host::Linux
    }
}

fn guide(frontend: Frontend, remove: bool) -> &'static str {
    match (frontend, remove) {
        (Frontend::Weasel, true) => {
            "https://support.microsoft.com/en-us/windows/apps/uninstall-or-remove-apps-and-programs-in-windows"
        }
        (Frontend::Squirrel, _) => squirrel::RELEASE_PAGE,
        (Frontend::Weasel, false) => weasel::RELEASE_PAGE,
        (Frontend::Fcitx5 | Frontend::IBus, _) => linux::guide_page_for_current_host(),
    }
}

fn rows(state: &Workbench) -> impl Iterator<Item = (Frontend, Option<&Target>)> {
    supported_frontends(host())
        .iter()
        .copied()
        .map(|frontend| (frontend, None))
        .chain(
            state
                .targets
                .entries()
                .iter()
                .map(|target| (target.frontend, Some(target))),
        )
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    let installation = &state.installations;
    let pending = installation
        .current
        .as_ref()
        .is_some_and(Operation::can_recheck);
    let choices = rows(state)
        .map(|(frontend, target)| {
            let (title, subtitle, status) = if let Some(target) = target {
                (
                    format!("{} · 已发现实例", targets::name(frontend)),
                    format!(
                        "版本 {} · {}",
                        targets::version(target),
                        target.installation.display()
                    ),
                    "可预览卸载范围并核对资料。",
                )
            } else {
                let source = match frontend {
                    Frontend::Squirrel => format!("官方 PKG {}", squirrel::EXPECTED_VERSION),
                    Frontend::Weasel => format!("官方安装器 {}", weasel::EXPECTED_VERSION),
                    Frontend::Fcitx5 | Frontend::IBus => "已核验的 Linux APT 渠道".into(),
                };
                (
                    format!("安装 {}", targets::name(frontend)),
                    source,
                    "先记录安装前状态，完成系统安装后返回复检。",
                )
            };
            InstallationChoiceData {
                title: title.into(),
                subtitle: subtitle.into(),
                status: status.into(),
                install_label: "生成安装计划".into(),
                uninstall_label: "预览卸载".into(),
                can_install: target.is_none() && !pending,
                can_uninstall: target.is_some() && !pending,
            }
        })
        .collect::<Vec<_>>();
    window.set_installation_choices(Rc::new(VecModel::from(choices)).into());
    window.set_installation_status(if installation.status.is_empty() {
        "选择前端生成安装计划，或选择已发现实例预览卸载。".into()
    } else {
        installation.status.as_str().into()
    });
    window.set_installation_busy(installation.busy);
    window.set_installation_can_recheck(pending);
    let installer = installation.current.as_ref().and_then(Operation::native);
    window.set_installation_can_handoff(pending && !installation.handed_off && installer.is_some());
    window
        .set_installation_handoff_label(installer.map_or("", NativeInstaller::action_label).into());
    window.set_installation_guide(installation.guide.into());
    window.set_installation_command(
        installation
            .current
            .as_ref()
            .filter(|_| pending)
            .map(Operation::command)
            .unwrap_or_default()
            .into(),
    );
}

fn blocked(state: &Workbench) -> Option<&'static str> {
    if state.sample_mode() {
        Some("请在本机环境中管理前端安装。")
    } else if state.targets.loading
        || state.busy
        || state.live.busy
        || state.platform_deployment.busy()
        || state.resource_cancel.is_some()
    {
        Some("配置、资源或前端任务进行中，请稍后重试。")
    } else if state.live.draft_count() > 0 {
        Some("请先应用或撤销当前配置草稿。")
    } else {
        None
    }
}

fn perform(
    window: &slint::Weak<WorkbenchWindow>,
    shared: &Rc<RefCell<Workbench>>,
    index: i32,
    action: &str,
) {
    let mut state = shared.borrow_mut();
    let result = (|| {
        let installation = &mut state.installations;
        if installation.busy {
            return Ok(());
        }
        if action == "cancel" {
            if let Some(current) = installation
                .current
                .as_mut()
                .filter(|current| current.can_recheck())
            {
                installation.status = current.cancel();
            }
            return Ok(());
        }
        if action != "recheck"
            && let Some(reason) = blocked(&state)
        {
            return Err(reason.to_owned());
        }
        let task: Box<dyn FnOnce() -> Result<Update, String> + Send> = match action {
            "install" | "uninstall" => {
                if state
                    .installations
                    .current
                    .as_ref()
                    .is_some_and(Operation::can_recheck)
                {
                    return Ok(());
                }
                let (frontend, target) = rows(&state)
                    .nth(usize::try_from(index).map_err(|_| "无效前端条目。")?)
                    .ok_or("前端条目已变化，请重新选择。")?;
                let target = target.cloned();
                let remove = action == "uninstall";
                state.installations.guide = guide(frontend, remove);
                state.installations.current = None;
                state.installations.handed_off = false;
                if remove {
                    let target = target.ok_or("请先选择要核验的卸载实例。")?;
                    state.installations.checking_removal = Some(target.clone());
                    Box::new(move || {
                        let mut check = RemovalCheck::prepare(target)?;
                        if check.can_recheck() {
                            let directory =
                                journal_dir().ok_or("无法定位本机应用资料目录，请手动核验。")?;
                            check.save(&directory)?;
                        }
                        Ok(Update::Prepared(Operation::Remove(check)))
                    })
                } else {
                    if target.is_some() {
                        return Err("请使用对应前端的安装计划入口。".into());
                    }
                    Box::new(move || Operation::install(frontend).map(Update::Prepared))
                }
            }
            "recheck" => {
                if !state
                    .installations
                    .current
                    .as_ref()
                    .is_some_and(Operation::can_recheck)
                {
                    return Ok(());
                }
                let mut current = state
                    .installations
                    .current
                    .take()
                    .ok_or("没有待复检的计划。")?;
                state.installations.checking_removal = current.removal_target().cloned();
                Box::new(move || {
                    let message = current.recheck();
                    Ok(Update::Rechecked(current, message))
                })
            }
            "handoff" => {
                let installation = &state.installations;
                if installation.handed_off {
                    return Ok(());
                }
                if installation.installer_files.len() >= 4 {
                    return Err("本次应用会话已保留多份安装器，请通过官方发布页手动处理。".into());
                }
                let native = installation
                    .current
                    .as_ref()
                    .filter(|current| current.can_recheck())
                    .and_then(Operation::native)
                    .ok_or("请先生成对应平台的安装计划。")?;
                Box::new(move || native.handoff().map(Update::Native))
            }
            _ => return Ok(()),
        };
        state.installations.busy = true;
        state.installations.status = if action == "handoff" {
            "正在下载并核验固定版本的官方安装器。".into()
        } else {
            "正在核对安装登记、包归属与实例。".into()
        };
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(task());
        });
        poll(receiver, window.clone(), shared.clone());
        Ok(())
    })();
    if let Err(message) = result {
        state.installations.status = message;
    }
    drop(state);
    refresh_and_schedule(window, shared);
}

fn poll(
    receiver: mpsc::Receiver<Result<Update, String>>,
    window: slint::Weak<WorkbenchWindow>,
    shared: Rc<RefCell<Workbench>>,
) {
    slint::Timer::single_shot(Duration::from_millis(30), move || {
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                if window.upgrade().is_some() {
                    poll(receiver, window, shared);
                }
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("核验中断，请重新核对系统状态。".into()),
        };
        let confirmed = {
            let mut state = shared.borrow_mut();
            let installation = &mut state.installations;
            installation.busy = false;
            installation.checking_removal = None;
            match result {
                Ok(Update::Prepared(current)) => {
                    installation.status = current.prepared_message();
                    installation.current = Some(current);
                    false
                }
                Ok(Update::Rechecked(current, message)) => {
                    let confirmed = !current.can_recheck();
                    installation.status = message;
                    installation.current = Some(current);
                    confirmed
                }
                Ok(Update::Native(outcome)) => {
                    installation.status = match outcome {
                        Handoff::Opened(directory) => {
                            installation.handed_off = true;
                            installation.installer_files.push(directory);
                            "已交给系统安装器。完成后返回复检；若在系统安装器中取消，可结束本次核验。".into()
                        }
                        Handoff::Revealed(directory) => {
                            installation.handed_off = true;
                            installation.installer_files.push(directory);
                            "已请求在资源管理器中定位已校验的安装包。请自行核对 Windows 提示，完成或取消后返回。".into()
                        }
                    };
                    false
                }
                Err(message) => {
                    installation.status = message;
                    false
                }
            }
        };
        if confirmed {
            targets::refresh(&window, &shared);
        }
        refresh_and_schedule(&window, &shared);
    });
}

pub(super) fn bind(window: &WorkbenchWindow, shared: Rc<RefCell<Workbench>>) {
    {
        let mut state = shared.borrow_mut();
        if !state.sample_mode()
            && let Some(directory) = journal_dir()
        {
            match RemovalCheck::resume(&directory) {
                Ok(Some(check)) => {
                    state.installations.status =
                        format!("已恢复待复检卸载记录。\n{}", check.description());
                    state.installations.guide = guide(check.frontend(), true);
                    state.installations.current = Some(Operation::Remove(check));
                }
                Ok(None) => (),
                Err(message) => state.installations.status = message,
            }
        }
    }
    let weak = window.as_weak();
    let opening = shared.clone();
    window.on_manage_installations(move || {
        if let Some(window) = weak.upgrade() {
            render(&window, &opening.borrow());
        }
    });
    let weak = window.as_weak();
    window.on_installation_action(move |index, action| {
        perform(&weak, &shared, index, action.as_str())
    });
}

fn journal_dir() -> Option<std::path::PathBuf> {
    startup::app_profile().map(|path| path.join("frontend-removals"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_removal_locks_the_instance_and_shared_user_directory() {
        let planned = Target {
            id: "primary".into(),
            frontend: Frontend::Squirrel,
            installation: "first-app".into(),
            user_dir: "shared-user-data".into(),
            shared_dir: None,
            tool: None,
            product_version: None,
            build_version: None,
            compiled_engine_version: None,
            module_files: Vec::new(),
            evidence: String::new(),
            runtime_confirmed: false,
        };
        let alternate = Target {
            id: "alternate".into(),
            installation: "other-app".into(),
            ..planned.clone()
        };
        let unrelated = Target {
            user_dir: "other-user-data".into(),
            ..alternate.clone()
        };
        let mut state = State {
            busy: true,
            checking_removal: Some(planned.clone()),
            ..State::default()
        };
        assert!(state.current.is_none());
        assert!(state.locks_target(&planned));
        assert!(state.locks_target(&alternate));
        assert!(!state.locks_target(&unrelated));
        state.checking_removal = None;
        assert!(!state.locks_target(&planned));
    }
}
