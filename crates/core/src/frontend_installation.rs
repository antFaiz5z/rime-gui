//! 前端安装、卸载计划与复检状态。
//!
//! 该模块只描述业务边界，不直接启动系统安装器或删除文件。外部工具交接后，
//! 必须重新调用发现层确认结果，不能把“安装器已启动”当成安装完成。

use std::path::{Path, PathBuf};

use crate::{
    config::Frontend,
    frontend_discovery::{Host, Target},
};

pub mod installer;
pub mod linux;
pub mod removal;
pub mod squirrel;
pub mod weasel;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallationAction {
    Install,
    Uninstall,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallationSource {
    MacOfficialPkg,
    MacHomebrew,
    WindowsOfficialInstaller,
    WindowsSystemUninstaller,
    LinuxApt,
    LinuxDnf,
    LinuxPacman,
    ManualGuidance,
}

impl InstallationSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::MacOfficialPkg => "鼠须管官方 PKG",
            Self::MacHomebrew => "Homebrew cask",
            Self::WindowsOfficialInstaller => "小狼毫官方安装器",
            Self::WindowsSystemUninstaller => "Windows 应用卸载入口",
            Self::LinuxApt => "APT 软件包",
            Self::LinuxDnf => "DNF 软件包",
            Self::LinuxPacman => "Pacman 软件包",
            Self::ManualGuidance => "手动核验与指引",
        }
    }

    pub fn trusted_for(&self, host: Host, frontend: Frontend, action: InstallationAction) -> bool {
        matches!(
            (host, frontend, action, self),
            (
                Host::MacOS,
                Frontend::Squirrel,
                InstallationAction::Install,
                Self::MacOfficialPkg,
            ) | (
                Host::MacOS,
                Frontend::Squirrel,
                InstallationAction::Install,
                Self::MacHomebrew
            ) | (
                Host::MacOS,
                Frontend::Squirrel,
                InstallationAction::Uninstall,
                Self::MacHomebrew
            ) | (
                Host::Windows,
                Frontend::Weasel,
                InstallationAction::Install,
                Self::WindowsOfficialInstaller,
            ) | (
                Host::Windows,
                Frontend::Weasel,
                InstallationAction::Uninstall,
                Self::WindowsSystemUninstaller,
            ) | (
                Host::Linux,
                Frontend::Fcitx5 | Frontend::IBus,
                _,
                Self::LinuxApt
            ) | (
                Host::Linux,
                Frontend::Fcitx5 | Frontend::IBus,
                _,
                Self::LinuxDnf
            ) | (
                Host::Linux,
                Frontend::Fcitx5 | Frontend::IBus,
                _,
                Self::LinuxPacman
            )
        )
    }

    pub fn default_for(host: Host, frontend: Frontend, action: InstallationAction) -> Self {
        match (host, frontend, action) {
            (Host::MacOS, Frontend::Squirrel, InstallationAction::Install) => Self::MacOfficialPkg,
            (Host::MacOS, Frontend::Squirrel, InstallationAction::Uninstall) => {
                Self::ManualGuidance
            }
            (Host::Windows, Frontend::Weasel, InstallationAction::Install) => {
                Self::WindowsOfficialInstaller
            }
            (Host::Windows, Frontend::Weasel, InstallationAction::Uninstall) => {
                Self::WindowsSystemUninstaller
            }
            (Host::Linux, Frontend::Fcitx5 | Frontend::IBus, _) => Self::LinuxApt,
            _ => Self::ManualGuidance,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallationOperationState {
    NotFound,
    Discovered,
    InstallPlanned,
    UninstallPlanned,
    HandedOff,
    AwaitingRecheck,
    Installed,
    Removed,
    Cancelled,
    PermissionDenied,
    AwaitingRestart,
    ResultUnknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DataRetention {
    pub configuration: bool,
    pub learning_dictionary: bool,
    pub sync_directory: bool,
    pub backups: bool,
}

impl Default for DataRetention {
    fn default() -> Self {
        Self {
            configuration: true,
            learning_dictionary: true,
            sync_directory: true,
            backups: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallationEvidence {
    pub generation: u64,
    pub target_id: Option<String>,
    pub frontend: Frontend,
    pub version: Option<String>,
    pub architecture: Option<String>,
    pub installation: Option<PathBuf>,
    pub user_dir: Option<PathBuf>,
    pub source: InstallationSource,
    pub source_verified: bool,
    pub framework_verified: bool,
}

impl InstallationEvidence {
    pub fn from_target(target: &Target, generation: u64, source: InstallationSource) -> Self {
        Self {
            generation,
            target_id: Some(target.id.clone()),
            frontend: target.frontend,
            version: target
                .product_version
                .clone()
                .or_else(|| target.build_version.clone()),
            architecture: None,
            installation: Some(target.installation.clone()),
            user_dir: Some(target.user_dir.clone()),
            source,
            source_verified: false,
            framework_verified: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallationPlan {
    pub action: InstallationAction,
    pub host: Host,
    pub frontend: Frontend,
    pub source: InstallationSource,
    pub architecture: Option<String>,
    pub expected_version: Option<String>,
    pub expected_installation: Option<PathBuf>,
    pub target_id: Option<String>,
    pub user_dir: Option<PathBuf>,
    pub generation: u64,
    pub dependencies: Vec<String>,
    pub retain: DataRetention,
    pub state: InstallationOperationState,
    pub evidence: Option<InstallationEvidence>,
}

impl InstallationPlan {
    pub fn install(
        host: Host,
        frontend: Frontend,
        generation: u64,
        source: InstallationSource,
        architecture: Option<String>,
    ) -> Result<Self, String> {
        if !supported_frontends(host).contains(&frontend) {
            return Err("当前平台不支持该输入法前端".into());
        }
        Ok(Self {
            action: InstallationAction::Install,
            host,
            frontend,
            source,
            architecture,
            expected_version: None,
            expected_installation: None,
            target_id: None,
            user_dir: None,
            generation,
            dependencies: dependencies(frontend),
            retain: DataRetention::default(),
            state: InstallationOperationState::InstallPlanned,
            evidence: None,
        })
    }

    pub fn uninstall(
        host: Host,
        target: &Target,
        generation: u64,
        source: InstallationSource,
    ) -> Result<Self, String> {
        if !supported_frontends(host).contains(&target.frontend) {
            return Err("当前平台不支持该输入法前端".into());
        }
        Ok(Self {
            action: InstallationAction::Uninstall,
            host,
            frontend: target.frontend,
            source,
            architecture: None,
            expected_version: target
                .product_version
                .clone()
                .or_else(|| target.build_version.clone()),
            expected_installation: Some(target.installation.clone()),
            target_id: Some(target.id.clone()),
            user_dir: Some(target.user_dir.clone()),
            generation,
            dependencies: dependencies(target.frontend),
            retain: DataRetention::default(),
            state: InstallationOperationState::UninstallPlanned,
            evidence: Some(InstallationEvidence::from_target(
                target, generation, source,
            )),
        })
    }

    pub fn can_handoff(&self) -> bool {
        // 鼠须管使用独立的官方 PKG 核验流程，通用计划不能跳过该流程。
        if self.frontend == Frontend::Squirrel {
            return false;
        }
        matches!(
            self.state,
            InstallationOperationState::InstallPlanned
                | InstallationOperationState::UninstallPlanned
        ) && self
            .source
            .trusted_for(self.host, self.frontend, self.action)
    }

    pub fn handoff(&mut self) -> Result<(), String> {
        if !self.can_handoff() {
            return Err("当前渠道只能提供手动核验，不能自动交接".into());
        }
        self.state = InstallationOperationState::HandedOff;
        Ok(())
    }

    pub fn await_recheck(&mut self) -> Result<(), String> {
        if self.state != InstallationOperationState::HandedOff {
            return Err("只有已交接的安装操作才能等待复检".into());
        }
        self.state = InstallationOperationState::AwaitingRecheck;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.state = InstallationOperationState::Cancelled;
    }

    pub fn permission_denied(&mut self) {
        self.state = InstallationOperationState::PermissionDenied;
    }

    pub fn mark_awaiting_restart(&mut self) {
        self.state = InstallationOperationState::AwaitingRestart;
    }

    pub fn mark_result_unknown(&mut self) {
        self.state = InstallationOperationState::ResultUnknown;
    }

    pub fn is_stale(&self, generation: u64, current: Option<&Target>) -> bool {
        if generation != self.generation {
            return true;
        }
        match (&self.target_id, current) {
            (Some(expected), Some(target)) => {
                expected != &target.id
                    || target.frontend != self.frontend
                    || self.expected_installation.as_deref() != Some(target.installation.as_path())
                    || self.user_dir.as_deref() != Some(target.user_dir.as_path())
            }
            (Some(_), None) if self.action == InstallationAction::Uninstall => true,
            _ => false,
        }
    }

    pub fn recheck(&mut self, generation: u64, targets: &[Target]) -> Result<bool, String> {
        if self.state != InstallationOperationState::AwaitingRecheck {
            return Err("当前操作尚未进入复检阶段".into());
        }
        if generation != self.generation {
            return Err("安装计划已过期，请重新检测后再试".into());
        }
        match self.action {
            InstallationAction::Install => {
                if targets
                    .iter()
                    .any(|target| target.frontend == self.frontend)
                {
                    return Err("找到实例，请用对应渠道核对本次安装登记。".into());
                }
                Ok(false)
            }
            InstallationAction::Uninstall => {
                let remains = self
                    .target_id
                    .as_deref()
                    .is_some_and(|id| targets.iter().any(|target| target.id == id));
                if !remains {
                    Err("扫描未找到实例，请独立复核原路径和卸载登记。".into())
                } else {
                    Ok(false)
                }
            }
        }
    }

    pub fn installation_path(&self) -> Option<&Path> {
        self.expected_installation.as_deref()
    }
}

pub fn supported_frontends(host: Host) -> &'static [Frontend] {
    match host {
        Host::MacOS => &[Frontend::Squirrel],
        Host::Windows => &[Frontend::Weasel],
        Host::Linux => &[Frontend::Fcitx5, Frontend::IBus],
    }
}

fn dependencies(frontend: Frontend) -> Vec<String> {
    match frontend {
        Frontend::Squirrel => vec!["macOS 输入源".into(), "鼠须管应用包".into()],
        Frontend::Weasel => vec!["Windows 输入法组件".into(), "小狼毫安装器".into()],
        Frontend::Fcitx5 => vec!["Fcitx5 框架".into(), "fcitx5-rime 软件包".into()],
        Frontend::IBus => vec!["IBus 框架".into(), "ibus-rime 软件包".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension_status::NativeModule;

    fn target(root: &Path, id: &str, frontend: Frontend) -> Target {
        Target {
            id: id.into(),
            frontend,
            installation: root.join(format!("{id}.app")),
            user_dir: root.join(format!("{id}-user")),
            shared_dir: None,
            tool: None,
            product_version: Some("1.0.0".into()),
            build_version: None,
            compiled_engine_version: None,
            module_files: Vec::<(NativeModule, PathBuf)>::new(),
            evidence: "fixture".into(),
            runtime_confirmed: false,
        }
    }

    #[test]
    fn supported_frontends_follow_host() {
        assert_eq!(supported_frontends(Host::MacOS), &[Frontend::Squirrel]);
        assert_eq!(supported_frontends(Host::Windows), &[Frontend::Weasel]);
        assert_eq!(
            supported_frontends(Host::Linux),
            &[Frontend::Fcitx5, Frontend::IBus]
        );
    }

    #[test]
    fn unknown_source_only_allows_manual_guidance() {
        let mut plan = InstallationPlan::install(
            Host::MacOS,
            Frontend::Squirrel,
            3,
            InstallationSource::ManualGuidance,
            None,
        )
        .unwrap();
        assert!(!plan.can_handoff());
        assert!(plan.handoff().is_err());
        plan.cancel();
        assert_eq!(plan.state, InstallationOperationState::Cancelled);
    }

    #[test]
    fn handoff_never_marks_installation_complete_without_recheck() {
        let mut plan = InstallationPlan::install(
            Host::Windows,
            Frontend::Weasel,
            4,
            InstallationSource::WindowsOfficialInstaller,
            Some("x86_64".into()),
        )
        .unwrap();
        plan.handoff().unwrap();
        assert_eq!(plan.state, InstallationOperationState::HandedOff);
        plan.await_recheck().unwrap();
        assert_eq!(plan.state, InstallationOperationState::AwaitingRecheck);
        assert!(!plan.recheck(4, &[]).unwrap());
        assert_eq!(plan.state, InstallationOperationState::AwaitingRecheck);
    }

    #[test]
    fn uninstall_preserves_user_data_and_requires_same_instance() {
        let root = tempfile::tempdir().unwrap();
        let original = target(root.path(), "one", Frontend::Squirrel);
        let plan =
            InstallationPlan::uninstall(Host::MacOS, &original, 8, InstallationSource::MacHomebrew)
                .unwrap();
        assert_eq!(plan.retain, DataRetention::default());
        assert!(plan.is_stale(8, Some(&target(root.path(), "two", Frontend::Squirrel))));
        assert!(!plan.is_stale(8, Some(&original)));
    }

    #[test]
    fn install_recheck_rejects_unverified_instance_and_stale_generation() {
        let root = tempfile::tempdir().unwrap();
        let discovered = target(root.path(), "new", Frontend::Weasel);
        let mut plan = InstallationPlan::install(
            Host::Windows,
            Frontend::Weasel,
            9,
            InstallationSource::WindowsOfficialInstaller,
            None,
        )
        .unwrap();
        plan.handoff().unwrap();
        plan.await_recheck().unwrap();
        assert!(plan.recheck(9, &[discovered]).is_err());
        assert_eq!(plan.state, InstallationOperationState::AwaitingRecheck);
        assert!(plan.target_id.is_none());
        assert!(plan.recheck(8, &[]).is_err());
    }

    #[test]
    fn generic_squirrel_plan_cannot_bypass_package_verification() {
        let mut plan = InstallationPlan::install(
            Host::MacOS,
            Frontend::Squirrel,
            9,
            InstallationSource::MacOfficialPkg,
            None,
        )
        .unwrap();
        assert!(plan.handoff().is_err());
        assert!(plan.await_recheck().is_err());
        assert_eq!(plan.state, InstallationOperationState::InstallPlanned);
    }
}
