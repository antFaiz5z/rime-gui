//! Fcitx5 会话专用部署。调用者须先核实会话所有者对应所选实例与目录。

use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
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

    pub fn request_target(&mut self, target: &ConfigTarget) -> DeploymentResult {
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
    process: Option<ProcessBinding>,
    bus_address: String,
}

struct ProcessBinding {
    pid: u32,
    start: String,
    executable: PathBuf,
    plugin: PathBuf,
}

fn process_environment(bytes: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for entry in bytes
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        let text = std::str::from_utf8(entry).map_err(|_| "进程环境编码无法核对")?;
        let (key, value) = text.split_once('=').ok_or("进程环境格式无法核对")?;
        if values.insert(key.into(), value.into()).is_some() {
            return Err("进程环境包含重复字段".into());
        }
    }
    Ok(values)
}

fn process_directory(environment: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    if ["SKIP_FCITX_PATH", "SKIP_FCITX_USER_PATH"]
        .iter()
        .any(|key| environment.contains_key(*key))
    {
        return Err("运行进程采用自定义路径模式，需要单独验证".into());
    }
    let absolute = |key: &str| -> Result<Option<PathBuf>, String> {
        match environment.get(key).filter(|value| !value.is_empty()) {
            None => Ok(None),
            Some(value) if Path::new(value).is_absolute() => Ok(Some(PathBuf::from(value))),
            _ => Err("运行进程的数据路径不是绝对路径".into()),
        }
    };
    let base = if let Some(base) = absolute("FCITX_DATA_HOME")? {
        base
    } else {
        let data = match absolute("XDG_DATA_HOME")? {
            Some(data) => data,
            None => absolute("HOME")?
                .ok_or("无法核对运行进程的主目录")?
                .join(".local/share"),
        };
        data.join("fcitx5")
    };
    Ok(base.join("rime"))
}

fn bounded_proc(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|_| "无法读取运行进程证据")?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("运行进程证据超限".into());
    }
    Ok(bytes)
}

fn process_start(stat: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(stat).map_err(|_| "进程标识编码无效")?;
    text.rsplit_once(") ")
        .and_then(|(_, fields)| fields.split_whitespace().nth(19))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned)
        .ok_or_else(|| "进程启动标识不可用".into())
}

fn process_uid(status: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(status)
        .ok()
        .and_then(|text| text.lines().find_map(|line| line.strip_prefix("Uid:")))
        .map(str::trim)
        .filter(|line| {
            let ids = line.split_whitespace().collect::<Vec<_>>();
            ids.len() == 4
                && ids.iter().all(|id| {
                    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) && *id == ids[0]
                })
        })
        .ok_or_else(|| "无法核对进程用户".into())
}

fn tuple_value(reply: &str) -> Result<&str, String> {
    reply
        .trim()
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(",)"))
        .map(str::trim)
        .ok_or_else(|| "会话返回格式待核对".into())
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
            process: None,
            bus_address: std::env::var("DBUS_SESSION_BUS_ADDRESS")
                .map_err(|_| "当前会话总线不可用")?,
        })
    }

    /// 从会话所有者及其实际进程绑定所选插件。容器、隐藏 proc 或目录不符均保留不可用。
    pub fn connect(
        target: &ConfigTarget,
        discovered: &Target,
        timeout: Duration,
    ) -> Result<Self, String> {
        if target.frontend != Frontend::Fcitx5
            || discovered.frontend != Frontend::Fcitx5
            || target.instance != discovered.id
            || discovered.user_dir.canonicalize().as_deref().ok() != Some(target.directory())
        {
            return Err("会话目标与所选安装实例不一致".into());
        }
        let executable = ["/usr/bin/gdbus", "/bin/gdbus"]
            .into_iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
            .ok_or("未找到会话 D-Bus 工具")?;
        let mut transport = Self::new(
            SessionEvidence {
                unique_owner: ":0.0".into(),
                instance: target.instance.clone(),
                directory: target.directory().into(),
                input_signature: "sv".into(),
                output_signature: String::new(),
            },
            executable,
            timeout,
        )?;
        let reply = transport.bus_query("org.freedesktop.DBus.GetNameOwner", "org.fcitx.Fcitx5")?;
        let owner = tuple_value(&reply)?
            .strip_prefix('\'')
            .and_then(|value| value.strip_suffix('\''))
            .filter(|value| unique_owner(value))
            .ok_or("无法核对 Fcitx5 会话所有者")?;
        transport.binding.unique_owner = owner.into();
        let pid = transport.owner_pid()?;
        let root = PathBuf::from(format!("/proc/{pid}"));
        transport.process = Some(ProcessBinding {
            pid,
            start: process_start(&bounded_proc(&root.join("stat"))?)?,
            executable: fs::canonicalize(root.join("exe")).map_err(|_| "无法核对会话程序")?,
            plugin: discovered
                .installation
                .canonicalize()
                .map_err(|_| "所选插件不可访问")?,
        });
        transport.inspect()?;
        Ok(transport)
    }

    fn bus_query(&self, method: &str, argument: &str) -> Result<String, String> {
        self.run(&[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            method,
            argument,
        ])
    }

    fn owner_pid(&self) -> Result<u32, String> {
        let reply = self.bus_query(
            "org.freedesktop.DBus.GetConnectionUnixProcessID",
            &self.binding.unique_owner,
        )?;
        tuple_value(&reply)?
            .strip_prefix("uint32 ")
            .ok_or("会话进程类型待核对")?
            .parse::<u32>()
            .ok()
            .filter(|pid| *pid > 0)
            .ok_or_else(|| "会话进程 ID 无效".into())
    }

    fn check_process(&self) -> Result<(), String> {
        let Some(binding) = &self.process else {
            return Ok(());
        };
        self.check_owner()?;
        if self.owner_pid()? != binding.pid {
            return Err("会话进程已更换".into());
        }
        let root = PathBuf::from(format!("/proc/{}", binding.pid));
        if fs::read_link(root.join("ns/mnt")).ok() != fs::read_link("/proc/self/ns/mnt").ok()
            || fs::read_link(root.join("ns/mnt")).is_err()
        {
            return Err("会话位于其他文件系统命名空间".into());
        }
        let status = bounded_proc(&root.join("status"))?;
        let own_status = bounded_proc(Path::new("/proc/self/status"))?;
        if process_uid(&status)? != process_uid(&own_status)?
            || process_start(&bounded_proc(&root.join("stat"))?)? != binding.start
            || fs::canonicalize(root.join("exe")).as_ref().ok() != Some(&binding.executable)
            || binding
                .executable
                .file_name()
                .is_none_or(|name| name != "fcitx5")
        {
            return Err("会话用户或程序与绑定不符".into());
        }
        let environment = process_environment(&bounded_proc(&root.join("environ"))?)?;
        if process_directory(&environment)?
            .canonicalize()
            .as_ref()
            .ok()
            != Some(&self.binding.directory)
        {
            return Err("运行进程的 Rime 目录与所选目标不符".into());
        }
        let maps = bounded_proc(&root.join("maps"))?;
        let maps = std::str::from_utf8(&maps).map_err(|_| "插件映射编码无法核对")?;
        if maps
            .lines()
            .any(|line| line.contains("/fcitx5/librime.so") && line.ends_with(" (deleted)"))
        {
            return Err("运行插件已被替换，请重启前端后重新核对".into());
        }
        let plugins = maps
            .lines()
            .filter_map(|line| line.split_whitespace().nth(5))
            .filter(|path| {
                Path::new(path)
                    .file_name()
                    .is_some_and(|name| name == "librime.so")
                    && Path::new(path)
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|name| name == "fcitx5")
            })
            .collect::<std::collections::BTreeSet<_>>();
        if plugins.len() != 1
            || plugins
                .iter()
                .next()
                .and_then(|path| fs::canonicalize(path).ok())
                .as_ref()
                != Some(&binding.plugin)
        {
            return Err("运行进程未唯一加载所选 Fcitx5 Rime 插件".into());
        }
        // proc 的多个文件分别读取，末尾复核启动标识和总线归属，避免拼接进程更替前后的证据。
        if process_start(&bounded_proc(&root.join("stat"))?)? != binding.start
            || self.owner_pid()? != binding.pid
        {
            return Err("采集证据期间会话进程已更换".into());
        }
        self.check_owner()?;
        Ok(())
    }

    fn check_owner(&self) -> Result<(), String> {
        let reply = self.bus_query("org.freedesktop.DBus.GetNameOwner", "org.fcitx.Fcitx5")?;
        let owner = tuple_value(&reply)?
            .strip_prefix('\'')
            .and_then(|value| value.strip_suffix('\''))
            .ok_or("无法核对当前会话所有者")?;
        if owner != self.binding.unique_owner {
            return Err("Fcitx5 会话所有者已变化，请重新选择目标".into());
        }
        Ok(())
    }

    fn run(&self, arguments: &[&str]) -> Result<String, String> {
        if self.bus_address.is_empty() {
            return Err("当前会话总线不可用".into());
        }
        let mut output = tempfile::tempfile().map_err(|_| "无法创建会话操作记录")?;
        let stdout = output.try_clone().map_err(|_| "无法读取会话操作记录")?;
        let mut child = Command::new(&self.executable)
            .args(arguments)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus_address)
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
        self.check_process()?;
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
        self.check_process()?;
        let mut evidence = self.binding.clone();
        evidence.input_signature = "sv".into();
        evidence.output_signature.clear();
        Ok(evidence)
    }

    fn set_config_empty(&mut self, owner: &str, uri: &str) -> Result<(), String> {
        if owner != self.binding.unique_owner || uri != DEPLOY_URI {
            return Err("会话或部署目标已变化".into());
        }
        self.check_process()?;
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

    #[test]
    fn process_paths_follow_actual_environment_and_reject_ambiguous_modes() {
        let env = process_environment(b"HOME=/home/fixture\0XDG_DATA_HOME=/data/user\0").unwrap();
        assert_eq!(
            process_directory(&env).unwrap(),
            Path::new("/data/user/fcitx5/rime")
        );
        let env =
            process_environment(b"HOME=/home/fixture\0FCITX_DATA_HOME=/data/fcitx\0").unwrap();
        assert_eq!(
            process_directory(&env).unwrap(),
            Path::new("/data/fcitx/rime")
        );
        let env = process_environment(b"HOME=/home/fixture\0").unwrap();
        assert_eq!(
            process_directory(&env).unwrap(),
            Path::new("/home/fixture/.local/share/fcitx5/rime")
        );
        for bytes in [
            b"HOME=/one\0HOME=/two\0".as_slice(),
            b"HOME=relative\0",
            b"HOME=/home/fixture\0SKIP_FCITX_USER_PATH=1\0",
        ] {
            assert!(
                process_environment(bytes)
                    .and_then(|env| process_directory(&env))
                    .is_err()
            );
        }
        assert!(
            process_environment(b"HOME=/one\0XDG_DATA_HOME=relative\0")
                .and_then(|env| process_directory(&env))
                .is_err()
        );
    }

    #[test]
    fn process_identity_and_bus_tuples_require_complete_values() {
        assert_eq!(tuple_value("(uint32 42,)\n").unwrap(), "uint32 42");
        assert_eq!(tuple_value("(':1.42',)").unwrap(), "':1.42'");
        assert!(tuple_value("(uint32 42)").is_err());
        assert_eq!(
            process_uid(b"Name:\tfcitx5\nUid:\t1000\t1000\t1000\t1000\n").unwrap(),
            "1000\t1000\t1000\t1000"
        );
        assert!(process_uid(b"Name:\tfcitx5\n").is_err());
        assert!(process_uid(b"Uid:\t1000\t0\t0\t0\n").is_err());
        assert!(process_uid(b"Uid:\t1000\n").is_err());
        let fields = (0..20)
            .map(|index| index.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            process_start(format!("42 (fcitx5 worker) {fields}").as_bytes()).unwrap(),
            "19"
        );
        assert!(process_start(b"42 (fcitx5) incomplete").is_err());
    }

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
