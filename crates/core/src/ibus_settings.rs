//! IBus 前端叶设置。独立工具只报告试编译身份，不证明 IBus 运行时版本。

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
    migration::{export_overlays, frontend_overlay_value},
    resource_plan::digest,
};

const FILE: &str = "ibus_rime.custom.yaml";
const PATH: &str = "style/inline_preedit";
const PROBE: &str = "rime_gui_ibus_rime_settings";
const LIMIT: u64 = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct PreeditState {
    pub effective: bool,
    pub explicit: Option<bool>,
    pub engine_version: String,
}

#[derive(Clone)]
pub struct PreeditPreview {
    target_root: PathBuf,
    binding: String,
    change: Change,
    helper_digest: String,
    source_digest: String,
    pub effective: bool,
    pub engine_version: String,
}

impl PreeditPreview {
    pub fn change(&self) -> &Change {
        &self.change
    }
}

pub enum PreeditImport {
    Ready(PreeditPreview),
    KeepLocal { local: bool, incoming: bool },
    Unchanged,
}

pub struct IbusSettings {
    store: Store,
    installation: PathBuf,
    installation_digest: String,
    binding: String,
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
    let metadata = fs::symlink_metadata(path).map_err(|_| "IBus 配置试编译工具不可访问")?;
    if !metadata.is_file() || metadata.is_symlink() || metadata.len() > 32 * 1024 * 1024 {
        return Err("IBus 配置试编译工具的位置或体积无效".into());
    }
    let bytes = fs::read(path).map_err(|_| "无法核对独立试编译工具")?;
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
        .map_err(|_| "无法执行独立试编译工具")?;
    let started = Instant::now();
    loop {
        match process.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("试编译工具引擎探测失败".into()),
            Ok(None) if started.elapsed() < TIMEOUT => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = process.kill();
                let _ = process.wait();
                return Err("试编译工具引擎探测超时或中断".into());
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
        _ => Err("独立试编译工具没有提供可核对的引擎版本".into()),
    }
}

impl IbusSettings {
    pub fn open(target: &Target, state_directory: &Path, helper: &Path) -> Result<Self, String> {
        if target.frontend != Frontend::IBus || target.id.is_empty() {
            return Err("当前目标不是已识别的 IBus 实例".into());
        }
        let installation = target
            .installation
            .canonicalize()
            .map_err(|_| "IBus 安装实例不可访问")?;
        let installation_digest = binary_digest(&installation)?;
        let binding = format!(
            "{}|{}|{}",
            target.id,
            installation.display(),
            installation_digest
        );
        if helper.canonicalize().as_deref().ok() != Some(helper) {
            return Err("试编译工具包含未核对的链接".into());
        }
        let helper = helper.to_path_buf();
        let helper_digest = binary_digest(&helper)?;
        let user_root = target
            .user_dir
            .canonicalize()
            .map_err(|_| "目标用户目录不可访问")?;
        let local = user_root.join("ibus_rime.yaml");
        let source = if fs::symlink_metadata(&local).is_ok() {
            local
        } else {
            target
                .shared_dir
                .as_ref()
                .ok_or("缺少 IBus 共享配置来源")?
                .join("ibus_rime.yaml")
        };
        let bytes = read(&source)?;
        let source_text = String::from_utf8(bytes.clone()).map_err(|_| "IBus配置来源需要 UTF-8")?;
        let identity = EngineIdentity {
            version: version_probe(&helper)?,
            modules: Vec::new(),
        };
        let compiler = EngineCompiler::new(helper.clone(), identity.clone(), TIMEOUT)
            .map_err(|error| error.to_string())?;
        let store = Store::open(user_root, state_directory).map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            installation,
            installation_digest,
            binding,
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

    /// 独立试编译工具报告的引擎身份，不代表目标进程。
    pub fn engine_version(&self) -> &str {
        &self.identity.version
    }

    fn check_sources(&self) -> Result<(), String> {
        if binary_digest(&self.installation)? != self.installation_digest {
            return Err("IBus 安装实例已变化".into());
        }
        let local = self.store.root().join("ibus_rime.yaml");
        if self.source != local && fs::symlink_metadata(local).is_ok() {
            return Err("用户目录新增了前端配置来源，请重新读取后预览".into());
        }
        if binary_digest(&self.helper)? != self.helper_digest
            || digest(&read(&self.source)?) != self.source_digest
        {
            return Err("IBus工具或配置来源已变化，请重新读取后预览".into());
        }
        Ok(())
    }

    fn compile(&self, content: Option<&[u8]>) -> Result<bool, String> {
        self.check_sources()?;
        let mut sources = BTreeMap::from([
            ("ibus_rime.yaml".into(), self.source_text.clone()),
            (
                format!("{PROBE}.schema.yaml"),
                format!(
                    "schema:\n  schema_id: {PROBE}\n  name: Settings Probe\nverified_style:\n  __include: ibus_rime:/style\n"
                ),
            ),
        ]);
        if let Some(bytes) = content {
            sources.insert(
                FILE.into(),
                std::str::from_utf8(bytes)
                    .map_err(|_| "IBus 补丁需要 UTF-8")?
                    .into(),
            );
        }
        let output = self
            .compiler
            .compile(&sources, PROBE, &self.identity)
            .map_err(|e| e.to_string())?;
        match compiled_value(&output.compiled_yaml, "verified_style/inline_preedit")
            .map_err(|e| e.to_string())?
        {
            Some(ConfigValue::Bool(value)) => Ok(value),
            _ => Err("行内预编辑的有效值不是已确认的布尔值，请保留原配置".into()),
        }
    }

    pub fn preedit(&self) -> Result<PreeditState, String> {
        let snapshot = self
            .store
            .read(&[FILE.into()])
            .map_err(|error| error.to_string())?;
        let bytes = snapshot.files[FILE].as_deref();
        let explicit = checked_override(bytes)?;
        let effective = self.compile(bytes)?;
        Ok(PreeditState {
            effective,
            explicit,
            engine_version: self.identity.version.clone(),
        })
    }

    pub fn preview_preedit(&self, value: Option<bool>) -> Result<PreeditPreview, String> {
        let action = match value {
            Some(value) => PatchEdit::Set(ConfigValue::Bool(value)),
            None => PatchEdit::Inherit,
        };
        let before = self
            .store
            .read(&[FILE.into()])
            .map_err(|error| error.to_string())?
            .files
            .remove(FILE)
            .flatten();
        checked_override(before.as_deref())?;
        let source = before
            .as_deref()
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| "IBus补丁需要 UTF-8")?;
        let after = edit_patch(source, PATH, &action)
            .map_err(|error| error.to_string())?
            .map(String::into_bytes);
        checked_override(after.as_deref())?;
        let effective = self.compile(after.as_deref())?;
        if value.is_none() && effective != self.compile(None)? {
            return Err("继承结果与未覆盖的来源不一致".into());
        }
        if let Some(expected) = value
            && effective != expected
        {
            return Err("试编译后的行内预编辑与修改预览不一致".into());
        }
        Ok(PreeditPreview {
            target_root: self.store.root().to_path_buf(),
            binding: self.binding.clone(),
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

    /// 仅迁移当前适配器能试编译并校验的覆盖键。
    pub fn export_preedit(&self, revision: Option<&str>) -> Result<Vec<u8>, String> {
        let names = [FILE.into()];
        let snapshot = match revision {
            Some(id) => self.store.load_snapshot(id),
            None => self.store.read(&names),
        }
        .map_err(|error| error.to_string())?;
        let original = snapshot.files.get(FILE).and_then(Option::as_deref);
        let value = checked_override(original)?.ok_or("此版本没有显式设置行内预编辑")?;
        let portable = edit_patch(None, PATH, &PatchEdit::Set(ConfigValue::Bool(value)))
            .map_err(|error| error.to_string())?
            .map(String::into_bytes);
        if revision.is_none()
            && self
                .store
                .read(&names)
                .map_err(|error| error.to_string())?
                .files
                != snapshot.files
        {
            return Err("配置在导出期间已变化，请重新导出".into());
        }
        let projected = Snapshot {
            files: BTreeMap::from([(FILE.into(), portable)]),
            ..snapshot
        };
        let package =
            export_overlays(&projected, Frontend::IBus).map_err(|error| error.to_string())?;
        if !package.omitted.is_empty() {
            return Err("行内预编辑无法导出".into());
        }
        Ok(package.bytes)
    }

    pub fn preview_import(&self, payload: &[u8], replace: bool) -> Result<PreeditImport, String> {
        let incoming = match frontend_overlay_value(payload, Frontend::IBus, FILE, PATH)
            .map_err(|error| error.to_string())?
        {
            Some(ConfigValue::Bool(value)) => value,
            Some(_) => return Err("配置包中的行内预编辑无效".into()),
            None => return Err("配置包没有受支持的IBus行内预编辑".into()),
        };
        let preview = self.preview_preedit(Some(incoming))?;
        if let Some(local) = checked_override(preview.change.before.as_deref())? {
            if local == incoming {
                return Ok(PreeditImport::Unchanged);
            }
            if !replace {
                return Ok(PreeditImport::KeepLocal { local, incoming });
            }
        }
        Ok(PreeditImport::Ready(preview))
    }

    pub fn preview_restore(&self, version: &str) -> Result<PreeditPreview, String> {
        let saved = self
            .store
            .load_snapshot(version)
            .map_err(|error| error.to_string())?;
        let after = saved
            .files
            .get(FILE)
            .ok_or("所选备份未包含IBus前端配置")?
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
        checked_override(after.as_deref())?;
        let effective = self.compile(after.as_deref())?;
        Ok(PreeditPreview {
            target_root: self.store.root().to_path_buf(),
            binding: self.binding.clone(),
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

    pub fn apply(&self, preview: PreeditPreview) -> Result<Snapshot, String> {
        self.check_sources()?;
        if preview.binding != self.binding
            || preview.target_root != self.store.root()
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

fn checked_override(bytes: Option<&[u8]>) -> Result<Option<bool>, String> {
    let Some(bytes) = bytes else { return Ok(None) };
    let source = std::str::from_utf8(bytes).map_err(|_| "IBus补丁需要 UTF-8")?;
    match patch_value(source, PATH).map_err(|error| error.to_string())? {
        None => Ok(None),
        Some(ConfigValue::Bool(value)) => Ok(Some(value)),
        _ => Err("当前编辑器不能安全映射行内预编辑覆盖，保留原值".into()),
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub(super) fn fixture() -> (tempfile::TempDir, Target, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        let shared = dir.path().join("shared");
        fs::create_dir(&user).unwrap();
        fs::create_dir(&shared).unwrap();
        fs::write(
            shared.join("ibus_rime.yaml"),
            "style:\n  inline_preedit: true\n",
        )
        .unwrap();
        let helper = dir.path().join("deployer");
        fs::write(&helper, r#"#!/bin/sh
set -eu
value=true
if test -f "$3/ibus_rime.custom.yaml"; then
    if /usr/bin/grep -q 'inline_preedit.*: false' "$3/ibus_rime.custom.yaml"; then value=false; fi
fi
name=$(/usr/bin/basename "$2")
printf '__build_info:\n  rime_version: "1.16.0"\nverified_style:\n  inline_preedit: %s\n' "$value" > "$5/$name"
"#).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let installation = dir.path().join("ibus-engine-rime");
        fs::write(&installation, "fixture executable").unwrap();
        let target = Target {
            id: "ibus-fixture".into(),
            frontend: Frontend::IBus,
            installation,
            user_dir: user,
            shared_dir: Some(shared),
            tool: None,
            product_version: Some("1.5.0".into()),
            build_version: None,
            compiled_engine_version: None,
            module_files: vec![],
            evidence: "fixture".into(),
            runtime_confirmed: false,
        };
        let helper = helper.canonicalize().unwrap();
        (dir, target, helper)
    }

    #[test]
    fn bool_round_trip_preserves_unknown_and_inheritance() {
        let (dir, target, helper) = fixture();
        let before = "# preserved\npatch:\n  custom/key: opaque\n";
        fs::write(target.user_dir.join(FILE), before).unwrap();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        assert!(settings.preedit().unwrap().effective);
        assert_eq!(settings.preedit().unwrap().explicit, None);
        settings
            .apply(settings.preview_preedit(Some(false)).unwrap())
            .unwrap();
        assert!(!settings.preedit().unwrap().effective);
        let bytes = fs::read_to_string(target.user_dir.join(FILE)).unwrap();
        assert!(bytes.contains("# preserved") && bytes.contains("custom/key: opaque"));
        settings
            .apply(settings.preview_preedit(None).unwrap())
            .unwrap();
        assert_eq!(
            fs::read_to_string(target.user_dir.join(FILE)).unwrap(),
            before
        );
    }

    #[test]
    fn refuses_source_helper_instance_and_external_changes() {
        let (dir, target, helper) = fixture();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        let preview = settings.preview_preedit(Some(false)).unwrap();
        drop(settings);
        let mut other = target.clone();
        other.id = "other".into();
        let second = IbusSettings::open(&other, &dir.path().join("state"), &helper).unwrap();
        assert!(second.apply(preview.clone()).is_err());
        drop(second);
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        fs::write(target.user_dir.join(FILE), "patch:\n  another: true\n").unwrap();
        assert!(settings.apply(preview.clone()).is_err());
        fs::remove_file(target.user_dir.join(FILE)).unwrap();
        fs::write(target.user_dir.join("ibus_rime.yaml"), "style: {}\n").unwrap();
        assert!(settings.apply(preview.clone()).is_err());
        fs::remove_file(target.user_dir.join("ibus_rime.yaml")).unwrap();
        fs::write(&helper, "changed").unwrap();
        assert!(settings.apply(preview).is_err());
    }

    #[test]
    fn backups_packages_and_conflicts_are_transactional() {
        let (dir, target, helper) = fixture();
        fs::write(target.user_dir.join("learning.userdb"), "protected").unwrap();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        settings
            .apply(settings.preview_preedit(Some(false)).unwrap())
            .unwrap();
        let package = settings.export_preedit(None).unwrap();
        settings
            .apply(settings.preview_preedit(Some(true)).unwrap())
            .unwrap();
        assert!(matches!(
            settings.preview_import(&package, false).unwrap(),
            PreeditImport::KeepLocal {
                local: true,
                incoming: false
            }
        ));
        let PreeditImport::Ready(preview) = settings.preview_import(&package, true).unwrap() else {
            panic!()
        };
        settings.apply(preview).unwrap();
        let initial = settings.store().initial().unwrap().unwrap();
        settings
            .apply(settings.preview_restore(&initial.id).unwrap())
            .unwrap();
        assert!(settings.preedit().unwrap().effective);
        assert_eq!(
            fs::read_to_string(target.user_dir.join("learning.userdb")).unwrap(),
            "protected"
        );
    }

    #[test]
    fn invalid_override_and_failed_compile_leave_files_untouched() {
        let (dir, target, helper) = fixture();
        fs::write(
            target.user_dir.join(FILE),
            "patch:\n  style/inline_preedit: 'false'\n",
        )
        .unwrap();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        assert!(settings.preedit().is_err());
        fs::write(&helper, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(IbusSettings::open(&target, &dir.path().join("state2"), &helper).is_err());
        assert!(
            fs::read_to_string(target.user_dir.join(FILE))
                .unwrap()
                .contains("'false'")
        );
    }
}

#[cfg(all(test, unix))]
mod contract_tests {
    use super::tests::fixture;
    use super::*;

    #[test]
    fn zero_exit_without_output_and_mismatched_effective_value_are_rejected() {
        let (dir, target, helper) = fixture();
        let original = fs::read_to_string(&helper).unwrap();
        fs::write(&helper, original.replace("value=false", "value=true")).unwrap();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        assert!(settings.preview_preedit(Some(false)).is_err());
        assert!(!target.user_dir.join(FILE).exists());
        fs::write(&helper, "#!/bin/sh\nexit 0\n").unwrap();
        assert!(IbusSettings::open(&target, &dir.path().join("state2"), &helper).is_err());
    }

    #[test]
    fn real_helper_round_trip_and_disabled_auto_patch() {
        let Some(helper) = std::env::var_os("RIME_GUI_TEST_IBUS_DEPLOYER") else {
            return;
        };
        let helper = PathBuf::from(helper).canonicalize().unwrap();
        let (dir, target, _) = fixture();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        assert!(settings.preedit().unwrap().effective);
        settings
            .apply(settings.preview_preedit(Some(false)).unwrap())
            .unwrap();
        assert!(!settings.preedit().unwrap().effective);
        settings
            .apply(settings.preview_preedit(Some(true)).unwrap())
            .unwrap();
        assert!(settings.preedit().unwrap().effective);
        settings
            .apply(settings.preview_preedit(None).unwrap())
            .unwrap();
        assert_eq!(settings.preedit().unwrap().explicit, None);
        let initial = settings.store().initial().unwrap().unwrap();
        settings
            .apply(settings.preview_restore(&initial.id).unwrap())
            .unwrap();
        assert!(settings.preedit().unwrap().effective);
        drop(settings);
        fs::write(
            target.shared_dir.as_ref().unwrap().join("ibus_rime.yaml"),
            "__patch:\n  style/inline_preedit: true\nstyle:\n  inline_preedit: true\n",
        )
        .unwrap();
        let settings = IbusSettings::open(&target, &dir.path().join("state"), &helper).unwrap();
        assert!(settings.preview_preedit(Some(false)).is_err());
        assert!(!target.user_dir.join(FILE).exists());
    }
}
