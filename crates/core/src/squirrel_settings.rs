//! 鼠须管前端叶设置。编译发生在独立目录，保存使用配置事务并复核来源。

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    config::Frontend,
    config_engine::{EngineCompiler, EngineIdentity},
    config_store::{Change, Snapshot, Store},
    config_yaml::{ConfigValue, PatchEdit, compiled_value, edit_patch, patch_value},
    frontend_discovery::Target,
    resource_plan::digest,
};

const FILE: &str = "squirrel.custom.yaml";
const PATH: &str = "style/candidate_list_layout";
const PROBE: &str = "rime_gui_squirrel_settings";
const LIMIT: u64 = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct LayoutState {
    pub theme_overrides: bool,
    pub effective: String,
    pub explicit: Option<String>,
    pub engine_version: String,
}

#[derive(Clone)]
pub struct LayoutPreview {
    target_root: PathBuf,
    change: Change,
    helper_digest: String,
    source_digest: String,
    pub effective: String,
    pub engine_version: String,
}

impl LayoutPreview {
    pub fn change(&self) -> &Change {
        &self.change
    }
}

pub struct SquirrelSettings {
    store: Store,
    helper: PathBuf,
    helper_digest: String,
    source: PathBuf,
    source_digest: String,
    source_text: String,
    identity: EngineIdentity,
    compiler: EngineCompiler,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "无法读取前端配置来源")?;
    if !metadata.is_file() || metadata.is_symlink() || metadata.len() > LIMIT {
        return Err("前端配置来源必须是 1 MiB 以内的普通文件".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|_| "无法读取前端配置来源")?;
    if bytes.len() as u64 > LIMIT {
        return Err("前端配置来源过大".into());
    }
    Ok(bytes)
}

fn binary_digest(path: &Path) -> Result<String, String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "鼠须管配套试编译工具不可访问")?;
    if !metadata.is_file() || metadata.is_symlink() || metadata.len() > 32 * 1024 * 1024 {
        return Err("鼠须管配套工具的位置或体积无效".into());
    }
    let bytes = fs::read(path).map_err(|_| "无法核对配套试编译工具")?;
    Ok(digest(&bytes))
}

fn version_probe(helper: &Path) -> Result<String, String> {
    let work = tempfile::tempdir().map_err(|_| "无法创建引擎探测目录")?;
    let user = work.path().join("user");
    let shared = work.path().join("shared");
    let build = work.path().join("build");
    for directory in [&user, &shared, &build] {
        fs::create_dir(directory).map_err(|_| "无法创建引擎探测目录")?;
    }
    let schema = user.join(format!("{PROBE}.schema.yaml"));
    fs::write(
        &schema,
        format!("schema:\n  schema_id: {PROBE}\n  name: Probe\n"),
    )
    .map_err(|_| "无法创建引擎探测输入")?;
    let mut process = Command::new(helper)
        .arg("--compile")
        .arg(&schema)
        .arg(&user)
        .arg(&shared)
        .arg(&build)
        .current_dir(work.path())
        .env_clear()
        .env("TMPDIR", work.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法执行所选鼠须管的配套工具")?;
    let started = Instant::now();
    loop {
        match process.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("鼠须管引擎探测失败".into()),
            Ok(None) if started.elapsed() < TIMEOUT => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = process.kill();
                let _ = process.wait();
                return Err("鼠须管引擎探测超时或中断".into());
            }
        }
    }
    let output = read(&build.join(format!("{PROBE}.schema.yaml")))?;
    let text = std::str::from_utf8(&output).map_err(|_| "引擎探测输出需要 UTF-8")?;
    match compiled_value(text, "__build_info/rime_version").map_err(|error| error.to_string())? {
        Some(ConfigValue::String(value))
            if value.len() <= 80
                && value
                    .bytes()
                    .next()
                    .is_some_and(|byte| byte.is_ascii_digit())
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte)) =>
        {
            Ok(value)
        }
        _ => Err("配套工具没有提供可核对的引擎版本".into()),
    }
}

/// 同一用户目录的不同安装实例共用状态和目录锁。
pub fn state_directory(target: &Target, base: &Path) -> Result<PathBuf, String> {
    let root = target
        .user_dir
        .canonicalize()
        .map_err(|_| "目标用户目录不可访问")?;
    let key = digest(root.as_os_str().as_encoded_bytes());
    Ok(base.join(&key[7..]))
}

impl SquirrelSettings {
    pub fn open(target: &Target, state_directory: &Path) -> Result<Self, String> {
        if !cfg!(target_os = "macos") || target.frontend != Frontend::Squirrel {
            return Err("当前前端不支持此鼠须管配置接口".into());
        }
        let installation = target
            .installation
            .canonicalize()
            .map_err(|_| "鼠须管安装实例不可访问")?;
        let helper = installation.join("Contents/MacOS/rime_deployer");
        if helper.canonicalize().as_ref().ok() != Some(&helper) {
            return Err("鼠须管配套工具包含未核对的链接".into());
        }
        if target.tool.as_ref() != Some(&helper)
            || target.shared_dir.as_ref() != Some(&installation.join("Contents/SharedSupport"))
        {
            return Err("配套工具与选中的安装实例不一致".into());
        }
        let helper_digest = binary_digest(&helper)?;
        let user_root = target
            .user_dir
            .canonicalize()
            .map_err(|_| "目标用户目录不可访问")?;
        let user_source = user_root.join("squirrel.yaml");
        let source = if fs::symlink_metadata(&user_source).is_ok() {
            user_source
        } else {
            installation.join("Contents/SharedSupport/squirrel.yaml")
        };
        let bytes = read(&source)?;
        let source_text =
            String::from_utf8(bytes.clone()).map_err(|_| "鼠须管配置来源需要 UTF-8")?;
        let identity = EngineIdentity {
            version: version_probe(&helper)?,
            modules: Vec::new(),
        };
        let compiler = EngineCompiler::new(helper.clone(), identity.clone(), TIMEOUT)
            .map_err(|error| error.to_string())?;
        let store = Store::open(user_root, state_directory).map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            helper,
            helper_digest,
            source,
            source_digest: digest(&bytes),
            source_text,
            identity,
            compiler,
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn engine_version(&self) -> &str {
        &self.identity.version
    }

    fn check_sources(&self) -> Result<(), String> {
        let local = self.store.root().join("squirrel.yaml");
        if self.source != local && fs::symlink_metadata(local).is_ok() {
            return Err("用户目录新增了前端配置来源，请重新读取后预览".into());
        }
        if binary_digest(&self.helper)? != self.helper_digest
            || digest(&read(&self.source)?) != self.source_digest
        {
            return Err("鼠须管工具或配置来源已变化，请重新读取后预览".into());
        }
        Ok(())
    }

    fn compile(&self, content: Option<&[u8]>) -> Result<(String, bool), String> {
        self.check_sources()?;
        let mut sources = BTreeMap::from([
            ("squirrel.yaml".into(), self.source_text.clone()),
            (
                format!("{PROBE}.schema.yaml"),
                format!(
                    "schema:\n  schema_id: {PROBE}\n  name: Settings Probe\nverified_style:\n  __include: squirrel:/style\nverified_colors:\n  __include: squirrel:/preset_color_schemes\n"
                ),
            ),
        ]);
        if let Some(bytes) = content {
            sources.insert(
                FILE.into(),
                std::str::from_utf8(bytes)
                    .map_err(|_| "鼠须管补丁需要 UTF-8")?
                    .into(),
            );
        }
        let output = self
            .compiler
            .compile(&sources, PROBE, &self.identity)
            .map_err(|error| error.to_string())?;
        let mut theme_overrides = false;
        for field in ["color_scheme", "color_scheme_dark"] {
            if let Some(ConfigValue::String(theme)) =
                compiled_value(&output.compiled_yaml, &format!("verified_style/{field}"))
                    .map_err(|error| error.to_string())?
                && !theme.contains('/')
                && compiled_value(
                    &output.compiled_yaml,
                    &format!("verified_colors/{theme}/candidate_list_layout"),
                )
                .map_err(|error| error.to_string())?
                .is_some()
            {
                theme_overrides = true;
            }
        }
        match compiled_value(
            &output.compiled_yaml,
            "verified_style/candidate_list_layout",
        )
        .map_err(|error| error.to_string())?
        {
            Some(ConfigValue::String(value)) if matches!(value.as_str(), "stacked" | "linear") => {
                Ok((value, theme_overrides))
            }
            _ => Err("目标候选布局无法安全映射，请保留原配置".into()),
        }
    }

    pub fn layout(&self) -> Result<LayoutState, String> {
        let snapshot = self
            .store
            .read(&[FILE.into()])
            .map_err(|error| error.to_string())?;
        let bytes = snapshot.files[FILE].as_deref();
        let explicit = bytes
            .map(|bytes| std::str::from_utf8(bytes).map_err(|_| "鼠须管补丁需要 UTF-8"))
            .transpose()?
            .map(|text| patch_value(text, PATH).map_err(|error| error.to_string()))
            .transpose()?
            .flatten();
        let explicit = match explicit {
            None => None,
            Some(ConfigValue::String(value)) if matches!(value.as_str(), "stacked" | "linear") => {
                Some(value)
            }
            _ => return Err("候选布局包含未知值，保留原值".into()),
        };
        let (effective, theme_overrides) = self.compile(bytes)?;
        Ok(LayoutState {
            effective,
            explicit,
            theme_overrides,
            engine_version: self.identity.version.clone(),
        })
    }

    pub fn preview_layout(&self, value: Option<&str>) -> Result<LayoutPreview, String> {
        let action = match value {
            Some(value @ ("stacked" | "linear")) => {
                PatchEdit::Set(ConfigValue::String(value.into()))
            }
            None => PatchEdit::Inherit,
            _ => return Err("候选布局应为 stacked 或 linear".into()),
        };
        let before = self
            .store
            .read(&[FILE.into()])
            .map_err(|error| error.to_string())?
            .files
            .remove(FILE)
            .flatten();
        let source = before
            .as_deref()
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| "鼠须管补丁需要 UTF-8")?;
        let after = edit_patch(source, PATH, &action)
            .map_err(|error| error.to_string())?
            .map(String::into_bytes);
        let (effective, _) = self.compile(after.as_deref())?;
        if let Some(expected) = value
            && effective != expected
        {
            return Err("试编译后的候选布局与修改预览不一致".into());
        }
        Ok(LayoutPreview {
            target_root: self.store.root().to_path_buf(),
            change: Change {
                file: FILE.into(),
                before,
                after,
            },
            helper_digest: self.helper_digest.clone(),
            source_digest: self.source_digest.clone(),
            effective,
            engine_version: self.identity.version.clone(),
        })
    }

    pub fn preview_restore(&self, version: &str) -> Result<LayoutPreview, String> {
        let saved = self
            .store
            .load_snapshot(version)
            .map_err(|error| error.to_string())?;
        let after = saved
            .files
            .get(FILE)
            .ok_or("所选备份未包含鼠须管前端配置")?
            .clone();
        let before = self
            .store
            .read(&[FILE.into()])
            .map_err(|error| error.to_string())?
            .files
            .remove(FILE)
            .flatten();
        let expected = self
            .store
            .last_expected()
            .map_err(|error| error.to_string())?;
        if expected.get(FILE) != Some(&before) {
            return Err("前端配置已在工具外修改，请先核对差异".into());
        }
        let (effective, _) = self.compile(after.as_deref())?;
        Ok(LayoutPreview {
            target_root: self.store.root().to_path_buf(),
            change: Change {
                file: FILE.into(),
                before,
                after,
            },
            helper_digest: self.helper_digest.clone(),
            source_digest: self.source_digest.clone(),
            effective,
            engine_version: self.identity.version.clone(),
        })
    }

    pub fn apply(&self, preview: LayoutPreview) -> Result<Snapshot, String> {
        self.check_sources()?;
        if preview.target_root != self.store.root()
            || preview.helper_digest != self.helper_digest
            || preview.source_digest != self.source_digest
            || preview.engine_version != self.identity.version
        {
            return Err("预览来自其他引擎或配置来源，请重新预览".into());
        }
        self.store
            .apply(&[preview.change])
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(workspace: &Path) -> Option<Target> {
        let tool = std::env::var_os("RIME_GUI_TEST_DEPLOYER")?;
        let mut target = crate::frontend_discovery::discover()
            .into_iter()
            .find(|target| {
                target.frontend == Frontend::Squirrel
                    && target.tool.as_deref() == Some(Path::new(&tool))
            })?;
        target.user_dir = workspace.join("user");
        fs::create_dir(&target.user_dir).unwrap();
        Some(target)
    }

    #[test]
    fn actual_squirrel_probe_edits_and_restores_an_independent_directory() {
        let workspace = tempfile::tempdir().unwrap();
        let Some(target) = target(workspace.path()) else {
            return;
        };
        let original = b"# personal settings\npatch:\n  style/candidate_list_layout: stacked\n  custom/unknown: keep\n";
        fs::write(target.user_dir.join(FILE), original).unwrap();
        let state_path = state_directory(&target, &workspace.path().join("state")).unwrap();
        let settings = SquirrelSettings::open(&target, &state_path).unwrap();
        assert!(!settings.engine_version().is_empty());
        assert_eq!(
            settings.layout().unwrap().explicit.as_deref(),
            Some("stacked")
        );
        assert!(settings.store().initial().unwrap().is_none());
        let preview = settings.preview_layout(Some("linear")).unwrap();
        assert_eq!(preview.effective, "linear");
        assert_eq!(fs::read(target.user_dir.join(FILE)).unwrap(), original);
        let after = std::str::from_utf8(preview.change().after.as_deref().unwrap()).unwrap();
        assert!(after.contains("# personal settings") && after.contains("custom/unknown: keep"));
        settings.apply(preview).unwrap();
        let initial = settings.store().initial().unwrap().unwrap();
        let restored = settings.preview_restore(&initial.id).unwrap();
        settings.apply(restored).unwrap();
        assert_eq!(fs::read(target.user_dir.join(FILE)).unwrap(), original);
        let pending = settings.preview_layout(Some("linear")).unwrap();
        fs::write(target.user_dir.join(FILE), b"# external\npatch: {}\n").unwrap();
        assert!(settings.apply(pending).is_err());
        assert!(settings.preview_restore(&initial.id).is_err());
        assert_eq!(
            fs::read(target.user_dir.join(FILE)).unwrap(),
            b"# external\npatch: {}\n"
        );
    }

    #[test]
    fn preview_inheritance_preserves_unknown_values_and_rejects_bad_layout() {
        let workspace = tempfile::tempdir().unwrap();
        let Some(target) = target(workspace.path()) else {
            return;
        };
        fs::write(
            target.user_dir.join(FILE),
            "patch:\n  style/candidate_list_layout: linear\n  custom/value: false\n",
        )
        .unwrap();
        let settings = SquirrelSettings::open(&target, &workspace.path().join("state")).unwrap();
        assert!(settings.preview_layout(Some("horizontal")).is_err());
        let preview = settings.preview_layout(None).unwrap();
        let text = std::str::from_utf8(preview.change().after.as_deref().unwrap()).unwrap();
        assert!(!text.contains("candidate_list_layout"));
        assert!(text.contains("custom/value: false"));
        assert!(settings.store().initial().unwrap().is_none());
        assert_eq!(settings.layout().unwrap().effective, "linear");
    }
}
