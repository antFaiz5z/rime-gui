//! 固定来源资源的只读安装计划，试编译通过后才开放事务提交。

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use crate::{
    config_engine::{CompiledPreview, EngineCompiler, EngineIdentity},
    config_store::{Change, ResourceUpdate, Snapshot, Store},
    recipe_staging::RecipePlan,
    resource_manifest::{Manifest, OwnedFile, OwnedPatch, Resource, ResourceKind},
    static_dictionary,
};

pub fn digest(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

pub struct Plan {
    update: ResourceUpdate,
    config: Vec<Change>,
}

pub struct ValidatedPlan {
    plan: Plan,
    pub compiled: CompiledPreview,
}

/// staged 必须由固定来源下载器产生，摘要使用本模块的 SHA-256。
pub fn recipe_install(store: &Store, target_id: &str, staged: RecipePlan) -> Result<Plan, String> {
    let before = store
        .resource_manifest()
        .map_err(|error| error.to_string())?;
    let mut after = before.clone().unwrap_or_else(|| Manifest {
        version: 1,
        target: target_id.into(),
        resources: BTreeMap::new(),
        files: BTreeMap::new(),
        patches: Vec::new(),
    });
    if after.target != target_id || staged.files.is_empty() || staged.recipes.is_empty() {
        return Err("资源计划的目标或文件清单无效".into());
    }
    let candidates = crate::recipe_catalog::bundled_candidates()?;
    let mut ids = BTreeSet::new();
    for recipe in &staged.recipes {
        if !candidates.contains(recipe) || !ids.insert(recipe.id.to_string()) {
            return Err("资源来源与已核定名录不一致".into());
        }
        if after
            .resources
            .get(recipe.id)
            .is_some_and(|previous| previous.revision != recipe.revision)
        {
            return Err("已安装资源版本不同，请先核对升级计划".into());
        }
        let mut evidence = Vec::new();
        for file in &staged.files {
            if staged
                .owners
                .get(&file.path)
                .is_some_and(|owners| owners.contains(recipe.id))
            {
                evidence.extend_from_slice(file.path.as_bytes());
                evidence.push(0);
                evidence.extend_from_slice(digest(&file.after).as_bytes());
                evidence.push(0);
            }
        }
        let transaction = format!("install-{}", &digest(&evidence)[7..31]);
        let provides = recipe
            .provides
            .iter()
            .map(|value| {
                value
                    .split_once(':')
                    .map_or(value.as_str(), |(_, id)| id)
                    .to_string()
            })
            .collect();
        after.resources.insert(
            recipe.id.into(),
            Resource {
                kind: if recipe.id == "essay" {
                    ResourceKind::Dictionary
                } else {
                    ResourceKind::Scheme
                },
                source_url: format!("https://github.com/{}", recipe.repository),
                revision: recipe.revision.into(),
                digest: digest(&evidence),
                license: recipe.license.into(),
                provides,
                dependencies: recipe.dependencies.iter().cloned().collect(),
                related_schemes: BTreeSet::new(),
                transaction,
            },
        );
    }
    let mut files = Vec::new();
    let mut paths = BTreeSet::new();
    for file in staged.files {
        let owners = staged.owners.get(&file.path).ok_or("资源文件缺少归属")?;
        if owners.is_empty()
            || !owners.is_subset(&ids)
            || !paths.insert(file.path.clone())
            || digest(&file.after) != file.digest
        {
            return Err("资源文件归属或摘要无效".into());
        }
        let observed = store
            .read_resource(&file.path)
            .map_err(|error| error.to_string())?;
        if observed != file.before {
            return Err(format!("文件已被外部修改：{}", file.path));
        }
        if observed.as_ref().is_some_and(|bytes| bytes != &file.after) {
            return Err(format!("保留已有同名文件：{}", file.path));
        }
        let ownership = after
            .files
            .entry(file.path.clone())
            .or_insert_with(|| OwnedFile {
                owners: BTreeSet::new(),
                original_digest: observed.as_deref().map(digest),
                installed_digest: None,
                created_by_tool: observed.is_none(),
                externally_managed: observed.is_some(),
                backup: None,
            });
        if ownership
            .installed_digest
            .as_ref()
            .is_some_and(|previous| observed.as_deref().map(digest).as_ref() != Some(previous))
        {
            return Err(format!("已安装资源被手动修改：{}", file.path));
        }
        ownership.owners.extend(owners.iter().cloned());
        ownership.installed_digest = Some(file.digest);
        files.push(Change {
            file: file.path,
            before: file.before,
            after: Some(file.after),
        });
    }
    if staged.owners.keys().any(|path| !paths.contains(path)) {
        return Err("资源归属清单包含未计划文件".into());
    }
    after.validate()?;
    Ok(Plan {
        update: ResourceUpdate {
            files,
            before,
            after,
        },
        config: Vec::new(),
    })
}

pub fn dictionary_import(
    store: &Store,
    target: &str,
    source: &[u8],
    available: &BTreeSet<String>,
) -> Result<Plan, String> {
    let inspected = static_dictionary::inspect(source)?;
    let observed = store
        .read_resource(&inspected.filename())
        .map_err(|error| error.to_string())?;
    let change = static_dictionary::prepare_import(source, observed.as_deref(), available)?;
    let before = store
        .resource_manifest()
        .map_err(|error| error.to_string())?;
    let mut after = before.clone().unwrap_or_else(|| Manifest {
        version: 1,
        target: target.into(),
        resources: BTreeMap::new(),
        files: BTreeMap::new(),
        patches: Vec::new(),
    });
    if after.target != target {
        return Err("资源清单属于其他目标".into());
    }
    let id = format!("dict.{}", inspected.metadata.id);
    let fingerprint = digest(source);
    if after
        .resources
        .get(&id)
        .is_some_and(|prior| prior.digest != fingerprint)
    {
        return Err("已登记词典的内容不同，请先核对引用及版本".into());
    }
    after.resources.insert(
        id.clone(),
        Resource {
            kind: ResourceKind::Dictionary,
            source_url: "local:dictionary".into(),
            revision: fingerprint.clone(),
            digest: fingerprint.clone(),
            license: "使用者导入，许可未声明".into(),
            provides: BTreeSet::from([inspected.metadata.id]),
            dependencies: BTreeSet::new(),
            related_schemes: BTreeSet::new(),
            transaction: format!("dictionary-{}", &fingerprint[7..31]),
        },
    );
    let ownership = after
        .files
        .entry(change.file.clone())
        .or_insert_with(|| OwnedFile {
            owners: BTreeSet::new(),
            original_digest: observed.as_deref().map(digest),
            installed_digest: None,
            created_by_tool: observed.is_none(),
            externally_managed: observed.is_some(),
            backup: None,
        });
    ownership.owners.insert(id);
    ownership.installed_digest = Some(fingerprint);
    Plan::from_update(
        ResourceUpdate {
            files: vec![change],
            before,
            after,
        },
        Vec::new(),
    )
}

impl Plan {
    /// 将已核对的资源差异与配置基线放在同一试编译计划中。
    pub fn from_update(update: ResourceUpdate, config: Vec<Change>) -> Result<Self, String> {
        update.after.validate()?;
        Self {
            update,
            config: Vec::new(),
        }
        .with_config(config)
    }

    pub fn files(&self) -> &[Change] {
        &self.update.files
    }
    pub fn manifest(&self) -> &Manifest {
        &self.update.after
    }
    pub fn changes(&self) -> &[Change] {
        &self.config
    }
    pub fn with_owned_patch(mut self, patch: OwnedPatch, schema: &str) -> Result<Self, String> {
        self.update
            .after
            .resources
            .get_mut(&patch.owner)
            .ok_or("补丁对应的资源尚未登记")?
            .related_schemes
            .insert(schema.into());
        self.update.after.patches.retain(|previous| {
            previous.file != patch.file || previous.config_path != patch.config_path
        });
        self.update.after.patches.push(patch);
        self.update.after.validate()?;
        Ok(self)
    }

    pub fn with_config(mut self, changes: Vec<Change>) -> Result<Self, String> {
        let mut names = BTreeSet::new();
        if changes.iter().any(|change| {
            !crate::config_store::valid_filename(&change.file)
                || !names.insert(change.file.to_lowercase())
                || self
                    .update
                    .files
                    .iter()
                    .any(|file| file.file.eq_ignore_ascii_case(&change.file))
        }) {
            return Err("引用补丁路径无效或与资源冲突".into());
        }
        self.config = changes;
        Ok(self)
    }

    pub fn try_compile(
        self,
        compiler: &EngineCompiler,
        identity: &EngineIdentity,
        trusted_sources: &BTreeMap<String, String>,
        schema: &str,
    ) -> Result<ValidatedPlan, String> {
        let mut sources = trusted_sources.clone();
        let mut assets = BTreeMap::new();
        for file in self.update.files.iter().chain(&self.config) {
            if !file.file.ends_with(".yaml") {
                if file.file != "essay.txt" {
                    return Err("此类资源尚无隔离试编译适配".into());
                }
                if let Some(bytes) = &file.after {
                    assets.insert(file.file.clone(), bytes.clone());
                }
                continue;
            }
            match &file.after {
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).map_err(|_| "配置源文件不是 UTF-8")?;
                    sources.insert(file.file.clone(), text.into());
                }
                None => {
                    sources.remove(&file.file);
                }
            }
        }
        for file in &self.update.files {
            if let Some(dictionary) = file.file.strip_suffix(".dict.yaml")
                && file.after.is_some()
                && self
                    .update
                    .after
                    .resources
                    .contains_key(&format!("dict.{dictionary}"))
            {
                compiler
                    .validate_dictionary(&sources, &assets, dictionary, identity)
                    .map_err(|error| format!("词典 {dictionary} 无法生成可用词表：{error}"))?;
            }
        }
        let compiled = compiler
            .compile_with_assets(&sources, &assets, schema, identity)
            .map_err(|error| error.to_string())?;
        Ok(ValidatedPlan {
            plan: self,
            compiled,
        })
    }
}

impl ValidatedPlan {
    pub fn apply(self, store: &Store) -> Result<Snapshot, String> {
        store
            .apply_resources(&self.plan.config, self.plan.update)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{recipe_catalog, recipe_staging::PlannedFile};
    use std::{fs, time::Duration};

    fn fixture(before: Option<Vec<u8>>) -> RecipePlan {
        let bytes = b"config_version: '1.0'\n".to_vec();
        RecipePlan {
            recipes: recipe_catalog::resolve("prelude").unwrap(),
            files: vec![PlannedFile {
                path: "default.yaml".into(),
                digest: digest(&bytes),
                before,
                after: bytes,
            }],
            owners: BTreeMap::from([("default.yaml".into(), BTreeSet::from(["prelude".into()]))]),
        }
    }

    #[test]
    fn failed_compile_keeps_resources_manifest_and_learning_data() {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("target")).unwrap();
        let store = Store::open(
            directory.path().join("target"),
            directory.path().join("state"),
        )
        .unwrap();
        fs::write(store.root().join("personal.userdb"), b"learning").unwrap();
        let plan = recipe_install(&store, "fixture", fixture(None)).unwrap();
        assert!(plan.manifest().validate().is_ok());
        let identity = EngineIdentity {
            version: "fixture".into(),
            modules: Vec::new(),
        };
        let compiler = EngineCompiler::new(
            std::env::current_exe().unwrap(),
            identity.clone(),
            Duration::from_secs(2),
        )
        .unwrap();
        let sources = BTreeMap::from([(
            "synthetic.schema.yaml".into(),
            "schema:\n  schema_id: synthetic\n".into(),
        )]);
        assert!(
            plan.try_compile(&compiler, &identity, &sources, "synthetic")
                .is_err()
        );
        assert!(!store.root().join("default.yaml").exists());
        assert!(store.resource_manifest().unwrap().is_none());
        assert_eq!(
            fs::read(store.root().join("personal.userdb")).unwrap(),
            b"learning"
        );
    }

    #[test]
    fn matching_preexisting_file_is_protected_and_conflicts_are_readonly() {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("target")).unwrap();
        let store = Store::open(
            directory.path().join("target"),
            directory.path().join("state"),
        )
        .unwrap();
        let bytes = b"config_version: '1.0'\n".to_vec();
        fs::write(store.root().join("default.yaml"), &bytes).unwrap();
        let plan = recipe_install(&store, "fixture", fixture(Some(bytes.clone()))).unwrap();
        let owned = &plan.manifest().files["default.yaml"];
        assert!(owned.externally_managed);
        assert!(!owned.created_by_tool);
        assert_eq!(owned.original_digest, Some(digest(&bytes)));
        fs::write(store.root().join("default.yaml"), b"personal: true\n").unwrap();
        assert!(recipe_install(&store, "fixture", fixture(Some(bytes))).is_err());
        let altered = fs::read(store.root().join("default.yaml")).unwrap();
        assert!(recipe_install(&store, "fixture", fixture(Some(altered.clone()))).is_err());
        assert_eq!(
            fs::read(store.root().join("default.yaml")).unwrap(),
            altered
        );
        assert!(store.resource_manifest().unwrap().is_none());
    }
}

#[cfg(test)]
#[test]
fn trial_compiles_and_installs_all_reviewed_luna_sources_when_provided() {
    let Some(directory) = std::env::var_os("RIME_GUI_TEST_REVIEWED_DIR") else {
        return;
    };
    let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
        return;
    };
    let identity = EngineIdentity {
        version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap(),
        modules: Vec::new(),
    };
    let compiler = EngineCompiler::new(
        binary.into(),
        identity.clone(),
        std::time::Duration::from_secs(20),
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("user");
    std::fs::create_dir(&target).unwrap();
    let store = Store::open(&target, root.path().join("state")).unwrap();
    let staged = crate::recipe_staging::prepare_reviewed_sources(
        "luna-pinyin",
        std::path::Path::new(&directory),
        &target,
        digest,
    )
    .unwrap();
    let plan = recipe_install(&store, "fixture", staged).unwrap();
    assert_eq!(plan.files().len(), 14);
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    let validated = plan
        .try_compile(&compiler, &identity, &BTreeMap::new(), "luna_pinyin")
        .unwrap();
    assert!(validated.compiled.compiled_yaml.contains("luna_pinyin"));
    validated.apply(&store).unwrap();
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 14);
    assert_eq!(
        store.resource_manifest().unwrap().unwrap().resources.len(),
        4
    );
    assert!(store.initial().unwrap().is_none());
}
