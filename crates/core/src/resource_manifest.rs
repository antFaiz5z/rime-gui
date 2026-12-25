//! 资源来源与多对多文件归属。移除计划仅读取证据，执行层须再次复核路径和内容。

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    /// 管理目标的稳定逻辑标识，不保存本机绝对路径。
    pub target: String,
    pub resources: BTreeMap<String, Resource>,
    pub files: BTreeMap<String, OwnedFile>,
    pub patches: Vec<OwnedPatch>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Scheme,
    Dictionary,
    Phrase,
    Script,
    Opencc,
    Model,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub kind: ResourceKind,
    pub source_url: String,
    /// 固定提交或版本，不接受 latest、HEAD 等浮动引用。
    pub revision: String,
    pub digest: String,
    pub license: String,
    pub provides: BTreeSet<String>,
    pub dependencies: BTreeSet<String>,
    pub related_schemes: BTreeSet<String>,
    pub transaction: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedFile {
    pub owners: BTreeSet<String>,
    pub original_digest: Option<String>,
    pub installed_digest: Option<String>,
    pub created_by_tool: bool,
    pub externally_managed: bool,
    /// 覆盖原文件时记录备份的逻辑相对位置。
    pub backup: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedPatch {
    pub owner: String,
    pub file: String,
    pub config_path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeepReason {
    UnknownOwnership,
    ExternalManagement,
    PreExisting,
    SharedOwner,
    Referenced,
    UnresolvedReferences,
    MissingEvidence,
    Modified,
    UserData,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Removal {
    Remove { expected_digest: String },
    Keep(KeepReason),
}

#[derive(Default)]
pub struct References {
    /// 配置或安装清单中解析出的当前引用，按文件逻辑路径记录。
    pub files: BTreeMap<String, BTreeSet<String>>,
    pub unresolved: bool,
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && value != "."
        && value != ".."
}

pub fn relative_path(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 1024
        && !value.starts_with('/')
        && !value.contains(['\\', ':'])
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with([' ', '.'])
                && !part.chars().any(char::is_control)
                && !part.contains(['<', '>', '"', '|', '?', '*'])
                && !matches!(
                    part.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
}

fn digest(value: &str) -> bool {
    value
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn user_data(path: &str) -> bool {
    path.split('/').any(|part| {
        let part = part.to_ascii_lowercase();
        part.ends_with(".userdb")
            || part.ends_with(".userdb.txt")
            || part.ends_with(".userdb.kct")
            || part.ends_with(".custom.yaml")
            || part == "installation.yaml"
            || part == "custom_phrase.txt"
            || part == "sync"
            || part == "build"
    })
}

fn visit_dependencies<'a>(
    id: &'a str,
    resources: &'a BTreeMap<String, Resource>,
    visiting: &mut BTreeSet<&'a str>,
    complete: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    if complete.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err(format!("资源依赖形成循环：{id}"));
    }
    for dependency in &resources[id].dependencies {
        visit_dependencies(dependency, resources, visiting, complete)?;
    }
    visiting.remove(id);
    complete.insert(id);
    Ok(())
}

impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || !identifier(&self.target)
            || self.resources.len() > 512
            || self.files.len() > 16384
        {
            return Err("资源清单版本或目标标识无效".into());
        }
        for (id, resource) in &self.resources {
            let local_dictionary = resource.kind == ResourceKind::Dictionary
                && resource.source_url == "local:dictionary";
            let local_fixture = self.target == "synthetic"
                && matches!(resource.kind, ResourceKind::Script | ResourceKind::Model)
                && resource.source_url == "local:extension-fixture";
            let authority = resource
                .source_url
                .strip_prefix("https://")
                .and_then(|source| source.split('/').next())
                .unwrap_or_default();
            if !identifier(id)
                || (!local_dictionary && !local_fixture && authority.is_empty())
                || authority.contains(['@', '?', '#'])
                || resource.source_url.contains(['?', '#'])
                || resource
                    .source_url
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace())
                || resource.revision.is_empty()
                || resource.revision.chars().any(char::is_control)
                || matches!(
                    resource.revision.to_ascii_lowercase().as_str(),
                    "latest" | "head" | "main" | "master"
                )
                || !digest(&resource.digest)
                || resource.license.trim().is_empty()
                || !identifier(&resource.transaction)
                || resource
                    .provides
                    .iter()
                    .chain(&resource.related_schemes)
                    .any(|name| !identifier(name))
                || resource
                    .dependencies
                    .iter()
                    .any(|dep| dep == id || !self.resources.contains_key(dep))
            {
                return Err(format!("资源来源、版本或依赖证据无效：{id}"));
            }
        }
        let mut complete = BTreeSet::new();
        for id in self.resources.keys() {
            visit_dependencies(id, &self.resources, &mut BTreeSet::new(), &mut complete)?;
        }
        let mut folded_paths = BTreeSet::new();
        for (path, file) in &self.files {
            if !relative_path(path)
                || !folded_paths.insert(path.to_lowercase())
                || file
                    .owners
                    .iter()
                    .any(|owner| !self.resources.contains_key(owner))
                || file
                    .original_digest
                    .as_deref()
                    .is_some_and(|value| !digest(value))
                || file
                    .installed_digest
                    .as_deref()
                    .is_some_and(|value| !digest(value))
                || file
                    .backup
                    .as_deref()
                    .is_some_and(|path| !relative_path(path))
                || file.created_by_tool && file.original_digest.is_some()
                || file.original_digest.is_some()
                    && !file.externally_managed
                    && file.backup.is_none()
            {
                return Err(format!("文件归属或备份证据无效：{path}"));
            }
        }
        for path in &folded_paths {
            let mut parent = path.as_str();
            while let Some((prefix, _)) = parent.rsplit_once('/') {
                if folded_paths.contains(prefix) {
                    return Err("文件与目录路径冲突".into());
                }
                parent = prefix;
            }
        }
        for patch in &self.patches {
            if !self.resources.contains_key(&patch.owner)
                || !relative_path(&patch.file)
                || patch.config_path.is_empty()
                || patch
                    .config_path
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
                || patch.config_path.chars().any(char::is_control)
            {
                return Err("补丁归属或配置路径无效".into());
            }
        }
        Ok(())
    }

    /// observed 的摘要由执行层对普通文件读取。符号链接和目录应由调用方拒绝并不给摘要。
    pub fn removal_plan(
        &self,
        selected: &BTreeSet<String>,
        observed: &BTreeMap<String, String>,
        references: &References,
    ) -> Result<BTreeMap<String, Removal>, String> {
        self.validate()?;
        if selected.is_empty() || selected.iter().any(|id| !self.resources.contains_key(id)) {
            return Err("请选择已登记资源".into());
        }
        let mut result = BTreeMap::new();
        for (path, file) in &self.files {
            if !file.owners.is_empty() && file.owners.is_disjoint(selected) {
                continue;
            }
            let reason = if user_data(path) {
                Some(KeepReason::UserData)
            } else if file.externally_managed {
                Some(KeepReason::ExternalManagement)
            } else if file.owners.is_empty() {
                Some(KeepReason::UnknownOwnership)
            } else if !file.created_by_tool || file.original_digest.is_some() {
                Some(KeepReason::PreExisting)
            } else if !file.owners.is_subset(selected) {
                Some(KeepReason::SharedOwner)
            } else if references.unresolved {
                Some(KeepReason::UnresolvedReferences)
            } else if references
                .files
                .get(path)
                .is_some_and(|owners| !owners.is_empty())
                || self.resources.iter().any(|(id, resource)| {
                    !selected.contains(id) && !resource.dependencies.is_disjoint(&file.owners)
                })
            {
                Some(KeepReason::Referenced)
            } else {
                None
            };
            let disposition = match reason {
                Some(reason) => Removal::Keep(reason),
                None => match (&file.installed_digest, observed.get(path)) {
                    (Some(expected), Some(actual)) if expected == actual => Removal::Remove {
                        expected_digest: expected.clone(),
                    },
                    (Some(_), Some(_)) => Removal::Keep(KeepReason::Modified),
                    _ => Removal::Keep(KeepReason::MissingEvidence),
                },
            };
            result.insert(path.clone(), disposition);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hash() -> String {
        format!("sha256:{}", "a".repeat(64))
    }
    fn manifest() -> Manifest {
        let resource = Resource {
            kind: ResourceKind::Script,
            source_url: "https://example.org/resources".into(),
            revision: "v1.0".into(),
            digest: hash(),
            license: "MIT".into(),
            provides: BTreeSet::new(),
            dependencies: BTreeSet::new(),
            related_schemes: BTreeSet::new(),
            transaction: "install-1".into(),
        };
        let file = OwnedFile {
            owners: BTreeSet::from(["a".into()]),
            original_digest: None,
            installed_digest: Some(hash()),
            created_by_tool: true,
            externally_managed: false,
            backup: None,
        };
        Manifest {
            version: 1,
            target: "sample".into(),
            resources: BTreeMap::from([("a".into(), resource.clone()), ("b".into(), resource)]),
            files: BTreeMap::from([("lua/sample.lua".into(), file)]),
            patches: Vec::new(),
        }
    }
    #[test]
    fn shared_and_unknown_ownership_roundtrip_without_claiming_removal() {
        let mut manifest = manifest();
        manifest
            .files
            .get_mut("lua/sample.lua")
            .unwrap()
            .owners
            .insert("b".into());
        let mut unknown = manifest.files["lua/sample.lua"].clone();
        unknown.owners.clear();
        unknown.created_by_tool = false;
        manifest.files.insert("opencc/local.json".into(), unknown);
        let encoded = serde_json::to_vec(&manifest).unwrap();
        let decoded: Manifest = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, manifest);
        let plan = decoded
            .removal_plan(
                &BTreeSet::from(["a".into()]),
                &BTreeMap::from([("lua/sample.lua".into(), hash())]),
                &References::default(),
            )
            .unwrap();
        assert_eq!(
            plan["lua/sample.lua"],
            Removal::Keep(KeepReason::SharedOwner)
        );
        assert_eq!(
            plan["opencc/local.json"],
            Removal::Keep(KeepReason::UnknownOwnership)
        );
    }
    #[test]
    fn only_unreferenced_unchanged_tool_created_file_is_removable() {
        let mut manifest = manifest();
        let selected = BTreeSet::from(["a".into()]);
        let observed = BTreeMap::from([("lua/sample.lua".into(), hash())]);
        assert!(matches!(
            manifest
                .removal_plan(&selected, &observed, &References::default())
                .unwrap()["lua/sample.lua"],
            Removal::Remove { .. }
        ));
        let references = References {
            unresolved: true,
            ..References::default()
        };
        assert_eq!(
            manifest
                .removal_plan(&selected, &observed, &references)
                .unwrap()["lua/sample.lua"],
            Removal::Keep(KeepReason::UnresolvedReferences)
        );
        let changed = BTreeMap::from([(
            "lua/sample.lua".into(),
            format!("sha256:{}", "b".repeat(64)),
        )]);
        assert_eq!(
            manifest
                .removal_plan(&selected, &changed, &References::default())
                .unwrap()["lua/sample.lua"],
            Removal::Keep(KeepReason::Modified)
        );
        let file = manifest.files.remove("lua/sample.lua").unwrap();
        manifest.files.insert("private.userdb/LOG".into(), file);
        assert_eq!(
            manifest
                .removal_plan(&selected, &observed, &References::default())
                .unwrap()["private.userdb/LOG"],
            Removal::Keep(KeepReason::UserData)
        );
    }
    #[test]
    fn rejects_unsafe_paths_and_missing_provenance() {
        for path in [
            "../x",
            "a/../b",
            "/root",
            "C:/x",
            "a\\b",
            "a//b",
            "CON.txt",
            "opencc/a.",
        ] {
            assert!(!relative_path(path), "{path}");
        }
        assert!(relative_path("opencc/custom.json"));
        let mut manifest = manifest();
        manifest.resources.get_mut("a").unwrap().revision = "HEAD".into();
        assert!(manifest.validate().is_err());
        manifest.resources.get_mut("a").unwrap().revision = "v1".into();
        manifest
            .resources
            .get_mut("a")
            .unwrap()
            .dependencies
            .insert("unknown".into());
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn rejects_dependency_cycles_and_cross_platform_path_aliases() {
        let mut record = manifest();
        record
            .resources
            .get_mut("a")
            .unwrap()
            .dependencies
            .insert("b".into());
        record
            .resources
            .get_mut("b")
            .unwrap()
            .dependencies
            .insert("a".into());
        assert!(record.validate().is_err());
        record.resources.get_mut("b").unwrap().dependencies.clear();
        assert!(record.validate().is_ok());
        record.files.insert(
            "Lua/SAMPLE.lua".into(),
            record.files["lua/sample.lua"].clone(),
        );
        assert!(record.validate().is_err());
        record.files.remove("Lua/SAMPLE.lua");
        record
            .files
            .insert("lua".into(), record.files["lua/sample.lua"].clone());
        assert!(record.validate().is_err());
    }
}
