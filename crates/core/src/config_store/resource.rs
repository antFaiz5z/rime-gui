//! 与配置共用目录锁和恢复日志的静态资源事务。

use super::*;
use crate::resource_manifest::{Manifest, relative_path};

const RECEIPT_FILE: &str = "resource-removal.json";
const MANIFEST_FILE: &str = "resource-manifest.json";
const MAX_RESOURCE_BYTES: usize = 24 * 1024 * 1024;

pub struct ResourceUpdate {
    pub files: Vec<Change>,
    pub before: Option<Manifest>,
    pub after: Manifest,
}

pub struct ResourceRestore {
    pub config: Vec<Change>,
    pub update: ResourceUpdate,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemovalReceipt {
    version: u32,
    before: Manifest,
    after: Manifest,
    files: Vec<Change>,
    config: Vec<Change>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct ResourceJournal {
    files: Vec<Change>,
    before: Option<Manifest>,
    after: Manifest,
    new_folders: BTreeSet<String>,
    #[serde(default)]
    receipt: Option<RemovalReceipt>,
    #[serde(default)]
    previous_receipt: Option<Vec<u8>>,
}

fn resource_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if !relative_path(name)
        || !name.is_ascii()
        || name.split('/').any(|part| part.starts_with('.'))
        || lower.contains(".userdb")
        || lower.ends_with(".custom.yaml")
        || lower.ends_with(".recipe.yaml")
    {
        return false;
    }
    if name.starts_with("opencc/") {
        return [".json", ".ocd", ".ocd2", ".txt"]
            .iter()
            .any(|suffix| name.ends_with(suffix));
    }
    if name.starts_with("lua/") {
        return name.ends_with(".lua");
    }
    !name.contains('/')
        && (valid_filename(name)
            || lower.ends_with(".gram")
            || matches!(
                name,
                "essay.txt" | "custom_phrase.txt" | "rime.lua" | "predict.db"
            ))
}

impl Store {
    pub fn resource_manifest(&self) -> Result<Option<Manifest>> {
        if self.state.join("journal.json").exists() {
            return Err(StoreError::PendingRecovery);
        }
        self.read_resource_manifest()
    }

    fn read_resource_manifest(&self) -> Result<Option<Manifest>> {
        let parsed: Option<Manifest> = read_optional(&self.state.join(MANIFEST_FILE))?
            .as_deref()
            .map(decode)
            .transpose()?;
        if let Some(manifest) = &parsed {
            manifest
                .validate()
                .map_err(|_| StoreError::InvalidSnapshot)?;
        }
        Ok(parsed)
    }

    fn resolve_resource(&self, name: &str, create: bool) -> Result<PathBuf> {
        if !resource_name(name) {
            return Err(StoreError::UnsafePath);
        }
        let mut directory = self.root.clone();
        let mut parts = name.split('/').peekable();
        while let Some(part) = parts.next() {
            if directory.exists() {
                for entry in fs::read_dir(&directory)? {
                    let entry = entry?;
                    let actual = entry.file_name();
                    if actual != part && actual.to_string_lossy().eq_ignore_ascii_case(part) {
                        return Err(StoreError::Conflict(name.into()));
                    }
                }
            }
            let parent = directory.clone();
            directory.push(part);
            if parts.peek().is_none() {
                ordinary(&directory)?;
                return Ok(directory);
            }
            match fs::symlink_metadata(&directory) {
                Ok(metadata)
                    if !metadata.is_dir()
                        || metadata.is_symlink()
                        || !fs::canonicalize(&directory)?.starts_with(&self.root) =>
                {
                    return Err(StoreError::UnsafePath);
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if create {
                        fs::create_dir(&directory)?;
                        sync_directory(&parent)?;
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err(StoreError::UnsafePath)
    }

    pub fn read_resource(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let path = self.resolve_resource(name, false)?;
        if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_RESOURCE_BYTES as u64) {
            return Err(StoreError::InvalidSnapshot);
        }
        let bytes = read_optional(&path)?;
        if bytes
            .as_ref()
            .is_some_and(|value| value.len() > MAX_RESOURCE_BYTES)
        {
            return Err(StoreError::InvalidSnapshot);
        }
        Ok(bytes)
    }

    pub fn apply_resources(&self, config: &[Change], update: ResourceUpdate) -> Result<Snapshot> {
        self.apply_resource_transaction(config, update, None)
    }

    fn apply_resource_transaction(
        &self,
        config: &[Change],
        update: ResourceUpdate,
        stop: Option<usize>,
    ) -> Result<Snapshot> {
        if self.resource_manifest()? != update.before {
            return Err(StoreError::Conflict("资源清单".into()));
        }
        update
            .after
            .validate()
            .map_err(|_| StoreError::InvalidSnapshot)?;
        if update
            .before
            .as_ref()
            .is_some_and(|before| before.target != update.after.target)
        {
            return Err(StoreError::InvalidSnapshot);
        }
        let mut new_folders = BTreeSet::new();
        let mut paths: BTreeSet<_> = config
            .iter()
            .map(|change| change.file.to_ascii_lowercase())
            .collect();
        let mut needed = 0usize;
        for change in &update.files {
            let path = self.resolve_resource(&change.file, false)?;
            if !paths.insert(change.file.to_ascii_lowercase()) {
                return Err(StoreError::UnsafePath);
            }
            needed = needed
                .saturating_add(change.before.as_ref().map_or(0, Vec::len))
                .saturating_add(change.after.as_ref().map_or(0, Vec::len));
            if needed > MAX_RESOURCE_BYTES {
                return Err(StoreError::InvalidSnapshot);
            }
            if self.read_resource(&change.file)? != change.before {
                return Err(StoreError::Conflict(change.file.clone()));
            }
            if change.after.is_some() {
                for parent in path
                    .ancestors()
                    .skip(1)
                    .take_while(|path| *path != self.root)
                {
                    if !parent.exists() {
                        let relative = parent
                            .strip_prefix(&self.root)
                            .map_err(|_| StoreError::UnsafePath)?;
                        let name = relative
                            .iter()
                            .map(|part| part.to_str().ok_or(StoreError::UnsafePath))
                            .collect::<Result<Vec<_>>>()?
                            .join("/");
                        new_folders.insert(name);
                    }
                }
            }
        }
        let receipt = if update
            .files
            .iter()
            .any(|change| change.before.is_some() && change.after.is_none())
        {
            if update.files.iter().any(|change| change.after.is_some()) {
                return Err(StoreError::InvalidSnapshot);
            }
            Some(RemovalReceipt {
                version: 1,
                before: update.before.clone().ok_or(StoreError::InvalidSnapshot)?,
                after: update.after.clone(),
                files: update.files.clone(),
                config: config.to_vec(),
            })
        } else {
            None
        };
        let previous_receipt = if receipt.is_some() {
            read_optional(&self.state.join(RECEIPT_FILE))?
        } else {
            None
        };
        let journal = ResourceJournal {
            files: update.files,
            before: update.before,
            after: update.after,
            new_folders,
            receipt,
            previous_receipt,
        };
        self.apply_transaction(config, Some(journal), stop, save)
    }

    pub fn has_resource_restore(&self) -> bool {
        !self.state.join("journal.json").exists()
            && fs::symlink_metadata(self.state.join(RECEIPT_FILE))
                .is_ok_and(|metadata| metadata.is_file() && !metadata.is_symlink())
    }

    /// 返回最近一次完成移除的逆向计划，确认时仍由事务重新核对全部基线。
    pub fn preview_resource_restore(&self, target: &str) -> Result<ResourceRestore> {
        let current = self
            .resource_manifest()?
            .ok_or(StoreError::InvalidSnapshot)?;
        let bytes =
            read_optional(&self.state.join(RECEIPT_FILE))?.ok_or(StoreError::InvalidSnapshot)?;
        let receipt: RemovalReceipt = decode(&bytes)?;
        receipt
            .before
            .validate()
            .map_err(|_| StoreError::InvalidSnapshot)?;
        receipt
            .after
            .validate()
            .map_err(|_| StoreError::InvalidSnapshot)?;
        if receipt.version != 1
            || receipt.after != current
            || current.target != target
            || receipt.before.target != target
            || receipt.files.is_empty()
            || receipt
                .files
                .iter()
                .any(|change| change.before.is_none() || change.after.is_some())
        {
            return Err(StoreError::InvalidSnapshot);
        }
        let mut files = Vec::new();
        for change in receipt.files {
            if self.read_resource(&change.file)? != change.after {
                return Err(StoreError::Conflict(change.file));
            }
            files.push(Change {
                file: change.file,
                before: change.after,
                after: change.before,
            });
        }
        let mut config = Vec::new();
        for change in receipt.config {
            if !valid_filename(&change.file) {
                return Err(StoreError::InvalidSnapshot);
            }
            if read_optional(&self.root.join(&change.file))? != change.after {
                return Err(StoreError::Conflict(change.file));
            }
            config.push(Change {
                file: change.file,
                before: change.after,
                after: change.before,
            });
        }
        Ok(ResourceRestore {
            config,
            update: ResourceUpdate {
                files,
                before: Some(current),
                after: receipt.before,
            },
        })
    }

    fn write_resource(&self, name: &str, value: Option<&[u8]>) -> Result<()> {
        let path = self.resolve_resource(name, value.is_some())?;
        match value {
            Some(bytes) => atomic(&path, bytes),
            None if path.exists() => remove_durable(&path),
            None => Ok(()),
        }
    }
}

impl ResourceJournal {
    pub(super) fn write_files(&self, store: &Store, stop: Option<usize>) -> Result<()> {
        for (index, change) in self.files.iter().enumerate() {
            if stop == Some(index) {
                return Err(StoreError::PendingRecovery);
            }
            if store.read_resource(&change.file)? != change.before {
                return Err(StoreError::Conflict(change.file.clone()));
            }
            if change.before != change.after {
                store.write_resource(&change.file, change.after.as_deref())?;
            }
        }
        Ok(())
    }

    pub(super) fn commit(&self, store: &Store) -> Result<()> {
        for change in &self.files {
            if store.read_resource(&change.file)? != change.after {
                return Err(StoreError::Conflict(change.file.clone()));
            }
        }
        if store.read_resource_manifest()? != self.before {
            return Err(StoreError::Conflict("资源清单".into()));
        }
        save(&store.state.join(MANIFEST_FILE), &self.after)?;
        if let Some(receipt) = &self.receipt {
            save(&store.state.join(RECEIPT_FILE), receipt)?;
        }
        Ok(())
    }

    pub(super) fn check_recovery(&self, store: &Store) -> Result<()> {
        let manifest = store.read_resource_manifest()?;
        if manifest != self.before && manifest.as_ref() != Some(&self.after) {
            return Err(StoreError::Conflict("资源清单".into()));
        }
        for change in &self.files {
            let current = store.read_resource(&change.file)?;
            if current != change.before && current != change.after {
                return Err(StoreError::Conflict(change.file.clone()));
            }
        }
        Ok(())
    }

    pub(super) fn recover(&self, store: &Store) -> Result<()> {
        for change in self.files.iter().rev() {
            let current = store.read_resource(&change.file)?;
            if current == change.before {
                continue;
            }
            if current != change.after {
                return Err(StoreError::Conflict(change.file.clone()));
            }
            store.write_resource(&change.file, change.before.as_deref())?;
        }
        // 仅清理本事务需要创建的空资源目录，外部新放入的文件始终保留。
        for name in self.new_folders.iter().rev() {
            if !relative_path(name)
                || !(name == "lua"
                    || name == "opencc"
                    || name.starts_with("lua/")
                    || name.starts_with("opencc/"))
            {
                return Err(StoreError::InvalidSnapshot);
            }
            let probe = if name == "lua" || name.starts_with("lua/") {
                format!("{name}/rime-gui-recovery.lua")
            } else {
                format!("{name}/rime-gui-recovery.json")
            };
            let path = store.resolve_resource(&probe, false)?;
            let folder = path.parent().ok_or(StoreError::UnsafePath)?;
            match fs::remove_dir(folder) {
                Ok(()) => sync_directory(folder.parent().ok_or(StoreError::UnsafePath)?)?,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let path = store.state.join(MANIFEST_FILE);
        let live = store.read_resource_manifest()?;
        if live != self.before && live.as_ref() != Some(&self.after) {
            return Err(StoreError::Conflict("资源清单".into()));
        }
        match &self.before {
            Some(manifest) if live != self.before => save(&path, manifest)?,
            None if live.is_some() => remove_durable(&path)?,
            _ => {}
        }
        if self.receipt.is_some() {
            let receipt_path = store.state.join(RECEIPT_FILE);
            match &self.previous_receipt {
                Some(bytes) => atomic(&receipt_path, bytes)?,
                None if receipt_path.exists() => remove_durable(&receipt_path)?,
                None => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_removal_restore_rechecks_baselines_and_cannot_replay() {
        let workspace = tempfile::tempdir().unwrap();
        let user = workspace.path().join("user");
        fs::create_dir(&user).unwrap();
        let state = workspace.path().join("state");
        let store = Store::open(&user, &state).unwrap();
        let manifest = Manifest {
            version: 1,
            target: "fixture".into(),
            resources: BTreeMap::new(),
            files: BTreeMap::new(),
            patches: Vec::new(),
        };
        let file = "example.schema.yaml";
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    files: vec![Change {
                        file: file.into(),
                        before: None,
                        after: Some(b"original".to_vec()),
                    }],
                    before: None,
                    after: manifest.clone(),
                },
            )
            .unwrap();
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    files: vec![Change {
                        file: file.into(),
                        before: Some(b"original".to_vec()),
                        after: None,
                    }],
                    before: Some(manifest.clone()),
                    after: manifest,
                },
            )
            .unwrap();
        drop(store);
        let store = Store::open(&user, &state).unwrap();
        assert!(store.has_resource_restore());
        assert!(store.preview_resource_restore("different-target").is_err());
        fs::write(user.join(file), b"external").unwrap();
        assert!(matches!(
            store.preview_resource_restore("fixture"),
            Err(StoreError::Conflict(_))
        ));
        fs::remove_file(user.join(file)).unwrap();
        let restore = store.preview_resource_restore("fixture").unwrap();
        assert!(!user.join(file).exists());
        store
            .apply_resources(&restore.config, restore.update)
            .unwrap();
        assert_eq!(fs::read(user.join(file)).unwrap(), b"original");
        assert!(store.preview_resource_restore("fixture").is_err());
        assert!(store.initial().unwrap().is_none());
        fs::write(state.join(RECEIPT_FILE), b"damaged").unwrap();
        assert!(store.preview_resource_restore("fixture").is_err());
    }

    #[test]
    fn interrupted_removal_rolls_back_without_publishing_restore_receipt() {
        let workspace = tempfile::tempdir().unwrap();
        let user = workspace.path().join("user");
        fs::create_dir(&user).unwrap();
        let state = workspace.path().join("state");
        let store = Store::open(&user, &state).unwrap();
        let manifest = Manifest {
            version: 1,
            target: "fixture".into(),
            resources: BTreeMap::new(),
            files: BTreeMap::new(),
            patches: Vec::new(),
        };
        let names = ["first.schema.yaml", "second.schema.yaml"];
        store
            .apply_resources(
                &[],
                ResourceUpdate {
                    files: names
                        .iter()
                        .map(|name| Change {
                            file: (*name).into(),
                            before: None,
                            after: Some(name.as_bytes().to_vec()),
                        })
                        .collect(),
                    before: None,
                    after: manifest.clone(),
                },
            )
            .unwrap();
        assert!(matches!(
            store.apply_resource_transaction(
                &[],
                ResourceUpdate {
                    files: names
                        .iter()
                        .map(|name| Change {
                            file: (*name).into(),
                            before: Some(name.as_bytes().to_vec()),
                            after: None
                        })
                        .collect(),
                    before: Some(manifest.clone()),
                    after: manifest.clone(),
                },
                Some(1)
            ),
            Err(StoreError::PendingRecovery)
        ));
        drop(store);
        let store = Store::open(&user, &state).unwrap();
        assert!(!store.has_resource_restore());
        store.recover().unwrap();
        for name in names {
            assert_eq!(fs::read(user.join(name)).unwrap(), name.as_bytes());
        }
        assert_eq!(store.resource_manifest().unwrap(), Some(manifest));
        assert!(!store.has_resource_restore());
    }

    #[test]
    fn wakes_after_interruption_and_preserves_external_edits() {
        let workspace = tempfile::tempdir().unwrap();
        let user = workspace.path().join("user");
        fs::create_dir(&user).unwrap();
        let state = workspace.path().join("state");
        let store = Store::open(&user, &state).unwrap();
        let update = ResourceUpdate {
            before: None,
            after: Manifest {
                version: 1,
                target: "fixture".into(),
                resources: BTreeMap::new(),
                files: BTreeMap::new(),
                patches: Vec::new(),
            },
            files: vec![
                Change {
                    file: "lua/fixture/init.lua".into(),
                    before: None,
                    after: Some(b"asset".to_vec()),
                },
                Change {
                    file: "sample.schema.yaml".into(),
                    before: None,
                    after: Some(b"scheme".to_vec()),
                },
            ],
        };
        assert!(matches!(
            store.apply_resource_transaction(&[], update, Some(1)),
            Err(StoreError::PendingRecovery)
        ));
        drop(store);

        let store = Store::open(&user, &state).unwrap();
        let staged = user.join("lua/fixture/init.lua");
        fs::write(&staged, b"external").unwrap();
        assert!(matches!(store.recover(), Err(StoreError::Conflict(_))));
        assert_eq!(fs::read(&staged).unwrap(), b"external");
        fs::write(&staged, b"asset").unwrap();
        store.recover().unwrap();
        assert!(!user.join("lua").exists());
        assert!(store.resource_manifest().unwrap().is_none());
        assert!(store.initial().unwrap().is_none());
    }
}
