//! 配置源的快照及带恢复日志的文件事务。
mod resource;
pub use resource::{ResourceRestore, ResourceUpdate};

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, StoreError>;
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Format(serde_json::Error),
    UnsafePath,
    Conflict(String),
    PendingRecovery,
    InvalidSnapshot,
    Busy,
}
impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        Self::Format(e)
    }
}
impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict(file) => write!(f, "发现外部修改：{file}。请检查新的补丁预览后重试。"),
            Self::PendingRecovery => f.write_str("存在未完成的写入，请先恢复该目标。"),
            Self::InvalidSnapshot => f.write_str("备份缺失、损坏或未覆盖所选配置。"),
            Self::Busy => f.write_str("该配置目录正在处理其他操作。"),
            Self::UnsafePath => f.write_str("配置包含不受支持的文件位置或链接。"),
            Self::Format(_) => f.write_str("无法读取保存的配置事务记录。"),
            Self::Io(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                f.write_str("配置目录或备份目录不可访问。")
            }
            Self::Io(error) if error.kind() == io::ErrorKind::StorageFull => {
                f.write_str("备份或配置目录空间不足。")
            }
            Self::Io(_) => f.write_str("无法读写配置或备份。请核对目录和可用空间。"),
        }
    }
}
impl std::error::Error for StoreError {}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    pub version: u32,
    pub id: String,
    pub kind: String,
    pub files: BTreeMap<String, Option<Vec<u8>>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotVersion {
    pub id: String,
    pub kind: String,
    pub file_count: usize,
    pub initial: bool,
}

impl SnapshotVersion {
    fn from_snapshot(snapshot: Snapshot, initial: bool) -> Self {
        Self {
            id: snapshot.id,
            kind: snapshot.kind,
            file_count: snapshot.files.len(),
            initial,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub file: String,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}
#[derive(Serialize, Deserialize)]
struct Journal {
    baseline: Snapshot,
    version: u32,
    changes: Vec<Change>,
    previous_expected: BTreeMap<String, Option<Vec<u8>>>,
    #[serde(default)]
    resources: Option<resource::ResourceJournal>,
}

static ROOTS: OnceLock<Mutex<BTreeSet<PathBuf>>> = OnceLock::new();
struct RootGuard(PathBuf);
impl Drop for RootGuard {
    fn drop(&mut self) {
        if let Ok(mut roots) = ROOTS.get_or_init(Default::default).lock() {
            roots.remove(&self.0);
        }
    }
}
/// 生命周期内持有目录锁。跨进程调用者须为同一规范根目录使用同一状态目录。
/// 元数据 CRC 仅用于意外损坏检测，调用者须把状态目录保存在可信位置。
pub struct Store {
    root: PathBuf,
    state: PathBuf,
    _lock: File,
    _root_guard: RootGuard,
}

pub fn valid_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    !name.is_empty()
        && !name.contains(['/', '\\', ':', '*', '?', '<', '>', '|', '"'])
        && !name.chars().any(char::is_control)
        && !name.starts_with('.')
        && (name.ends_with(".yaml") || name.ends_with(".conf"))
        && !matches!(lower.as_str(), "user.yaml" | "installation.yaml")
        && !lower.ends_with(".user.yaml")
        && ![
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ]
        .contains(
            &name
                .split('.')
                .next()
                .unwrap_or_default()
                .to_uppercase()
                .as_str(),
        )
}
fn ordinary(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() || !m.is_file() => Err(StoreError::UnsafePath),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_STATE_BYTES: usize = 160 * 1024 * 1024;
fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
fn remove_durable(path: &Path) -> Result<()> {
    fs::remove_file(path)?;
    sync_directory(path.parent().ok_or(StoreError::UnsafePath)?)
}
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    ordinary(path)?;
    if let Ok(meta) = fs::metadata(path)
        && meta.len() > MAX_STATE_BYTES as u64
    {
        return Err(StoreError::InvalidSnapshot);
    }
    match fs::read(path) {
        Ok(v) if v.len() <= MAX_STATE_BYTES => Ok(Some(v)),
        Ok(_) => Err(StoreError::InvalidSnapshot),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    ordinary(path)?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(StoreError::UnsafePath)?)?;
    if let Ok(meta) = fs::metadata(path) {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| StoreError::Io(e.error))?;
    #[cfg(unix)]
    File::open(path.parent().ok_or(StoreError::UnsafePath)?)?.sync_all()?;
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    data: String,
    crc32: u32,
}
fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let data = serde_json::to_string(value)?;
    let crc32 = crc32fast::hash(data.as_bytes());
    let bytes = serde_json::to_vec(&Envelope { data, crc32 })?;
    if bytes.len() > MAX_STATE_BYTES {
        return Err(StoreError::InvalidSnapshot);
    }
    atomic(path, &bytes)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let env: Envelope = serde_json::from_slice(bytes)?;
    if crc32fast::hash(env.data.as_bytes()) != env.crc32 {
        return Err(StoreError::InvalidSnapshot);
    }
    Ok(serde_json::from_str(&env.data)?)
}
fn id() -> String {
    format!(
        "{}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    )
}
impl Store {
    pub fn open(root: impl AsRef<Path>, state: impl AsRef<Path>) -> Result<Self> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(StoreError::UnsafePath);
        }
        let guard = {
            let mut roots = ROOTS
                .get_or_init(Default::default)
                .lock()
                .map_err(|_| StoreError::Busy)?;
            if !roots.insert(root.clone()) {
                return Err(StoreError::Busy);
            }
            RootGuard(root.clone())
        };
        if fs::symlink_metadata(state.as_ref()).is_ok_and(|m| m.is_symlink()) {
            return Err(StoreError::UnsafePath);
        }
        let state_absolute = if state.as_ref().is_absolute() {
            state.as_ref().to_path_buf()
        } else {
            std::env::current_dir()?.join(state.as_ref())
        };
        let mut ancestor = state_absolute.as_path();
        while !ancestor.exists() {
            ancestor = ancestor.parent().ok_or(StoreError::UnsafePath)?;
        }
        let existing_ancestor = fs::canonicalize(ancestor)?;
        if existing_ancestor.starts_with(&root) {
            return Err(StoreError::UnsafePath);
        }
        fs::create_dir_all(state.as_ref())?;
        let state = fs::canonicalize(state)?;
        if state.starts_with(&root) || root.starts_with(&state) {
            return Err(StoreError::UnsafePath);
        }
        let lock_path = state.join("lock");
        ordinary(&lock_path)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.try_lock().map_err(|_| StoreError::Busy)?;
        let identity = state.join("root.json");
        if let Some(bytes) = read_optional(&identity)? {
            let previous: PathBuf = decode(&bytes)?;
            if previous != root {
                return Err(StoreError::InvalidSnapshot);
            }
        } else {
            save(&identity, &root)?;
        }
        Ok(Self {
            root,
            state,
            _lock: lock,
            _root_guard: guard,
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn read(&self, names: &[String]) -> Result<Snapshot> {
        let mut files = BTreeMap::new();
        let mut folded = BTreeSet::new();
        let mut total = 0usize;
        if names.len() > 512 {
            return Err(StoreError::InvalidSnapshot);
        }
        for name in names {
            if !valid_filename(name) || !folded.insert(name.to_lowercase()) {
                return Err(StoreError::UnsafePath);
            }
            let content = read_optional(&self.root.join(name))?;
            total += content.as_ref().map_or(0, Vec::len);
            if total > MAX_FILE_BYTES {
                return Err(StoreError::InvalidSnapshot);
            }
            files.insert(name.clone(), content);
        }
        Ok(Snapshot {
            version: 1,
            id: id(),
            kind: "read".into(),
            files,
        })
    }
    pub fn snapshot(&self, names: &[String], kind: &str) -> Result<Snapshot> {
        if self.state.join("journal.json").exists() {
            return Err(StoreError::PendingRecovery);
        }
        let mut snapshot = self.read(names)?;
        for (name, content) in &snapshot.files {
            if read_optional(&self.root.join(name))? != *content {
                return Err(StoreError::Conflict(name.clone()));
            }
        }
        snapshot.kind = kind.into();
        save(&self.state.join(format!("{}.json", snapshot.id)), &snapshot)?;
        Ok(snapshot)
    }
    pub fn load_snapshot(&self, version: &str) -> Result<Snapshot> {
        if version.is_empty() || !version.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
            return Err(StoreError::InvalidSnapshot);
        }
        let bytes = read_optional(&self.state.join(format!("{version}.json")))?
            .ok_or(StoreError::InvalidSnapshot)?;
        let s: Snapshot = decode(&bytes)?;
        if s.version != 1 || s.id != version || s.files.keys().any(|n| !valid_filename(n)) {
            return Err(StoreError::InvalidSnapshot);
        }
        Ok(s)
    }
    pub fn initial(&self) -> Result<Option<Snapshot>> {
        let Some(bytes) = read_optional(&self.state.join("initial.json"))? else {
            return Ok(None);
        };
        let s: Snapshot = decode(&bytes)?;
        if s.version != 1 || s.files.keys().any(|n| !valid_filename(n)) {
            return Err(StoreError::InvalidSnapshot);
        }
        Ok(Some(s))
    }
    /// 核验并列出版本信息，仅在选定恢复版本时保留文件内容。
    pub fn versions(&self) -> Result<Vec<SnapshotVersion>> {
        if self.state.join("journal.json").exists() {
            return Err(StoreError::PendingRecovery);
        }
        let initial = self.initial()?;
        let mut versions = Vec::new();
        for entry in fs::read_dir(&self.state)? {
            let entry = entry?;
            let filename = entry.file_name();
            let Some(name) = filename.to_str() else {
                continue;
            };
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
                continue;
            }
            let snapshot = self.load_snapshot(id)?;
            if let Some(initial) = initial.as_ref().filter(|initial| initial.id == id) {
                if initial != &snapshot {
                    return Err(StoreError::InvalidSnapshot);
                }
            } else {
                versions.push(SnapshotVersion::from_snapshot(snapshot, false));
            }
        }
        if let Some(initial) = initial {
            if initial.id.is_empty() || !initial.id.bytes().all(|c| c.is_ascii_digit() || c == b'-')
            {
                return Err(StoreError::InvalidSnapshot);
            }
            versions.push(SnapshotVersion::from_snapshot(initial, true));
        }
        versions.sort_by_cached_key(|snapshot| {
            let (time, process) = snapshot.id.split_once('-').unwrap_or(("", ""));
            (
                time.parse::<u128>().unwrap_or_default(),
                process.parse::<u32>().unwrap_or_default(),
            )
        });
        versions.reverse();
        Ok(versions)
    }

    pub fn last_expected(&self) -> Result<BTreeMap<String, Option<Vec<u8>>>> {
        if self.state.join("journal.json").exists() {
            return Err(StoreError::PendingRecovery);
        }
        if let Some(bytes) = read_optional(&self.state.join("latest.json"))? {
            let snapshot: Snapshot = decode(&bytes)?;
            if snapshot.version != 1 || snapshot.files.keys().any(|n| !valid_filename(n)) {
                return Err(StoreError::InvalidSnapshot);
            }
            return Ok(snapshot.files);
        }
        Ok(self.initial()?.map(|s| s.files).unwrap_or_default())
    }
    pub fn apply(&self, changes: &[Change]) -> Result<Snapshot> {
        self.apply_until(changes, None)
    }
    fn apply_until(&self, changes: &[Change], stop: Option<usize>) -> Result<Snapshot> {
        self.apply_transaction(changes, None, stop, save)
    }
    #[cfg(test)]
    fn apply_with_backup(
        &self,
        changes: &[Change],
        stop: Option<usize>,
        backup: impl FnOnce(&Path, &Snapshot) -> Result<()>,
    ) -> Result<Snapshot> {
        self.apply_transaction(changes, None, stop, backup)
    }
    fn apply_transaction(
        &self,
        changes: &[Change],
        resources: Option<resource::ResourceJournal>,
        stop: Option<usize>,
        backup: impl FnOnce(&Path, &Snapshot) -> Result<()>,
    ) -> Result<Snapshot> {
        if self.state.join("journal.json").exists() {
            return Err(StoreError::PendingRecovery);
        }
        if changes
            .iter()
            .filter_map(|c| c.after.as_ref())
            .map(Vec::len)
            .sum::<usize>()
            > MAX_FILE_BYTES
        {
            return Err(StoreError::InvalidSnapshot);
        }
        let names: Vec<_> = changes.iter().map(|c| c.file.clone()).collect();
        let mut before = self.read(&names)?;
        for change in changes {
            if before.files.get(&change.file) != Some(&change.before) {
                return Err(StoreError::Conflict(change.file.clone()));
            }
        }
        let config_changed = changes.iter().any(|c| c.before != c.after);
        if !config_changed && resources.is_none() {
            return Ok(before);
        }
        let initial = self.initial()?;
        if let Some(initial) = &initial
            && names.iter().any(|n| !initial.files.contains_key(n))
        {
            return Err(StoreError::InvalidSnapshot);
        }
        if config_changed {
            before.kind = "before-change".into();
            backup(&self.state.join(format!("{}.json", before.id)), &before)?;
            if initial.is_none() {
                save(&self.state.join("initial.json"), &before)?;
            }
        }
        let changes: Vec<_> = changes
            .iter()
            .filter(|c| c.before != c.after)
            .cloned()
            .collect();
        let previous_expected = self.last_expected()?;
        save(
            &self.state.join("journal.json"),
            &Journal {
                previous_expected: previous_expected.clone(),
                baseline: before.clone(),
                version: 1,
                changes: changes.clone(),
                resources: resources.clone(),
            },
        )?;
        if let Some(resources) = &resources {
            resources.write_files(self, stop)?;
        }
        let mut expected = before.files.clone();
        for (index, c) in changes.iter().enumerate() {
            for (name, content) in &expected {
                if read_optional(&self.root.join(name))? != *content {
                    return Err(StoreError::Conflict(name.clone()));
                }
            }
            if resources.is_none() && stop == Some(index) {
                return Err(StoreError::PendingRecovery);
            }
            if read_optional(&self.root.join(&c.file))? != c.before {
                return Err(StoreError::Conflict(c.file.clone()));
            }
            self.write(&c.file, c.after.as_deref())?;
            expected.insert(c.file.clone(), c.after.clone());
        }
        if let Some(resources) = &resources {
            for (name, content) in &expected {
                if read_optional(&self.root.join(name))? != *content {
                    return Err(StoreError::Conflict(name.clone()));
                }
            }
            resources.commit(self)?;
        }
        if config_changed {
            let mut latest_files = previous_expected;
            latest_files.extend(expected);
            let latest = Snapshot {
                version: 1,
                id: id(),
                kind: "applied".into(),
                files: latest_files,
            };
            save(&self.state.join("latest.json"), &latest)?;
        }
        remove_durable(&self.state.join("journal.json"))?;
        Ok(before)
    }
    fn write(&self, name: &str, value: Option<&[u8]>) -> Result<()> {
        if !valid_filename(name) {
            return Err(StoreError::UnsafePath);
        }
        let path = self.root.join(name);
        ordinary(&path)?;
        match value {
            Some(bytes) => atomic(&path, bytes),
            None => {
                if path.exists() {
                    remove_durable(&path)?;
                }
                Ok(())
            }
        }
    }
    pub fn recover(&self) -> Result<()> {
        let path = self.state.join("journal.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(());
        };
        let journal: Journal = decode(&bytes)?;
        if journal.version != 1 || journal.changes.iter().any(|c| !valid_filename(&c.file)) {
            return Err(StoreError::InvalidSnapshot);
        }
        if let Some(resources) = &journal.resources {
            resources.check_recovery(self)?;
        }
        for c in &journal.changes {
            let current = read_optional(&self.root.join(&c.file))?;
            if current != c.before && current != c.after {
                return Err(StoreError::Conflict(c.file.clone()));
            }
        }
        for c in journal.changes.iter().rev() {
            let current = read_optional(&self.root.join(&c.file))?;
            if current == c.before {
                continue;
            }
            if current != c.after {
                return Err(StoreError::Conflict(c.file.clone()));
            }
            self.write(&c.file, c.before.as_deref())?;
        }
        if let Some(resources) = &journal.resources {
            resources.recover(self)?;
        }
        if !journal.changes.is_empty() {
            let mut files = journal.previous_expected;
            files.extend(journal.baseline.files);
            let restored = Snapshot {
                version: 1,
                id: id(),
                kind: "recovered".into(),
                files,
            };
            save(&self.state.join("latest.json"), &restored)?;
        }
        remove_durable(&path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        let store = Store::open(&root, temp.path().join("state")).unwrap();
        (temp, store)
    }
    fn change(name: &str, before: Option<&[u8]>, after: Option<&[u8]>) -> Change {
        Change {
            file: name.into(),
            before: before.map(Vec::from),
            after: after.map(Vec::from),
        }
    }
    #[test]
    fn history_deduplicates_initial_and_reports_damaged_versions() {
        let (_temp, store) = setup();
        let names = vec!["a.custom.yaml".to_owned()];
        assert!(store.versions().unwrap().is_empty());
        let initial = store
            .apply(&[change("a.custom.yaml", None, Some(b"patch: {}\n"))])
            .unwrap();
        let backup = store.snapshot(&names, "manual").unwrap();
        fs::write(store.state.join("unrelated.json"), b"ignore").unwrap();
        fs::write(store.state.join("temp.json.tmp"), b"ignore").unwrap();
        let history = store.versions().unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0], SnapshotVersion::from_snapshot(backup, false));
        assert_eq!(history[1], SnapshotVersion::from_snapshot(initial, true));
        fs::write(store.state.join("123-1.json"), b"damaged").unwrap();
        assert!(store.versions().is_err());
        fs::remove_file(store.state.join("123-1.json")).unwrap();
        fs::write(store.state.join("journal.json"), b"pending").unwrap();
        assert!(matches!(store.versions(), Err(StoreError::PendingRecovery)));
    }

    #[test]
    fn missing_baseline_and_original_bytes_are_preserved() {
        let (_t, s) = setup();
        let changes = [change(
            "a.custom.yaml",
            None,
            Some(b"# comment\r\npatch: {}\r\n"),
        )];
        let snapshot = s.apply(&changes).unwrap();
        assert_eq!(snapshot.files["a.custom.yaml"], None);
        assert_eq!(s.initial().unwrap().unwrap().files, snapshot.files);
        assert_eq!(s.load_snapshot(&snapshot.id).unwrap(), snapshot);
        s.apply(&[change(
            "a.custom.yaml",
            changes[0].after.as_deref(),
            Some(b"second"),
        )])
        .unwrap();
        assert_eq!(s.initial().unwrap().unwrap().files["a.custom.yaml"], None);
    }
    #[test]
    fn partial_transaction_recovers_after_reopen() {
        let (temp, s) = setup();
        fs::write(s.root.join("a.yaml"), b"old").unwrap();
        let changes = [
            change("a.yaml", Some(b"old"), Some(b"new")),
            change("b.yaml", None, Some(b"new")),
        ];
        assert!(s.apply_until(&changes, Some(1)).is_err());
        let root = s.root.clone();
        drop(s);
        let s = Store::open(root, temp.path().join("state")).unwrap();
        assert!(matches!(
            s.apply(&changes),
            Err(StoreError::PendingRecovery)
        ));
        s.recover().unwrap();
        s.recover().unwrap();
        assert_eq!(fs::read(s.root.join("a.yaml")).unwrap(), b"old");
        assert!(!s.root.join("b.yaml").exists());
    }
    #[test]
    fn external_changes_block_apply_and_recovery() {
        let (_t, s) = setup();
        fs::write(s.root.join("a.yaml"), b"external").unwrap();
        assert!(matches!(
            s.apply(&[change("a.yaml", Some(b"old"), Some(b"new"))]),
            Err(StoreError::Conflict(_))
        ));
        let changes = [
            change("a.yaml", Some(b"external"), Some(b"new")),
            change("b.yaml", None, Some(b"new")),
        ];
        assert!(s.apply_until(&changes, Some(1)).is_err());
        fs::write(s.root.join("a.yaml"), b"later").unwrap();
        assert!(matches!(s.recover(), Err(StoreError::Conflict(_))));
        assert_eq!(fs::read(s.root.join("a.yaml")).unwrap(), b"later");
    }
    #[test]
    fn backup_failure_does_not_write_source() {
        let (_t, s) = setup();
        fs::create_dir(s.state.join("initial.json")).unwrap();
        assert!(s.apply(&[change("a.yaml", None, Some(b"new"))]).is_err());
        assert!(!s.root.join("a.yaml").exists());
    }
    #[test]
    fn full_backup_storage_stops_before_any_source_write() {
        let (_temp, store) = setup();
        fs::write(store.root.join("example.custom.yaml"), b"original").unwrap();
        let result = store.apply_with_backup(
            &[change(
                "example.custom.yaml",
                Some(b"original"),
                Some(b"modified"),
            )],
            None,
            |_, _| Err(io::Error::from(io::ErrorKind::StorageFull).into()),
        );
        assert!(
            matches!(result, Err(StoreError::Io(error)) if error.kind() == io::ErrorKind::StorageFull)
        );
        assert_eq!(
            fs::read(store.root.join("example.custom.yaml")).unwrap(),
            b"original"
        );
        assert!(!store.state.join("journal.json").exists());
    }

    #[test]
    fn resumes_after_a_recovery_step_was_already_performed() {
        let (temp, store) = setup();
        let changes = [
            change("a.yaml", None, Some(b"created")),
            change("b.yaml", None, Some(b"created")),
            change("c.yaml", None, Some(b"pending")),
        ];
        assert!(store.apply_until(&changes, Some(2)).is_err());
        // 模拟补偿恢复已撤销 b.yaml 后在同步日志前中断。
        store.write("b.yaml", None).unwrap();
        let root = store.root.clone();
        drop(store);
        let reopened = Store::open(root, temp.path().join("state")).unwrap();
        reopened.recover().unwrap();
        reopened.recover().unwrap();
        assert_eq!(fs::read_dir(&reopened.root).unwrap().count(), 0);
    }

    #[test]
    fn rejects_private_names_and_traversal() {
        let (_t, s) = setup();
        for name in [
            "../a.yaml",
            "build/a.yaml",
            "user.yaml",
            "installation.yaml",
            "a.user.yaml",
            "x.userdb",
            "/x.yaml",
        ] {
            assert!(s.read(&[name.into()]).is_err(), "{name}");
        }
    }
    #[test]
    fn lock_rejects_second_store() {
        let (t, _s) = setup();
        assert!(matches!(
            Store::open(t.path().join("source"), t.path().join("state")),
            Err(StoreError::Busy)
        ));
    }
    #[cfg(unix)]
    #[test]
    fn source_symlink_is_rejected() {
        let (t, s) = setup();
        let outside = t.path().join("outside");
        fs::write(&outside, b"unchanged").unwrap();
        std::os::unix::fs::symlink(&outside, s.root.join("a.yaml")).unwrap();
        assert!(s.read(&["a.yaml".into()]).is_err());
        assert_eq!(fs::read(outside).unwrap(), b"unchanged");
    }
    #[test]
    fn corrupted_snapshot_and_missing_scope_are_rejected() {
        let (_t, s) = setup();
        let snap = s.apply(&[change("a.yaml", None, Some(b"data"))]).unwrap();
        assert!(matches!(
            s.apply(&[change("b.yaml", None, Some(b"new"))]),
            Err(StoreError::InvalidSnapshot)
        ));
        let path = s.state.join(format!("{}.json", snap.id));
        let mut envelope: Envelope = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        envelope.data.push(' ');
        fs::write(path, serde_json::to_vec(&envelope).unwrap()).unwrap();
        assert!(matches!(
            s.load_snapshot(&snap.id),
            Err(StoreError::InvalidSnapshot)
        ));
    }
    #[test]
    fn same_root_different_state_is_busy_and_noop_has_no_history() {
        let (t, s) = setup();
        assert!(matches!(
            Store::open(s.root(), t.path().join("other")),
            Err(StoreError::Busy)
        ));
        s.apply(&[change("a.yaml", None, None)]).unwrap();
        assert!(s.initial().unwrap().is_none());
    }
    #[test]
    fn subsets_preserve_prior_expected_through_recovery() {
        let (_t, s) = setup();
        s.apply(&[
            change("a.yaml", None, Some(b"a1")),
            change("b.yaml", None, None),
        ])
        .unwrap();
        s.apply(&[change("b.yaml", None, Some(b"b1"))]).unwrap();
        assert_eq!(s.last_expected().unwrap()["a.yaml"], Some(b"a1".to_vec()));
        assert!(
            s.apply_until(&[change("b.yaml", Some(b"b1"), Some(b"b2"))], Some(0))
                .is_err()
        );
        s.recover().unwrap();
        let latest = s.last_expected().unwrap();
        assert_eq!(latest["a.yaml"], Some(b"a1".to_vec()));
        assert_eq!(latest["b.yaml"], Some(b"b1".to_vec()));
    }
    #[test]
    fn aliases_are_rejected_before_reading_or_writing() {
        let (_t, s) = setup();
        assert!(matches!(
            s.read(&["a.yaml".into(), "A.yaml".into()]),
            Err(StoreError::UnsafePath)
        ));
        assert!(!valid_filename("USER.yaml"));
    }
}
