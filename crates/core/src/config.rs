//! 将配置来源、草稿、试编译与实际保存绑定到同一个管理目标。

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, io,
    path::{Path, PathBuf},
};

use crate::{
    config_engine::{CompiledPreview, EngineCompiler, EngineError, EngineIdentity},
    config_store::{Change, Snapshot, Store, StoreError, valid_filename},
    config_yaml::{
        ConfigValue, PatchEdit, YamlError, compiled_value, edit_patch, patch_fields, patch_value,
    },
};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Frontend {
    Squirrel,
    Weasel,
    Fcitx5,
    IBus,
}

impl Frontend {
    pub fn yaml_override(self) -> Option<&'static str> {
        match self {
            Self::Squirrel => Some("squirrel.custom.yaml"),
            Self::Weasel => Some("weasel.custom.yaml"),
            Self::Fcitx5 | Self::IBus => None,
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ConfigTarget {
    directory: PathBuf,
    pub frontend: Frontend,
    pub schema: String,
    pub instance: String,
}

impl ConfigTarget {
    pub fn new(
        store: &Store,
        frontend: Frontend,
        schema: &str,
        instance: &str,
    ) -> Result<Self, ConfigError> {
        if schema.is_empty()
            || !schema
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || instance.is_empty()
        {
            return Err(ConfigError::InvalidTarget);
        }
        Ok(Self {
            directory: store.root().to_path_buf(),
            frontend,
            schema: schema.into(),
            instance: instance.into(),
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Scope {
    Global,
    Schema,
    Frontend,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Field {
    /// 包括组件实例的规范 Rime 配置路径。
    pub path: String,
    pub component: String,
    /// 只有确认方案引入全局配置的字段才允许显示全局继承。
    pub inherits_global: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValueSource {
    Explicit { file: String, value: ConfigValue },
    Inherited { file: String, value: ConfigValue },
    Unset,
    ReadOnly(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectiveValue {
    Confirmed(Option<ConfigValue>),
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldState {
    pub component: String,
    pub source: ValueSource,
    pub effective: EffectiveValue,
}

#[derive(Debug)]
pub enum ConfigError {
    InvalidTarget,
    MissingBaseline(String),
    UnsupportedStorage,
    InstallationSettingReadOnly(String),
    UnverifiedScope(String),
    MissingInitialSnapshot,
    InvalidUtf8,
    Store(StoreError),
    Yaml(YamlError),
    Engine(EngineError),
    Io(io::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTarget => write!(f, "管理目标不一致或方案标识无效"),
            Self::MissingBaseline(name) => write!(f, "文件不在本次读取范围：{name}"),
            Self::InstallationSettingReadOnly(path) => write!(
                f,
                "{path} 属于 installation.yaml 安装信息；前端重新读取和事务恢复尚未验证，暂不支持修改"
            ),
            Self::UnsupportedStorage => write!(f, "当前前端存储需要专用适配器"),
            Self::UnverifiedScope(name) => write!(f, "试编译未覆盖此配置文件：{name}"),
            Self::MissingInitialSnapshot => write!(f, "当前目标没有初始备份"),
            Self::InvalidUtf8 => write!(f, "配置文件不是可编辑的 UTF-8 文本"),
            Self::Store(error) => write!(f, "{error}"),
            Self::Yaml(error) => write!(f, "{error}"),
            Self::Engine(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<StoreError> for ConfigError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}
impl From<YamlError> for ConfigError {
    fn from(error: YamlError) -> Self {
        Self::Yaml(error)
    }
}
impl From<EngineError> for ConfigError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}
impl From<io::Error> for ConfigError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone)]
pub struct ChangePlan {
    target: ConfigTarget,
    baseline: BTreeMap<String, Option<Vec<u8>>>,
    updated: BTreeMap<String, Option<Vec<u8>>>,
}

impl ChangePlan {
    pub fn capture(
        store: &Store,
        target: ConfigTarget,
        names: &[String],
    ) -> Result<Self, ConfigError> {
        if store.root() != target.directory {
            return Err(ConfigError::InvalidTarget);
        }
        let baseline = store.read(names)?.files;
        Ok(Self {
            target,
            baseline,
            updated: BTreeMap::new(),
        })
    }

    pub fn target(&self) -> &ConfigTarget {
        &self.target
    }

    pub fn bytes(&self, name: &str) -> Result<Option<&[u8]>, ConfigError> {
        self.updated
            .get(name)
            .or_else(|| self.baseline.get(name))
            .map(|state| state.as_deref())
            .ok_or_else(|| ConfigError::MissingBaseline(name.into()))
    }

    fn text(&self, name: &str) -> Result<Option<&str>, ConfigError> {
        self.bytes(name)?
            .map(|bytes| std::str::from_utf8(bytes).map_err(|_| ConfigError::InvalidUtf8))
            .transpose()
    }

    fn file_for(&self, scope: Scope) -> Result<String, ConfigError> {
        match scope {
            Scope::Global => Ok("default.custom.yaml".into()),
            Scope::Schema => Ok(format!("{}.custom.yaml", self.target.schema)),
            Scope::Frontend => self
                .target
                .frontend
                .yaml_override()
                .map(str::to_owned)
                .ok_or(ConfigError::UnsupportedStorage),
        }
    }

    pub fn inspect(
        &self,
        scope: Scope,
        field: &Field,
        deployed: Option<&crate::deployment::ConfirmedConfig>,
    ) -> FieldState {
        let source = self
            .source(scope, field)
            .unwrap_or_else(|error| ValueSource::ReadOnly(error.to_string()));
        let effective = deployed
            .filter(|state| scope != Scope::Frontend && state.target() == &self.target)
            .and_then(|state| compiled_value(state.yaml(), &field.path).ok())
            .map_or(EffectiveValue::Unknown, EffectiveValue::Confirmed);
        FieldState {
            component: field.component.clone(),
            source,
            effective,
        }
    }

    fn source(&self, scope: Scope, field: &Field) -> Result<ValueSource, ConfigError> {
        Self::check_field(field)?;
        let file = self.file_for(scope)?;
        if let Some(value) = self.value_in(&file, field)? {
            return Ok(ValueSource::Explicit { file, value });
        }
        if scope == Scope::Schema && field.inherits_global {
            let global = self.file_for(Scope::Global)?;
            if let Some(value) = self.value_in(&global, field)? {
                return Ok(ValueSource::Inherited {
                    file: global,
                    value,
                });
            }
        }
        Ok(ValueSource::Unset)
    }

    fn value_in(&self, file: &str, field: &Field) -> Result<Option<ConfigValue>, ConfigError> {
        match self.text(file)? {
            Some(text) => Ok(patch_value(text, &field.path)?),
            None => Ok(None),
        }
    }

    // 安装信息由部署和同步层读取，不能通过方案或前端补丁建立同名覆盖。
    fn check_field(field: &Field) -> Result<(), ConfigError> {
        if matches!(field.path.as_str(), "sync_dir" | "backup_config_files") {
            return Err(ConfigError::InstallationSettingReadOnly(field.path.clone()));
        }
        Ok(())
    }

    pub fn edit(
        &mut self,
        scope: Scope,
        field: &Field,
        action: &PatchEdit,
    ) -> Result<(), ConfigError> {
        Self::check_field(field)?;
        let file = self.file_for(scope)?;
        self.edit_overlay(&file, &field.path, action)
    }

    pub(crate) fn edit_overlay(
        &mut self,
        file: &str,
        path: &str,
        action: &PatchEdit,
    ) -> Result<(), ConfigError> {
        let mut updated = edit_patch(self.text(file)?, path, action)?;
        if self.baseline[file].is_none()
            && matches!(action, PatchEdit::Inherit)
            && let Some(source) = updated.as_deref()
            && patch_fields(source)?.is_empty()
        {
            updated = None;
        }
        self.replace(file, updated.map(String::into_bytes))
    }

    pub(crate) fn replace(
        &mut self,
        file: &str,
        updated: Option<Vec<u8>>,
    ) -> Result<(), ConfigError> {
        let original = self
            .baseline
            .get(file)
            .ok_or_else(|| ConfigError::MissingBaseline(file.into()))?;
        if &updated == original {
            self.updated.remove(file);
        } else {
            self.updated.insert(file.into(), updated);
        }
        Ok(())
    }

    pub fn preview(&self) -> impl Iterator<Item = Change> + '_ {
        self.updated.iter().map(|(name, updated)| Change {
            file: name.clone(),
            before: self.baseline[name].clone(),
            after: updated.clone(),
        })
    }

    pub fn try_compile(
        self,
        compiler: &EngineCompiler,
        required_engine: &EngineIdentity,
        shared_sources: &BTreeMap<String, String>,
    ) -> Result<ValidatedPlan, ConfigError> {
        self.compile_scopes(compiler, required_engine, shared_sources, None)
    }

    /// 前端适配器提供已核实的精确叶路径，另用引擎解析前端补丁后核对取值。
    pub fn try_compile_with_frontend(
        self,
        compiler: &EngineCompiler,
        required_engine: &EngineIdentity,
        shared_sources: &BTreeMap<String, String>,
        verified_fields: &[&str],
    ) -> Result<ValidatedPlan, ConfigError> {
        self.compile_scopes(
            compiler,
            required_engine,
            shared_sources,
            Some(verified_fields),
        )
    }

    fn compile_scopes(
        self,
        compiler: &EngineCompiler,
        required_engine: &EngineIdentity,
        shared_sources: &BTreeMap<String, String>,
        frontend_fields: Option<&[&str]>,
    ) -> Result<ValidatedPlan, ConfigError> {
        let mut sources = shared_sources.clone();
        if sources.keys().any(|key| !valid_filename(key)) {
            return Err(ConfigError::InvalidTarget);
        }
        for name in self.baseline.keys() {
            if let Some(text) = self.text(name)? {
                sources.insert(name.clone(), text.into());
            } else if name.ends_with(".custom.yaml") {
                sources.remove(name);
            }
        }
        let schema_override = self.file_for(Scope::Schema)?;
        for name in self.updated.keys() {
            if name != "default.custom.yaml" && name != &schema_override {
                if name != "squirrel.custom.yaml" || self.target.frontend != Frontend::Squirrel {
                    return Err(ConfigError::UnverifiedScope(name.clone()));
                }
                let fields =
                    frontend_fields.ok_or_else(|| ConfigError::UnverifiedScope(name.clone()))?;
                self.verify_frontend(compiler, required_engine, &sources, fields)?;
            }
        }
        let preview = compiler.compile(&sources, &self.target.schema, required_engine)?;
        Ok(ValidatedPlan {
            plan: self,
            preview,
        })
    }

    fn verify_frontend(
        &self,
        compiler: &EngineCompiler,
        engine: &EngineIdentity,
        sources: &BTreeMap<String, String>,
        allowed: &[&str],
    ) -> Result<(), ConfigError> {
        const FILE: &str = "squirrel.custom.yaml";
        const PROBE: &str = "rime_gui_frontend_probe";
        let invalid = || ConfigError::UnverifiedScope(FILE.into());
        if !sources.contains_key("squirrel.yaml")
            || sources.contains_key(&format!("{PROBE}.schema.yaml"))
        {
            return Err(invalid());
        }
        let before = self.baseline.get(FILE).ok_or_else(invalid)?;
        let before = before
            .as_deref()
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| ConfigError::InvalidUtf8)?;
        let fields = |text: Option<&str>| -> Result<BTreeMap<String, ConfigValue>, ConfigError> {
            Ok(text
                .map(patch_fields)
                .transpose()?
                .unwrap_or_default()
                .into_iter()
                .collect())
        };
        let before = fields(before)?;
        let after = fields(self.text(FILE)?)?;
        let changed: BTreeSet<_> = before
            .keys()
            .chain(after.keys())
            .filter(|path| before.get(*path) != after.get(*path))
            .collect();
        for path in &changed {
            if !allowed.contains(&path.as_str())
                || !(path.starts_with("style/") || path.starts_with("preset_color_schemes/"))
                || path.split('/').any(|part| {
                    part.is_empty() || part.starts_with("__") || part.contains(['@', ':', '.'])
                })
                || after.get(*path).is_some_and(|value| {
                    !matches!(
                        value,
                        ConfigValue::String(_) | ConfigValue::Integer(_) | ConfigValue::Bool(_)
                    )
                })
            {
                return Err(invalid());
            }
        }
        let mut probe_sources = sources.clone();
        probe_sources.insert(format!("{PROBE}.schema.yaml"), format!(
            "schema:\n  schema_id: {PROBE}\nverified_style:\n  __include: squirrel:/style\nverified_colors:\n  __include: squirrel:/preset_color_schemes\n"
        ));
        let actual = compiler.compile(&probe_sources, PROBE, engine)?;
        let fallback = if changed.iter().any(|path| !after.contains_key(*path)) {
            probe_sources.remove(FILE);
            Some(compiler.compile(&probe_sources, PROBE, engine)?)
        } else {
            None
        };
        for path in changed {
            let probe_path = if let Some(suffix) = path.strip_prefix("style/") {
                format!("verified_style/{suffix}")
            } else {
                format!(
                    "verified_colors/{}",
                    path.strip_prefix("preset_color_schemes/")
                        .ok_or_else(invalid)?
                )
            };
            let observed = compiled_value(&actual.compiled_yaml, &probe_path)?;
            let expected = match after.get(path) {
                Some(value) => Some(value.clone()),
                None => compiled_value(
                    &fallback.as_ref().ok_or_else(invalid)?.compiled_yaml,
                    &probe_path,
                )?,
            };
            if observed != expected {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

pub struct ValidatedPlan {
    plan: ChangePlan,
    preview: CompiledPreview,
}

impl ValidatedPlan {
    pub fn preview(&self) -> &CompiledPreview {
        &self.preview
    }

    pub fn target(&self) -> &ConfigTarget {
        self.plan.target()
    }

    pub fn changes(&self) -> impl Iterator<Item = Change> + '_ {
        self.plan.preview()
    }

    pub(crate) fn expected_files(&self) -> BTreeMap<String, Option<Vec<u8>>> {
        self.plan
            .baseline
            .iter()
            .map(|(name, before)| {
                (
                    name.clone(),
                    self.plan.updated.get(name).unwrap_or(before).clone(),
                )
            })
            .collect()
    }

    /// 消费同一个试编译计划。存储层再次核对完整的读取范围。
    pub fn apply(self, store: &Store) -> Result<Option<Snapshot>, ConfigError> {
        if store.root() != self.plan.target.directory {
            return Err(ConfigError::InvalidTarget);
        }
        let changed = !self.plan.updated.is_empty();
        let changes: Vec<_> = self
            .plan
            .baseline
            .iter()
            .map(|(name, before)| Change {
                file: name.clone(),
                before: before.clone(),
                after: self.plan.updated.get(name).unwrap_or(before).clone(),
            })
            .collect();
        let saved = store.apply(&changes)?;
        Ok(changed.then_some(saved))
    }
}

pub struct RestorePreview {
    pub plan: ChangePlan,
    pub conflicts: Vec<String>,
    pub outside_scope: Vec<String>,
}

pub fn prepare_restore(
    store: &Store,
    target: ConfigTarget,
    baseline_files: &[String],
    selected_revision: Option<&str>,
    accepted_conflicts: &BTreeSet<String>,
) -> Result<RestorePreview, ConfigError> {
    let selected = match selected_revision {
        Some(id) => store.load_snapshot(id)?,
        None => store
            .initial()?
            .ok_or(ConfigError::MissingInitialSnapshot)?,
    };
    let mut plan = ChangePlan::capture(store, target, baseline_files)?;
    let last_expected = store.last_expected()?;
    let mut conflicts = Vec::new();
    let mut outside_scope = Vec::new();
    for (name, desired) in selected.files {
        let Some(current) = plan.baseline.get(&name) else {
            outside_scope.push(name);
            continue;
        };
        if current == &desired {
            continue;
        }
        if last_expected.get(&name) != Some(current) && !accepted_conflicts.contains(&name) {
            conflicts.push(name);
            continue;
        }
        plan.replace(&name, desired)?;
    }
    Ok(RestorePreview {
        plan,
        conflicts,
        outside_scope,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontend_leaf_changes_require_opt_in_and_engine_resolved_fallback() {
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("user");
        fs::create_dir(&root).unwrap();
        let original = b"# frontend\npatch:\n  style/candidate_list_layout: stacked\n  custom/unknown: 'keep'\n";
        fs::write(root.join("squirrel.custom.yaml"), original).unwrap();
        let store = Store::open(&root, fixture.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "synthetic", "test").unwrap();
        let names = vec![
            "synthetic.custom.yaml".into(),
            "squirrel.custom.yaml".into(),
        ];
        let sources = BTreeMap::from([
            ("synthetic.schema.yaml".into(), "schema:\n  schema_id: synthetic\nmenu:\n  page_size: 5\n".into()),
            ("squirrel.yaml".into(), "style:\n  candidate_list_layout: linear\npreset_color_schemes:\n  graphite:\n    back_color: 0xff112233\n".into()),
        ]);
        let identity = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap(),
            modules: Vec::new(),
        };
        let compiler = EngineCompiler::new(
            binary.into(),
            identity.clone(),
            std::time::Duration::from_secs(6),
        )
        .unwrap();
        let layout = field("style/candidate_list_layout", "frontend", false);
        let color = field(
            "preset_color_schemes/graphite/back_color",
            "frontend",
            false,
        );
        let allowed = [layout.path.as_str(), color.path.as_str()];
        let mut plan = ChangePlan::capture(&store, target.clone(), &names).unwrap();
        plan.edit(
            Scope::Frontend,
            &layout,
            &PatchEdit::Set(ConfigValue::String("linear".into())),
        )
        .unwrap();
        plan.edit(
            Scope::Frontend,
            &color,
            &PatchEdit::Set(ConfigValue::String("0xaa224488".into())),
        )
        .unwrap();
        assert!(matches!(
            plan.clone().try_compile(&compiler, &identity, &sources),
            Err(ConfigError::UnverifiedScope(_))
        ));
        assert!(matches!(
            plan.clone()
                .try_compile_with_frontend(&compiler, &identity, &sources, &[]),
            Err(ConfigError::UnverifiedScope(_))
        ));
        let mut missing = sources.clone();
        missing.remove("squirrel.yaml");
        assert!(
            plan.clone()
                .try_compile_with_frontend(&compiler, &identity, &missing, &allowed)
                .is_err()
        );
        let valid = plan
            .try_compile_with_frontend(&compiler, &identity, &sources, &allowed)
            .unwrap();
        valid.apply(&store).unwrap();
        let saved = fs::read_to_string(root.join("squirrel.custom.yaml")).unwrap();
        assert!(saved.starts_with("# frontend\n") && saved.contains("custom/unknown: 'keep'"));
        assert!(saved.contains("0xaa224488"));
        let mut reset = ChangePlan::capture(&store, target, &names).unwrap();
        reset
            .edit(Scope::Frontend, &layout, &PatchEdit::Inherit)
            .unwrap();
        reset
            .try_compile_with_frontend(&compiler, &identity, &sources, &allowed)
            .unwrap()
            .apply(&store)
            .unwrap();
        let saved = fs::read_to_string(root.join("squirrel.custom.yaml")).unwrap();
        assert!(!saved.contains("candidate_list_layout"));
        assert!(saved.contains("custom/unknown: 'keep'"));
    }
    use std::{fs, time::Duration};

    fn field(path: &str, component: &str, inherits_global: bool) -> Field {
        Field {
            path: path.into(),
            component: component.into(),
            inherits_global,
        }
    }

    #[test]
    fn read_and_edit_preserve_context_and_leave_files_unchanged() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("user");
        fs::create_dir(&root).unwrap();
        let saved = b"# newlines\r\npatch:\r\n  menu/page_size: 5 # active\r\n  translator/tone: 'keep'\r\n";
        fs::write(root.join("default.custom.yaml"), saved).unwrap();
        let store = Store::open(&root, fixture.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "luna_pinyin", "test").unwrap();
        let names = vec![
            "default.custom.yaml".into(),
            "luna_pinyin.custom.yaml".into(),
        ];
        let mut draft = ChangePlan::capture(&store, target.clone(), &names).unwrap();
        let page = field("menu/page_size", "menu", true);
        let unrelated = field("menu/page_size", "other", false);
        assert_eq!(
            draft.inspect(Scope::Schema, &page, None).source,
            ValueSource::Inherited {
                file: "default.custom.yaml".into(),
                value: ConfigValue::Integer(5)
            }
        );
        assert_eq!(
            draft.inspect(Scope::Schema, &unrelated, None).source,
            ValueSource::Unset
        );
        assert_eq!(
            draft.inspect(Scope::Schema, &page, None).effective,
            EffectiveValue::Unknown
        );
        draft
            .edit(
                Scope::Schema,
                &page,
                &PatchEdit::Set(ConfigValue::Integer(7)),
            )
            .unwrap();
        assert_eq!(draft.preview().count(), 1);
        assert!(!root.join("luna_pinyin.custom.yaml").exists());
        draft
            .edit(Scope::Schema, &page, &PatchEdit::Inherit)
            .unwrap();
        // 持续草稿编辑应与原本未应用的状态相同，不创建一个空覆盖文件。
        assert_eq!(draft.preview().count(), 0);
        assert_eq!(fs::read(root.join("default.custom.yaml")).unwrap(), saved);
        let other = fixture.path().join("other");
        fs::create_dir(&other).unwrap();
        let foreign = Store::open(&other, fixture.path().join("state2")).unwrap();
        assert!(matches!(
            ChangePlan::capture(&foreign, target, &names),
            Err(ConfigError::InvalidTarget)
        ));
    }

    #[test]
    fn installation_settings_are_read_only_without_changing_other_drafts() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("user");
        fs::create_dir(&root).unwrap();
        let original =
            b"# preserve comment\npatch:\n  menu/page_size: 5\n  custom/unknown: 'keep'\n";
        fs::write(root.join("default.custom.yaml"), original).unwrap();
        let installation = b"# installation\nsync_dir: 'existing'\nbackup_config_files: false\n";
        fs::write(root.join("installation.yaml"), installation).unwrap();
        let store = Store::open(&root, fixture.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "sample", "test").unwrap();
        let names = vec![
            "default.custom.yaml".into(),
            "sample.custom.yaml".into(),
            "squirrel.custom.yaml".into(),
        ];
        let mut plan = ChangePlan::capture(&store, target, &names).unwrap();
        plan.edit(
            Scope::Schema,
            &field("menu/page_size", "menu", true),
            &PatchEdit::Set(ConfigValue::Integer(7)),
        )
        .unwrap();
        let before: Vec<_> = plan.preview().map(|c| (c.file, c.after)).collect();
        for path in ["sync_dir", "backup_config_files"] {
            for scope in [Scope::Global, Scope::Schema, Scope::Frontend] {
                let setting = field(path, "installation", false);
                assert!(
                    matches!(plan.inspect(scope, &setting, None).source, ValueSource::ReadOnly(reason) if reason.contains("installation.yaml"))
                );
                for action in [
                    PatchEdit::Set(ConfigValue::String("new".into())),
                    PatchEdit::Inherit,
                ] {
                    assert!(matches!(
                        plan.edit(scope, &setting, &action),
                        Err(ConfigError::InstallationSettingReadOnly(found)) if found == path
                    ));
                }
            }
        }
        assert_eq!(
            plan.preview()
                .map(|c| (c.file, c.after))
                .collect::<Vec<_>>(),
            before
        );
        assert_eq!(
            fs::read(root.join("default.custom.yaml")).unwrap(),
            original
        );
        assert_eq!(
            fs::read(root.join("installation.yaml")).unwrap(),
            installation
        );
        assert!(!root.join("sample.custom.yaml").exists());
        assert!(!root.join("squirrel.custom.yaml").exists());

        // 自定义组件的嵌套同名键继续遵循既有补丁编辑规则。
        for path in ["custom/sync_dir", "custom/backup_config_files"] {
            plan.edit(
                Scope::Schema,
                &field(path, "custom", false),
                &PatchEdit::Set(ConfigValue::Bool(false)),
            )
            .unwrap();
        }
    }

    #[test]
    fn actual_engine_validates_saved_plan_and_restore() {
        let Some(executable) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("user");
        fs::create_dir(&root).unwrap();
        let lookup_file = "luna_pinyin.custom.yaml";
        let existing = b"# one\npatch:\n  menu/page_size: 5 # five\n  style/custom: 'keep'\n";
        fs::write(root.join(lookup_file), existing).unwrap();
        fs::create_dir(root.join("synthetic.userdb")).unwrap();
        fs::write(root.join("synthetic.userdb/KEEP"), b"fixture").unwrap();
        let store = Store::open(&root, fixture.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "luna_pinyin", "test").unwrap();
        let sources = BTreeMap::from([(
            "luna_pinyin.schema.yaml".into(),
            "schema:\n  schema_id: luna_pinyin\n  name: Fixture\nmenu:\n  page_size: 5\n".into(),
        )]);
        let engine = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap(),
            modules: Vec::new(),
        };
        let compiler =
            EngineCompiler::new(executable.into(), engine.clone(), Duration::from_secs(6)).unwrap();
        let names = vec![lookup_file.into(), "default.custom.yaml".into()];
        let mut plan = ChangePlan::capture(&store, target.clone(), &names).unwrap();
        let field = field("menu/page_size", "menu", true);
        plan.edit(
            Scope::Schema,
            &field,
            &PatchEdit::Set(ConfigValue::Integer(7)),
        )
        .unwrap();
        let validated = plan.try_compile(&compiler, &engine, &sources).unwrap();
        assert_eq!(
            compiled_value(&validated.preview().compiled_yaml, &field.path).unwrap(),
            Some(ConfigValue::Integer(7))
        );
        use crate::deployment::{
            DeploymentAdapter, DeploymentBook, DeploymentResult, DeploymentStatus, DeploymentTicket,
        };
        #[derive(Default)]
        struct Accepted(usize);
        impl DeploymentAdapter for Accepted {
            fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                self.0 += 1;
                DeploymentResult::Accepted
            }
        }
        let mut adapter = Accepted::default();
        let expected = validated.preview().compiled_yaml.clone();
        let previewed = validated.changes().next().unwrap().after.unwrap();
        let manual_baseline = store.snapshot(&names, "manual").unwrap();
        assert_eq!(
            manual_baseline.files[lookup_file].as_deref(),
            Some(existing.as_slice())
        );
        let mut deployments = DeploymentBook::default();
        deployments.apply(&store, validated).unwrap();
        let saved = fs::read(root.join(lookup_file)).unwrap();
        assert_eq!(saved, previewed);
        assert_eq!(
            saved,
            b"# one\npatch:\n  menu/page_size: 7 # five\n  style/custom: 'keep'\n"
        );
        assert!(deployments.confirmed(&target).is_none());

        // 模拟外部编辑。部署器必须在请求发出前发现文件不匹配。
        fs::write(root.join(lookup_file), b"patch:\n  menu/page_size: 9\n").unwrap();
        assert!(
            deployments
                .request_saved(&store, &target, &mut adapter)
                .is_err()
        );
        assert_eq!(adapter.0, 0);
        let conflict =
            prepare_restore(&store, target.clone(), &names, None, &BTreeSet::new()).unwrap();
        assert_eq!(conflict.conflicts, [lookup_file]);
        assert_eq!(conflict.plan.preview().count(), 0);
        fs::write(root.join(lookup_file), &saved).unwrap();
        let ticket = deployments
            .request_saved(&store, &target, &mut adapter)
            .unwrap();
        assert_eq!(
            deployments.status(&target),
            Some(DeploymentStatus::Requested)
        );
        assert!(deployments.confirmed(&target).is_none());
        assert!(deployments.complete(
            &ticket,
            DeploymentResult::Confirmed {
                observed_yaml: expected
            }
        ));
        assert_eq!(
            deployments.status(&target),
            Some(DeploymentStatus::Confirmed)
        );

        let revision = store.snapshot(&names, "manual").unwrap();
        let maintenance = deployments.pause_for_maintenance(&target).unwrap();
        let proposed =
            prepare_restore(&store, target.clone(), &names, None, &BTreeSet::new()).unwrap();
        assert!(proposed.conflicts.is_empty());
        let restore = proposed
            .plan
            .try_compile(&compiler, &engine, &sources)
            .unwrap();
        assert_eq!(
            compiled_value(&restore.preview().compiled_yaml, &field.path).unwrap(),
            Some(ConfigValue::Integer(5))
        );
        deployments
            .apply_maintenance(&maintenance, &store, restore)
            .unwrap();
        deployments
            .finish_maintenance(&store, maintenance, true, &mut adapter)
            .unwrap();
        assert_eq!(adapter.0, 2);
        assert_eq!(fs::read(root.join(lookup_file)).unwrap(), existing);
        assert_eq!(
            fs::read(root.join("synthetic.userdb/KEEP")).unwrap(),
            b"fixture"
        );
        let from_history =
            prepare_restore(&store, target, &names, Some(&revision.id), &BTreeSet::new()).unwrap();
        assert_eq!(
            from_history.plan.preview().next().unwrap().after,
            Some(saved)
        );
    }
}
