//! 用明确提供的可信配置源在独立进程内试编译。

use std::{
    collections::BTreeMap,
    fmt, fs, io,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineIdentity {
    /// 调用方核实的实际引擎版本，缺少可靠证据时不允许匹配目标。
    pub version: String,
    pub modules: Vec<String>,
}

#[derive(Debug)]
pub enum EngineError {
    InvalidInput,
    UnsafeSource,
    IncompatibleEngine,
    Timeout,
    CompileFailed,
    MissingOutput,
    Io(io::Error),
}
impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidInput => "试编译输入无效",
            Self::UnsafeSource => "配置包含不受支持的外部路径或执行能力",
            Self::IncompatibleEngine => "试编译引擎与要求的版本或模块不兼容",
            Self::Timeout => "试编译超时",
            Self::CompileFailed => "引擎未能完成试编译",
            Self::MissingOutput => "引擎没有生成预期配置",
            Self::Io(_) => "试编译文件或进程操作失败",
        })
    }
}
impl std::error::Error for EngineError {}
impl From<io::Error> for EngineError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug)]
pub struct CompiledPreview {
    pub identity: EngineIdentity,
    /// 保留实际编译输入，可用于与待应用计划逐字节核对。
    pub sources: BTreeMap<String, String>,
    pub schema_id: String,
    pub compiled_yaml: String,
}

pub struct EngineCompiler {
    executable: PathBuf,
    identity: EngineIdentity,
    timeout: Duration,
}

impl EngineCompiler {
    pub fn new(
        executable: PathBuf,
        identity: EngineIdentity,
        timeout: Duration,
    ) -> Result<Self, EngineError> {
        if !executable.is_absolute()
            || !executable.is_file()
            || identity.version.trim().is_empty()
            || timeout.is_zero()
        {
            return Err(EngineError::InvalidInput);
        }
        Ok(Self {
            executable,
            identity,
            timeout,
        })
    }

    /// sources 必须由调用方明确认领为可信配置，不能直接传入外部下载内容。
    /// 此处隔离文件和进程生命周期，无法提供操作系统脚本沙箱。
    pub fn compile(
        &self,
        sources: &BTreeMap<String, String>,
        schema_id: &str,
        required: &EngineIdentity,
    ) -> Result<CompiledPreview, EngineError> {
        self.compile_with_assets(sources, &BTreeMap::new(), schema_id, required)
    }

    /// 只将试编译需要的纯文本资源放进工作副本，脚本和模型不在此接口中执行。
    pub fn compile_with_assets(
        &self,
        sources: &BTreeMap<String, String>,
        assets: &BTreeMap<String, Vec<u8>>,
        schema_id: &str,
        required: &EngineIdentity,
    ) -> Result<CompiledPreview, EngineError> {
        self.compile_checked(sources, assets, schema_id, required, None)
    }

    /// 即使当前方案还未挂载词典，也让引擎真正构建对应词表。
    pub(crate) fn validate_dictionary(
        &self,
        sources: &BTreeMap<String, String>,
        assets: &BTreeMap<String, Vec<u8>>,
        dictionary: &str,
        required: &EngineIdentity,
    ) -> Result<(), EngineError> {
        const PROBE: &str = "rime_gui_dictionary_probe";
        let path = format!("{PROBE}.schema.yaml");
        if dictionary.is_empty()
            || dictionary.contains("..")
            || !dictionary
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
            || !sources.contains_key(&format!("{dictionary}.dict.yaml"))
            || sources.contains_key(&path)
        {
            return Err(EngineError::UnsafeSource);
        }
        let mut probe = sources.clone();
        probe.insert(path, format!(
            "schema:\n  schema_id: {PROBE}\n  name: Dictionary Probe\n  version: '1'\nengine:\n  translators:\n    - table_translator\ntranslator:\n  dictionary: '{dictionary}'\n  enable_user_dict: false\n"
        ));
        self.compile_checked(
            &probe,
            assets,
            PROBE,
            required,
            Some(&format!("{dictionary}.table.bin")),
        )?;
        Ok(())
    }

    fn compile_checked(
        &self,
        sources: &BTreeMap<String, String>,
        assets: &BTreeMap<String, Vec<u8>>,
        schema_id: &str,
        required: &EngineIdentity,
        artifact: Option<&str>,
    ) -> Result<CompiledPreview, EngineError> {
        if &self.identity != required || required.version == "unknown" {
            return Err(EngineError::IncompatibleEngine);
        }
        validate_sources(sources, schema_id)?;
        if assets.iter().any(|(name, bytes)| {
            !matches!(name.as_str(), "essay.txt" | "custom_phrase.txt")
                || bytes.len() > 8 * 1024 * 1024
                || std::str::from_utf8(bytes).is_err()
        }) {
            return Err(EngineError::UnsafeSource);
        }
        let workspace = tempfile::tempdir()?;
        let user = workspace.path().join("user");
        let shared = workspace.path().join("shared");
        let staging = workspace.path().join("build");
        for dir in [&user, &shared, &staging] {
            fs::create_dir(dir)?;
        }
        for (name, content) in sources {
            fs::write(user.join(name), content)?;
        }
        for (name, bytes) in assets {
            fs::write(user.join(name), bytes)?;
        }
        let mut child = Command::new(&self.executable)
            .arg("--compile")
            .arg(user.join(format!("{schema_id}.schema.yaml")))
            .arg(&user)
            .arg(&shared)
            .arg(&staging)
            .current_dir(workspace.path())
            .env_clear()
            .env("TMPDIR", workspace.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        return Err(EngineError::CompileFailed);
                    }
                    break;
                }
                Ok(None) if started.elapsed() < self.timeout => {
                    thread::sleep(Duration::from_millis(10))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(EngineError::Timeout);
                }
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error.into());
                }
            }
        }
        let output = staging.join(format!("{schema_id}.schema.yaml"));
        if !output.is_file() || fs::symlink_metadata(&output)?.file_type().is_symlink() {
            return Err(EngineError::MissingOutput);
        }
        if let Some(artifact) = artifact
            && !fs::symlink_metadata(staging.join(artifact))
                .is_ok_and(|file| file.is_file() && file.len() > 0)
        {
            return Err(EngineError::MissingOutput);
        }
        let compiled_yaml = fs::read_to_string(output)?;
        Ok(CompiledPreview {
            identity: self.identity.clone(),
            sources: sources.clone(),
            schema_id: schema_id.to_owned(),
            compiled_yaml,
        })
    }
}

fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn validate_sources(
    sources: &BTreeMap<String, String>,
    schema_id: &str,
) -> Result<(), EngineError> {
    if !safe_id(schema_id)
        || !sources.contains_key(&format!("{schema_id}.schema.yaml"))
        || sources.len() > 256
    {
        return Err(EngineError::InvalidInput);
    }
    for (name, content) in sources {
        if !name.ends_with(".yaml")
            || !name
                .trim_end_matches(".yaml")
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
            || name.contains("..")
            || content.len() > 8 * 1024 * 1024
        {
            return Err(EngineError::UnsafeSource);
        }
        // 固定配方的已审阅原文可以包含标点映射、声明式拼写规则和内置组件名。
        if crate::recipe_catalog::reviewed_source(name, content.as_bytes()) {
            continue;
        }
        let content = if name.ends_with(".dict.yaml") {
            crate::static_dictionary::header_text(content).unwrap_or(content)
        } else {
            content
        };
        if content.len() > 1024 * 1024 {
            return Err(EngineError::UnsafeSource);
        }
        // 拒绝执行模块和所有可配置外部路径；引用仅允许工作副本中的配置 ID。
        if [
            "lua",
            "script",
            "sync_dir",
            "user_data_dir",
            "shared_data_dir",
            "staging_dir",
            "log_dir",
            "userdb",
            "!!",
            "!<",
            "file:",
            "../",
            "..\\",
            "/Users/",
            "/home/",
        ]
        .iter()
        .any(|token| content.contains(token))
        {
            return Err(EngineError::UnsafeSource);
        }
        for token in content.split_whitespace() {
            let token = token.trim_start_matches(['\'', '"', '[', '{']);
            if token.starts_with('/')
                // 独立的 ~ 是 YAML 空值；~/ 与 ~user 仍按外部路径拒绝。
                || (token.starts_with('~') && token != "~")
                || token.starts_with('\\')
                || (token.len() > 2
                    && token.as_bytes()[1] == b':'
                    && token.as_bytes()[0].is_ascii_alphabetic())
            {
                return Err(EngineError::UnsafeSource);
            }
        }
        for line in content.lines() {
            if let Some((_, reference)) = line.split_once("__include:") {
                let reference = reference.trim().trim_matches(['\'', '"']);
                let (file, _) = reference.split_once(':').ok_or(EngineError::UnsafeSource)?;
                if !safe_id(file) || !sources.contains_key(&format!("{file}.yaml")) {
                    return Err(EngineError::UnsafeSource);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sources() -> BTreeMap<String, String> {
        BTreeMap::from([(
            "synthetic.schema.yaml".into(),
            "schema:\n  schema_id: synthetic\nmenu:\n  page_size: 5\n".into(),
        )])
    }
    #[test]
    fn rejects_unsafe_inputs() {
        for unsafe_text in [
            "__include: /tmp/escape:foo",
            "sync_dir: /tmp/sync",
            "lua_translator",
            "__include: missing:foo",
            "__include: ../escape:foo",
        ] {
            let mut input = sources();
            input.insert("synthetic.custom.yaml".into(), unsafe_text.into());
            assert!(matches!(
                validate_sources(&input, "synthetic"),
                Err(EngineError::UnsafeSource)
            ));
        }
    }
    #[test]
    fn rejects_escaping_names() {
        let mut input = sources();
        input.insert("../escape.yaml".into(), "x: 1".into());
        assert!(validate_sources(&input, "synthetic").is_err());
    }
    #[test]
    fn yaml_null_is_not_a_home_directory_reference() {
        let mut input = sources();
        input.insert(
            "ibus_rime.yaml".into(),
            "style:\n  inline_preedit: true\n  color_scheme: ~\n".into(),
        );
        assert!(validate_sources(&input, "synthetic").is_ok());
        for value in ["~/outside", "~another-user/outside"] {
            input.insert("ibus_rime.yaml".into(), format!("color_scheme: {value}\n"));
            assert!(matches!(
                validate_sources(&input, "synthetic"),
                Err(EngineError::UnsafeSource)
            ));
        }
    }
    #[test]
    fn real_compiler_if_explicitly_provided() {
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let version = std::env::var("RIME_GUI_TEST_ENGINE_VERSION").expect("提供实际引擎版本");
        let identity = EngineIdentity {
            version,
            modules: vec![],
        };
        let compiler =
            EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(5)).unwrap();
        let mut input = sources();
        input.insert(
            "synthetic.custom.yaml".into(),
            "patch:\n  menu/page_size: 7\n".into(),
        );
        let result = compiler.compile(&input, "synthetic", &identity).unwrap();
        assert!(
            result.compiled_yaml.contains("page_size: 7"),
            "{}",
            result.compiled_yaml
        );
        assert_eq!(result.sources, input);
    }
    #[test]
    fn real_include_and_list_patch_if_explicitly_provided() {
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let identity = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").expect("提供实际版本"),
            modules: vec![],
        };
        let compiler =
            EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(5)).unwrap();
        let input = BTreeMap::from([
            (
                "shared.yaml".into(),
                "base:\n  menu:\n    page_size: 5\n  items: [alpha, beta]\n".into(),
            ),
            (
                "synthetic.schema.yaml".into(),
                "__include: shared:base\nschema:\n  schema_id: synthetic\n".into(),
            ),
            (
                "synthetic.custom.yaml".into(),
                "patch:\n  menu/page_size: 7\n  items/@next: gamma\n  items/@0: first\n".into(),
            ),
        ]);
        let result = compiler.compile(&input, "synthetic", &identity).unwrap();
        assert!(result.compiled_yaml.contains("page_size: 7"));
        assert!(result.compiled_yaml.contains("first"));
        assert!(result.compiled_yaml.contains("beta"));
        assert!(result.compiled_yaml.contains("gamma"));
        let standalone = tempfile::tempdir().unwrap();
        let user = standalone.path().join("user");
        let shared = standalone.path().join("shared");
        let build = standalone.path().join("build");
        for dir in [&user, &shared, &build] {
            fs::create_dir(dir).unwrap();
        }
        for (name, text) in &input {
            fs::write(user.join(name), text).unwrap();
        }
        let status = Command::new(&compiler.executable)
            .arg("--compile")
            .arg(user.join("synthetic.schema.yaml"))
            .args([&user, &shared, &build])
            .current_dir(standalone.path())
            .env_clear()
            .env("TMPDIR", standalone.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let comparison = fs::read_to_string(build.join("synthetic.schema.yaml")).unwrap();
        // 编译器时间标记可能不同，比较关心的节点而非时间戳。
        let lines = |s: &str| {
            s.lines()
                .filter(|l| {
                    ["page_size", "first", "beta", "gamma"]
                        .iter()
                        .any(|v| l.contains(v))
                })
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&result.compiled_yaml), lines(&comparison));
    }

    #[test]
    fn real_cycle_and_missing_reference_if_explicitly_provided() {
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let identity = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").expect("提供实际版本"),
            modules: vec![],
        };
        let compiler =
            EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(2)).unwrap();
        let input = BTreeMap::from([
            (
                "cycle.yaml".into(),
                "base:\n  __include: cycle:base\n".into(),
            ),
            (
                "synthetic.schema.yaml".into(),
                "__include: cycle:base\nschema:\n  schema_id: synthetic\n".into(),
            ),
        ]);
        assert!(compiler.compile(&input, "synthetic", &identity).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_and_reaps_worker() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("worker");
        fs::write(&helper, "#!/bin/sh\nwhile :; do :; done\n").unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let identity = EngineIdentity {
            version: "test".into(),
            modules: vec![],
        };
        let compiler =
            EngineCompiler::new(helper, identity.clone(), Duration::from_millis(30)).unwrap();
        let start = Instant::now();
        assert!(matches!(
            compiler.compile(&sources(), "synthetic", &identity),
            Err(EngineError::Timeout)
        ));
        assert!(start.elapsed() < Duration::from_secs(2));
        let wrong = EngineIdentity {
            version: "wrong".into(),
            modules: vec![],
        };
        assert!(matches!(
            compiler.compile(&sources(), "synthetic", &wrong),
            Err(EngineError::IncompatibleEngine)
        ));
    }
}
