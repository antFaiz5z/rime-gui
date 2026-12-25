//! Fcitx5 会话专用部署。调用者须先核实会话所有者对应所选实例与目录。

use std::{
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    config::{ConfigTarget, Frontend},
    deployment::{DeploymentAdapter, DeploymentResult, DeploymentTicket},
};

pub const INTERFACE: &str = "org.fcitx.Fcitx.Controller1";
pub const DEPLOY_URI: &str = "fcitx://config/addon/rime/deploy";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionEvidence {
    pub unique_owner: String,
    pub instance: String,
    pub directory: PathBuf,
    pub input_signature: String,
    pub output_signature: String,
}

fn unique_owner(value: &str) -> bool {
    value
        .strip_prefix(':')
        .and_then(|value| value.split_once('.'))
        .is_some_and(|(a, b)| {
            !a.is_empty()
                && !b.is_empty()
                && a.bytes().chain(b.bytes()).all(|byte| byte.is_ascii_digit())
        })
}

impl SessionEvidence {
    fn validate(&self, target: &ConfigTarget) -> Result<(), String> {
        if target.frontend != Frontend::Fcitx5
            || !unique_owner(&self.unique_owner)
            || self.instance != target.instance
            || self.directory != target.directory()
            || self.input_signature != "sv"
            || !self.output_signature.is_empty()
        {
            return Err("会话、目录或 SetConfig 签名与所选目标不符".into());
        }
        Ok(())
    }
}

/// inspect 须从当前会话重新取得证据。set_config_empty 发送一个空字符串 variant。
/// 具体 transport 持有会话连接，不能把发现层的默认目录当作运行进程证据。
pub trait SessionTransport {
    fn inspect(&mut self) -> Result<SessionEvidence, String>;
    fn set_config_empty(&mut self, unique_owner: &str, uri: &str) -> Result<(), String>;
}

pub struct FcitxDeployment<T> {
    target: ConfigTarget,
    evidence: SessionEvidence,
    transport: T,
    pub diagnostic: String,
}

impl<T: SessionTransport> FcitxDeployment<T> {
    pub fn new(target: ConfigTarget, mut transport: T) -> Result<Self, String> {
        let evidence = transport.inspect()?;
        evidence.validate(&target)?;
        Ok(Self {
            target,
            evidence,
            transport,
            diagnostic: String::new(),
        })
    }

    fn request_target(&mut self, target: &ConfigTarget) -> DeploymentResult {
        if target != &self.target {
            self.diagnostic = "任务属于其他配置目标".into();
            return DeploymentResult::Failed;
        }
        let result = (|| {
            let current = self.transport.inspect()?;
            current.validate(&self.target)?;
            if current != self.evidence {
                return Err("会话已更换，请重新核实运行实例".into());
            }
            self.transport
                .set_config_empty(&current.unique_owner, DEPLOY_URI)
        })();
        match result {
            Ok(()) => {
                self.diagnostic = "Rime 专用部署动作已受理，完成与生效待核对".into();
                DeploymentResult::Accepted
            }
            Err(error) => {
                self.diagnostic = error;
                DeploymentResult::Unknown
            }
        }
    }
}

impl<T: SessionTransport> DeploymentAdapter for FcitxDeployment<T> {
    fn request(&mut self, ticket: &DeploymentTicket) -> DeploymentResult {
        self.request_target(&ticket.target)
    }
}

/// binding 来自已核实的运行进程及其会话连接。此类型不负责猜测会话所有者。
/// gdbus 使用唯一连接名作为目标，前端重启后旧连接失效，避免调用另一个实例。
pub struct GdbusTransport {
    binding: SessionEvidence,
    executable: PathBuf,
    timeout: Duration,
}

impl GdbusTransport {
    pub fn new(
        binding: SessionEvidence,
        executable: PathBuf,
        timeout: Duration,
    ) -> Result<Self, String> {
        if !cfg!(target_os = "linux")
            || !unique_owner(&binding.unique_owner)
            || !binding.directory.is_absolute()
            || binding.instance.is_empty()
            || !matches!(executable.to_str(), Some("/usr/bin/gdbus" | "/bin/gdbus"))
            || !executable.is_file()
            || timeout.is_zero()
            || timeout > Duration::from_secs(10)
        {
            return Err("缺少已核实的 Linux 会话或 D-Bus 工具".into());
        }
        Ok(Self {
            binding,
            executable,
            timeout,
        })
    }

    fn run(&self, arguments: &[&str]) -> Result<String, String> {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return Err("当前会话总线不可用".into());
        }
        let mut output = tempfile::tempfile().map_err(|_| "无法创建会话操作记录")?;
        let stdout = output.try_clone().map_err(|_| "无法读取会话操作记录")?;
        let mut child = Command::new(&self.executable)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "无法启动会话操作")?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err("会话动作未受理，目标运行状态待核对".into()),
                Ok(None) if started.elapsed() < self.timeout => {
                    thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("会话操作超时或中断，结果待确认".into());
                }
            }
        }
        output
            .seek(SeekFrom::Start(0))
            .map_err(|_| "无法读取会话结果")?;
        let mut bytes = Vec::new();
        output
            .take(256 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "无法读取会话结果")?;
        if bytes.len() > 256 * 1024 {
            return Err("会话返回数据超过限制".into());
        }
        String::from_utf8(bytes).map_err(|_| "会话数据格式不支持".into())
    }
}

fn method_signature(xml: &str) -> Result<(), String> {
    // gdbus --xml 输出固定的双引号 XML。其他表述留待专用解析器确认。
    let interface_start = format!("<interface name=\"{INTERFACE}\">");
    if xml.matches(&interface_start).count() != 1 {
        return Err("缺少唯一 Controller1 接口".into());
    }
    let interface = xml
        .split_once(&interface_start)
        .and_then(|(_, rest)| rest.split_once("</interface>"))
        .map(|(part, _)| part)
        .ok_or("接口数据不完整")?;
    let start = "<method name=\"SetConfig\">";
    if interface.matches(start).count() != 1 {
        return Err("缺少唯一 SetConfig 方法".into());
    }
    let method = interface
        .split_once(start)
        .and_then(|(_, rest)| rest.split_once("</method>"))
        .map(|(part, _)| part)
        .ok_or("方法数据不完整")?;
    let mut input = String::new();
    for argument in method.split("<arg").skip(1) {
        let tag = argument.split_once("/>").ok_or("参数声明不完整")?.0;
        let attr = |name: &str| {
            tag.split_once(&format!("{name}=\""))
                .and_then(|(_, rest)| rest.split_once('"'))
                .map(|(value, _)| value)
        };
        if attr("direction") == Some("out") {
            return Err("SetConfig 返回类型不符合已验证契约".into());
        }
        if !matches!(attr("direction"), None | Some("in")) {
            return Err("SetConfig 参数方向未知".into());
        }
        input.push_str(attr("type").ok_or("SetConfig 缺少参数类型")?);
    }
    if input != "sv" {
        return Err("SetConfig 输入类型必须为 sv".into());
    }
    Ok(())
}

impl SessionTransport for GdbusTransport {
    fn inspect(&mut self) -> Result<SessionEvidence, String> {
        let xml = self.run(&[
            "introspect",
            "--session",
            "--dest",
            &self.binding.unique_owner,
            "--object-path",
            "/controller",
            "--xml",
        ])?;
        method_signature(&xml)?;
        let mut evidence = self.binding.clone();
        evidence.input_signature = "sv".into();
        evidence.output_signature.clear();
        Ok(evidence)
    }

    fn set_config_empty(&mut self, owner: &str, uri: &str) -> Result<(), String> {
        if owner != self.binding.unique_owner || uri != DEPLOY_URI {
            return Err("会话或部署目标已变化".into());
        }
        let reply = self.run(&[
            "call",
            "--session",
            "--dest",
            owner,
            "--object-path",
            "/controller",
            "--method",
            "org.fcitx.Fcitx.Controller1.SetConfig",
            DEPLOY_URI,
            "<''>",
        ])?;
        if reply.trim() != "()" {
            return Err("部署受理结果格式待核对".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_store::Store;
    use std::fs;

    fn xml(args: &str) -> String {
        format!(
            "<node><interface name=\"{INTERFACE}\"><method name=\"SetConfig\">{args}</method></interface></node>"
        )
    }

    #[test]
    fn introspection_requires_exact_variant_contract() {
        assert!(
            method_signature(&xml(
                "<arg type=\"s\" direction=\"in\"/><arg type=\"v\" direction=\"in\"/>"
            ))
            .is_ok()
        );
        for args in [
            "",
            "<arg type=\"s\"/><arg type=\"s\"/>",
            "<arg type=\"s\"/><arg type=\"v\"/><arg type=\"s\" direction=\"out\"/>",
        ] {
            assert!(method_signature(&xml(args)).is_err());
        }
        assert!(method_signature("<node/>").is_err());
    }

    struct Fake {
        evidence: SessionEvidence,
        called: bool,
        fail: bool,
    }
    impl SessionTransport for Fake {
        fn inspect(&mut self) -> Result<SessionEvidence, String> {
            Ok(self.evidence.clone())
        }
        fn set_config_empty(&mut self, owner: &str, uri: &str) -> Result<(), String> {
            assert_eq!(owner, ":1.42");
            assert_eq!(uri, DEPLOY_URI);
            self.called = true;
            if self.fail {
                Err("总线断开".into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn accepted_action_never_confirms_deployment_and_owner_change_blocks_call() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        fs::create_dir(&user).unwrap();
        let store = Store::open(&user, root.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Fcitx5, "sample", "installation").unwrap();
        let evidence = SessionEvidence {
            unique_owner: ":1.42".into(),
            instance: target.instance.clone(),
            directory: target.directory().into(),
            input_signature: "sv".into(),
            output_signature: String::new(),
        };
        let fake = Fake {
            evidence,
            called: false,
            fail: false,
        };
        let mut adapter = FcitxDeployment::new(target.clone(), fake).unwrap();
        assert!(matches!(
            adapter.request_target(&target),
            DeploymentResult::Accepted
        ));
        assert!(adapter.transport.called);
        adapter.transport.called = false;
        adapter.transport.evidence.unique_owner = ":1.43".into();
        assert!(matches!(
            adapter.request_target(&target),
            DeploymentResult::Unknown
        ));
        assert!(!adapter.transport.called);
        adapter.transport.evidence.unique_owner = ":1.42".into();
        adapter.transport.fail = true;
        assert!(matches!(
            adapter.request_target(&target),
            DeploymentResult::Unknown
        ));
    }
}
