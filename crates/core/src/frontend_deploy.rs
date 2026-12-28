//! 前端部署请求绑定已选择的安装实例。命令返回后保留待确认，完成证据由观察器提供。

use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    config::{ConfigTarget, Frontend},
    deployment::{DeploymentAdapter, DeploymentResult, DeploymentTicket},
    frontend_discovery::Target,
};

mod weasel;

#[derive(Clone, Debug)]
pub struct SelectedInstallation {
    target: ConfigTarget,
    registration: PathBuf,
    executable: PathBuf,
    discovered: Option<Target>,
    weasel_server: Option<weasel::ServerInstance>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestOutcome {
    Accepted,
    Failed,
    PermissionDenied,
    CompileFailed,
    TimedOut,
    Unavailable,
    TargetChanged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeploymentRoute {
    NativeCommand,
    VerifiedSessionRequired,
    ManualMenu,
}

pub fn route(frontend: Frontend) -> DeploymentRoute {
    match frontend {
        Frontend::Squirrel | Frontend::Weasel => DeploymentRoute::NativeCommand,
        Frontend::Fcitx5 => DeploymentRoute::VerifiedSessionRequired,
        Frontend::IBus => DeploymentRoute::ManualMenu,
    }
}

pub fn guidance(frontend: Frontend) -> &'static str {
    match frontend {
        Frontend::Squirrel => {
            "使用所选鼠须管安装实例请求重载，完成后核对本次目标的配置与部署记录。"
        }
        Frontend::Weasel => "使用所选小狼毫部署器，完成后核对日志及有效配置。",
        Frontend::Fcitx5 => {
            "需要当前会话验证 Controller1.SetConfig 的 sv 签名及 Rime deploy 动作，随后核对部署结果。"
        }
        Frontend::IBus => "请从 IBus-Rime 输入法菜单执行重新部署，完成后核对目标有效配置。",
    }
}

fn ordinary_ancestors(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("安装位置需要完整路径".into());
    }
    for part in path.ancestors() {
        let metadata = fs::symlink_metadata(part).map_err(|_| "无法核对前端安装位置")?;
        if metadata.is_symlink() {
            return Err("前端安装位置包含未核对的链接".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err("前端安装位置包含未核对的重解析点".into());
            }
        }
    }
    Ok(())
}

impl SelectedInstallation {
    /// 只将选中发现记录的安装、用户目录与配置事务绑定。
    pub fn from_discovery(target: ConfigTarget, installation: &Target) -> Result<Self, String> {
        if target.instance != installation.id
            || target.frontend != installation.frontend
            || fs::canonicalize(&installation.user_dir).as_deref().ok() != Some(target.directory())
        {
            return Err("配置目标与选中的安装实例不一致".into());
        }
        let executable = match target.frontend {
            Frontend::Squirrel => installation.installation.join("Contents/MacOS/Squirrel"),
            Frontend::Weasel => installation
                .tool
                .clone()
                .ok_or("没有找到所选实例的部署器")?,
            _ => return Err(guidance(target.frontend).into()),
        };
        let mut selected = Self::new(target, &installation.installation, executable)?;
        match selected.target.frontend {
            Frontend::Squirrel => {
                if !crate::deployment_observation::squirrel_running(installation)? {
                    return Err("尚未核实选中安装实例与运行前端相符".into());
                }
            }
            Frontend::Weasel => selected.weasel_server = Some(weasel::bound_server(installation)?),
            _ => return Err(guidance(selected.target.frontend).into()),
        }
        selected.discovered = Some(installation.clone());
        Ok(selected)
    }

    /// registration 来自目标发现层确认的安装位置，不能以用户目录代替安装实例。
    fn new(
        target: ConfigTarget,
        registration: impl AsRef<Path>,
        executable: impl AsRef<Path>,
    ) -> Result<Self, String> {
        ordinary_ancestors(registration.as_ref())?;
        ordinary_ancestors(executable.as_ref())?;
        let installation = Self {
            target,
            registration: fs::canonicalize(registration).map_err(|_| "无法核对安装实例")?,
            executable: fs::canonicalize(executable).map_err(|_| "无法核对部署工具")?,
            discovered: None,
            weasel_server: None,
        };
        installation.validate()?;
        Ok(installation)
    }

    fn validate(&self) -> Result<(), String> {
        ordinary_ancestors(&self.registration)?;
        ordinary_ancestors(&self.executable)?;
        if !self.registration.is_dir() || !self.executable.is_file() {
            return Err("安装实例或部署工具不可用".into());
        }
        let expected = match self.target.frontend {
            Frontend::Squirrel => {
                if self
                    .registration
                    .extension()
                    .is_none_or(|value| value != "app")
                {
                    return Err("鼠须管实例需要应用包位置".into());
                }
                self.registration.join("Contents/MacOS/Squirrel")
            }
            Frontend::Weasel => self.registration.join("WeaselDeployer.exe"),
            _ => return Err(guidance(self.target.frontend).into()),
        };
        if expected != self.executable {
            return Err("部署工具与所选安装实例不一致".into());
        }
        Ok(())
    }

    /// 复核当前安装、配置目录及已绑定的运行实例。
    pub fn is_current(&self) -> bool {
        if self.validate().is_err() {
            return false;
        }
        let Some(discovered) = &self.discovered else {
            return true;
        };
        if fs::canonicalize(&discovered.user_dir).as_deref().ok() != Some(self.target.directory()) {
            return false;
        }
        match discovered.frontend {
            Frontend::Squirrel => {
                crate::deployment_observation::squirrel_running(discovered) == Ok(true)
            }
            Frontend::Weasel => self.weasel_server.is_some_and(|server| {
                weasel::bound_server(discovered).is_ok_and(|current| current == server)
            }),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ProcessOutcome {
    Accepted,
    Failed,
    PermissionDenied,
    CompileFailed,
    TimedOut,
    Unavailable,
}

trait Runner {
    fn run(&mut self, installation: &SelectedInstallation, timeout: Duration) -> ProcessOutcome;
}

struct ProcessRunner;

fn spawn_failure(frontend: Frontend, error: &io::Error) -> ProcessOutcome {
    if error.kind() == io::ErrorKind::PermissionDenied
        || (frontend == Frontend::Weasel && matches!(error.raw_os_error(), Some(5 | 740 | 1314)))
    {
        return ProcessOutcome::PermissionDenied;
    }
    ProcessOutcome::Failed
}

impl Runner for ProcessRunner {
    fn run(&mut self, installation: &SelectedInstallation, timeout: Duration) -> ProcessOutcome {
        let argument = match installation.target.frontend {
            Frontend::Squirrel if cfg!(target_os = "macos") => "--reload",
            Frontend::Weasel if cfg!(target_os = "windows") => "/deploy",
            _ => return ProcessOutcome::Unavailable,
        };
        let mut command = Command::new(&installation.executable);
        command
            .arg(argument)
            .current_dir(&installation.registration)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // stderr 随本次部署进程捕获。共享日志目录中的旧记录不参与判定。
        let mut log = None;
        if installation.target.frontend == Frontend::Weasel {
            let Ok(file) = tempfile::tempfile() else {
                return ProcessOutcome::Unavailable;
            };
            let Ok(writer) = file.try_clone() else {
                return ProcessOutcome::Unavailable;
            };
            command.stderr(writer);
            log = Some(file);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return spawn_failure(installation.target.frontend, &error),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return completed_process(status.success(), log.as_mut()),
                Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(10)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return ProcessOutcome::TimedOut;
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return ProcessOutcome::Failed;
                }
            }
        }
    }
}

fn completed_process(succeeded: bool, log: Option<&mut fs::File>) -> ProcessOutcome {
    if !succeeded {
        return ProcessOutcome::Failed;
    }
    if log.is_some_and(weasel_compile_failed) {
        return ProcessOutcome::CompileFailed;
    }
    ProcessOutcome::Accepted
}

fn weasel_compile_failed(log: &mut fs::File) -> bool {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    if log.seek(SeekFrom::Start(0)).is_err()
        || log.take(LIMIT + 1).read_to_end(&mut bytes).is_err()
        || bytes.len() as u64 > LIMIT
    {
        return false;
    }
    weasel::compile_failure_in_log(&String::from_utf8_lossy(&bytes))
}

pub struct NativeDeployment {
    installation: SelectedInstallation,
    timeout: Duration,
    outcome: Option<RequestOutcome>,
}

impl NativeDeployment {
    pub fn new(installation: SelectedInstallation, timeout: Duration) -> Result<Self, String> {
        if timeout.is_zero() || timeout > Duration::from_secs(60) {
            return Err("部署请求时限需要在 0 到 60 秒之间".into());
        }
        installation.validate()?;
        Ok(Self {
            installation,
            timeout,
            outcome: None,
        })
    }

    pub fn last_outcome(&self) -> Option<RequestOutcome> {
        self.outcome
    }

    pub fn request_target(&mut self, target: &ConfigTarget) -> DeploymentResult {
        self.request_with(target, &mut ProcessRunner)
    }

    fn request_with(
        &mut self,
        target: &ConfigTarget,
        runner: &mut impl Runner,
    ) -> DeploymentResult {
        let outcome = if target != &self.installation.target {
            RequestOutcome::TargetChanged
        } else if !self.installation.is_current() {
            RequestOutcome::Unavailable
        } else {
            match runner.run(&self.installation, self.timeout) {
                ProcessOutcome::Accepted => RequestOutcome::Accepted,
                ProcessOutcome::Failed => RequestOutcome::Failed,
                ProcessOutcome::PermissionDenied => RequestOutcome::PermissionDenied,
                ProcessOutcome::CompileFailed => RequestOutcome::CompileFailed,
                ProcessOutcome::TimedOut => RequestOutcome::TimedOut,
                ProcessOutcome::Unavailable => RequestOutcome::Unavailable,
            }
        };
        self.outcome = Some(outcome);
        match outcome {
            RequestOutcome::Accepted => DeploymentResult::Accepted,
            RequestOutcome::TimedOut | RequestOutcome::Unavailable => DeploymentResult::Unknown,
            RequestOutcome::Failed
            | RequestOutcome::PermissionDenied
            | RequestOutcome::CompileFailed
            | RequestOutcome::TargetChanged => DeploymentResult::Failed,
        }
    }
}

impl DeploymentAdapter for NativeDeployment {
    fn request(&mut self, ticket: &DeploymentTicket) -> DeploymentResult {
        self.request_with(&ticket.target, &mut ProcessRunner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_store::Store;

    struct FakeRunner {
        response: ProcessOutcome,
        calls: usize,
    }
    impl Runner for FakeRunner {
        fn run(&mut self, _: &SelectedInstallation, _: Duration) -> ProcessOutcome {
            self.calls += 1;
            self.response
        }
    }

    fn fixture(frontend: Frontend) -> (tempfile::TempDir, Store, NativeDeployment) {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let user = root.join("user");
        fs::create_dir(&user).unwrap();
        let store = Store::open(&user, root.join("state")).unwrap();
        let target = ConfigTarget::new(&store, frontend, "synthetic", "selected-instance").unwrap();
        let registration = root.join(if frontend == Frontend::Squirrel {
            "Squirrel.app"
        } else {
            "Weasel"
        });
        let executable = registration.join(if frontend == Frontend::Squirrel {
            "Contents/MacOS/Squirrel"
        } else {
            "WeaselDeployer.exe"
        });
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, b"fixture only, never executed").unwrap();
        let selected = SelectedInstallation::new(target, &registration, &executable).unwrap();
        let adapter = NativeDeployment::new(selected, Duration::from_secs(2)).unwrap();
        (temp, store, adapter)
    }

    #[test]
    fn zero_exit_only_accepts_request_and_timeout_keeps_unknown() {
        for frontend in [Frontend::Squirrel, Frontend::Weasel] {
            let (_temp, _store, mut adapter) = fixture(frontend);
            let target = adapter.installation.target.clone();
            for (response, expected) in [
                (ProcessOutcome::Accepted, RequestOutcome::Accepted),
                (ProcessOutcome::Failed, RequestOutcome::Failed),
                (
                    ProcessOutcome::PermissionDenied,
                    RequestOutcome::PermissionDenied,
                ),
                (ProcessOutcome::CompileFailed, RequestOutcome::CompileFailed),
                (ProcessOutcome::TimedOut, RequestOutcome::TimedOut),
            ] {
                let mut runner = FakeRunner { response, calls: 0 };
                let result = adapter.request_with(&target, &mut runner);
                assert_eq!(adapter.last_outcome(), Some(expected));
                assert_eq!(runner.calls, 1);
                assert!(match expected {
                    RequestOutcome::Accepted => matches!(result, DeploymentResult::Accepted),
                    RequestOutcome::Failed
                    | RequestOutcome::PermissionDenied
                    | RequestOutcome::CompileFailed => matches!(result, DeploymentResult::Failed),
                    _ => matches!(result, DeploymentResult::Unknown),
                });
            }
        }
    }

    #[test]
    fn logs_and_launcher_errors_keep_distinct_outcomes() {
        use std::io::Write;

        let mut log = tempfile::tempfile().unwrap();
        assert_eq!(
            completed_process(true, Some(&mut log)),
            ProcessOutcome::Accepted
        );
        log.write_all(
            b"E1228 10:00:01.000000 4321 config_data.cc:42] Error parsing YAML: invalid value\n",
        )
        .unwrap();
        assert_eq!(
            completed_process(true, Some(&mut log)),
            ProcessOutcome::CompileFailed
        );
        assert_eq!(
            completed_process(false, Some(&mut log)),
            ProcessOutcome::Failed
        );
        assert_eq!(completed_process(true, None), ProcessOutcome::Accepted);
        assert_eq!(
            spawn_failure(Frontend::Weasel, &io::Error::from_raw_os_error(740)),
            ProcessOutcome::PermissionDenied
        );
        assert_eq!(
            spawn_failure(
                Frontend::Weasel,
                &io::Error::from(io::ErrorKind::PermissionDenied)
            ),
            ProcessOutcome::PermissionDenied
        );
        assert_eq!(
            spawn_failure(Frontend::Weasel, &io::Error::from(io::ErrorKind::NotFound)),
            ProcessOutcome::Failed
        );
    }

    #[test]
    fn another_instance_or_removed_tool_never_runs() {
        let (_temp, store, mut adapter) = fixture(Frontend::Squirrel);
        let another =
            ConfigTarget::new(&store, Frontend::Squirrel, "synthetic", "other-instance").unwrap();
        let mut runner = FakeRunner {
            response: ProcessOutcome::Accepted,
            calls: 0,
        };
        assert!(matches!(
            adapter.request_with(&another, &mut runner),
            DeploymentResult::Failed
        ));
        assert_eq!(runner.calls, 0);
        fs::remove_file(&adapter.installation.executable).unwrap();
        let target = adapter.installation.target.clone();
        assert!(matches!(
            adapter.request_with(&target, &mut runner),
            DeploymentResult::Unknown
        ));
        assert_eq!(runner.calls, 0);
    }

    #[test]
    fn registration_scope_and_manual_routes_are_explicit() {
        let (_temp, _store, adapter) = fixture(Frontend::Weasel);
        let selected = &adapter.installation;
        assert!(
            SelectedInstallation::new(
                selected.target.clone(),
                &selected.registration,
                selected.registration.join("other.exe")
            )
            .is_err()
        );
        assert_eq!(route(Frontend::IBus), DeploymentRoute::ManualMenu);
        assert_eq!(
            route(Frontend::Fcitx5),
            DeploymentRoute::VerifiedSessionRequired
        );
        assert!(guidance(Frontend::Fcitx5).contains("sv"));
    }
}
