//! 安全移除的只读预览。归属和文件摘要随确认后的资源事务再次核对。

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use crate::{
    config_store::{Change, ResourceUpdate, Store},
    resource_manifest::{KeepReason, References, Removal},
};

#[derive(Debug, Eq, PartialEq)]
pub struct KeptFile {
    pub path: String,
    pub reason: KeepReason,
}

pub struct RemovalPreview {
    pub update: ResourceUpdate,
    pub keeps: Vec<KeptFile>,
    pub retained_resources: BTreeSet<String>,
}

/// active_schemes 是已核对的 schema_list 引用；未知配置引用由 references.unresolved 表示。
pub fn prepare(
    store: &Store,
    selected: &BTreeSet<String>,
    references: &References,
    active_schemes: &BTreeSet<String>,
) -> Result<RemovalPreview, String> {
    let manifest = store
        .resource_manifest()
        .map_err(|error| error.to_string())?
        .ok_or("当前目标没有已登记资源")?;
    manifest.validate()?;
    if selected.is_empty()
        || selected
            .iter()
            .any(|id| !manifest.resources.contains_key(id))
    {
        return Err("请选择已登记资源，未受管文件保持原状".into());
    }
    let mut retained: BTreeSet<_> = selected
        .iter()
        .filter(|id| {
            let resource = &manifest.resources[*id];
            !resource.related_schemes.is_disjoint(active_schemes)
                || !resource.provides.is_disjoint(active_schemes)
        })
        .cloned()
        .collect();
    // 保留资源的依赖也必须保留，直到依赖关系稳定。
    loop {
        let old = retained.len();
        for (id, resource) in &manifest.resources {
            if !selected.contains(id) || retained.contains(id) {
                retained.extend(resource.dependencies.intersection(selected).cloned());
            }
        }
        if retained.len() == old {
            break;
        }
    }
    let mut observed = BTreeMap::new();
    let mut bytes = BTreeMap::new();
    for (path, file) in &manifest.files {
        if file.owners.is_disjoint(selected) {
            continue;
        }
        if let Some(content) = store
            .read_resource(path)
            .map_err(|error| error.to_string())?
        {
            observed.insert(
                path.clone(),
                format!("sha256:{:x}", Sha256::digest(&content)),
            );
            bytes.insert(path.clone(), content);
        }
    }
    let decisions = manifest.removal_plan(selected, &observed, references)?;
    for (path, decision) in &decisions {
        if let Removal::Keep(reason) = decision
            && !matches!(reason, KeepReason::SharedOwner)
        {
            retained.extend(manifest.files[path].owners.intersection(selected).cloned());
        }
    }
    loop {
        let old = retained.len();
        for (id, resource) in &manifest.resources {
            if !selected.contains(id) || retained.contains(id) {
                retained.extend(resource.dependencies.intersection(selected).cloned());
            }
        }
        if retained.len() == old {
            break;
        }
    }
    let removing: BTreeSet<_> = selected.difference(&retained).cloned().collect();
    if manifest
        .patches
        .iter()
        .any(|patch| removing.contains(&patch.owner))
    {
        return Err("待移除资源仍有受管配置引用，请先解除引用并核对个人修改".into());
    }
    let decisions = if removing.is_empty() {
        decisions
    } else {
        manifest.removal_plan(&removing, &observed, references)?
    };
    let mut after = manifest.clone();
    let mut changes = Vec::new();
    let mut keeps = Vec::new();
    for (path, decision) in decisions {
        let file = &manifest.files[&path];
        match decision {
            Removal::Remove { .. } if file.owners.is_subset(&removing) => {
                changes.push(Change {
                    file: path.clone(),
                    before: bytes.get(&path).cloned(),
                    after: None,
                });
                after.files.remove(&path);
            }
            Removal::Remove { .. } => keeps.push(KeptFile {
                path,
                reason: KeepReason::Referenced,
            }),
            Removal::Keep(reason) => {
                if reason == KeepReason::SharedOwner {
                    after
                        .files
                        .get_mut(&path)
                        .expect("清单文件存在")
                        .owners
                        .retain(|owner| !removing.contains(owner));
                }
                keeps.push(KeptFile { path, reason });
            }
        }
    }
    after.resources.retain(|id, _| !removing.contains(id));
    after.validate()?;
    Ok(RemovalPreview {
        update: ResourceUpdate {
            files: changes,
            before: Some(manifest),
            after,
        },
        keeps,
        retained_resources: retained,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_manifest::{Manifest, OwnedFile, Resource, ResourceKind};

    fn fixture() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("root")).unwrap();
        let store = Store::open(temp.path().join("root"), temp.path().join("state")).unwrap();
        let digest = format!("sha256:{:x}", Sha256::digest(b"original"));
        let resource = Resource {
            kind: ResourceKind::Script,
            source_url: "https://example.org/resources".into(),
            revision: "v1".into(),
            digest: digest.clone(),
            license: "MIT".into(),
            provides: BTreeSet::new(),
            dependencies: BTreeSet::new(),
            related_schemes: BTreeSet::new(),
            transaction: "test".into(),
        };
        let manifest = Manifest {
            version: 1,
            target: "sample".into(),
            resources: BTreeMap::from([("a".into(), resource.clone()), ("b".into(), resource)]),
            files: BTreeMap::from([(
                "lua/shared.lua".into(),
                OwnedFile {
                    owners: BTreeSet::from(["a".into(), "b".into()]),
                    original_digest: None,
                    installed_digest: Some(digest),
                    created_by_tool: true,
                    externally_managed: false,
                    backup: None,
                },
            )]),
            patches: Vec::new(),
        };
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    before: None,
                    after: manifest,
                    files: vec![Change {
                        file: "lua/shared.lua".into(),
                        before: None,
                        after: Some(b"original".to_vec()),
                    }],
                },
            )
            .unwrap();
        (temp, store)
    }

    #[test]
    fn shared_owner_is_released_while_preview_never_writes() {
        let (_temp, store) = fixture();
        let preview = prepare(
            &store,
            &BTreeSet::from(["a".into()]),
            &References::default(),
            &BTreeSet::new(),
        )
        .unwrap();
        assert!(preview.update.files.is_empty());
        assert_eq!(preview.keeps[0].reason, KeepReason::SharedOwner);
        assert_eq!(
            preview.update.after.files["lua/shared.lua"].owners,
            BTreeSet::from(["b".into()])
        );
        assert!(!preview.update.after.resources.contains_key("a"));
        assert!(
            store
                .resource_manifest()
                .unwrap()
                .unwrap()
                .resources
                .contains_key("a")
        );
        assert_eq!(
            store.read_resource("lua/shared.lua").unwrap().unwrap(),
            b"original"
        );
    }

    #[test]
    fn reverse_dependencies_and_active_schemes_retain_selected_registration() {
        let (_temp, store) = fixture();
        let before = store.resource_manifest().unwrap().unwrap();
        let mut after = before.clone();
        after
            .resources
            .get_mut("b")
            .unwrap()
            .dependencies
            .insert("a".into());
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    files: vec![],
                    before: Some(before),
                    after,
                },
            )
            .unwrap();
        let preview = prepare(
            &store,
            &BTreeSet::from(["a".into()]),
            &References::default(),
            &BTreeSet::new(),
        )
        .unwrap();
        assert!(preview.retained_resources.contains("a"));
        assert!(preview.update.after.resources.contains_key("a"));
        let before = store.resource_manifest().unwrap().unwrap();
        let mut after = before.clone();
        after
            .resources
            .get_mut("b")
            .unwrap()
            .related_schemes
            .insert("luna_pinyin".into());
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    files: vec![],
                    before: Some(before),
                    after,
                },
            )
            .unwrap();
        let preview = prepare(
            &store,
            &BTreeSet::from(["a".into(), "b".into()]),
            &References::default(),
            &BTreeSet::from(["luna_pinyin".into()]),
        )
        .unwrap();
        assert_eq!(
            preview.retained_resources,
            BTreeSet::from(["a".into(), "b".into()])
        );
        assert!(preview.update.files.is_empty());
    }

    #[test]
    fn modified_and_unknown_reference_keep_registration_and_bytes() {
        let (_temp, store) = fixture();
        let selected = BTreeSet::from(["a".into(), "b".into()]);
        let references = References {
            unresolved: true,
            ..References::default()
        };
        let preview = prepare(&store, &selected, &references, &BTreeSet::new()).unwrap();
        assert_eq!(preview.retained_resources, selected);
        assert!(preview.update.files.is_empty());
        std::fs::write(store.root().join("lua/shared.lua"), b"personal edit").unwrap();
        let preview = prepare(&store, &selected, &References::default(), &BTreeSet::new()).unwrap();
        assert_eq!(preview.keeps[0].reason, KeepReason::Modified);
        assert_eq!(preview.retained_resources, selected);
        assert!(preview.update.files.is_empty());
    }
}
