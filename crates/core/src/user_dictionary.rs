//! 用户词典交换与受控访问。数据库格式和锁的处理由目标兼容后端承担。
//! 格式依据 librime 的 TableDb::format 和 UserDictManager，快照恢复遵循合并语义。

pub mod squirrel;

use std::fmt;

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub line: usize,
    pub text: String,
    pub code: String,
    pub commits: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Issue {
    pub line: usize,
    pub reason: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    entries: Vec<Entry>,
    issues: Vec<Issue>,
}

impl Preview {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    pub fn can_import(&self) -> bool {
        !self.entries.is_empty() && self.issues.is_empty()
    }

    pub fn text(&self) -> Result<Vec<u8>, Error> {
        if !self.issues.is_empty() {
            return Err(Error::InvalidInput);
        }
        let mut output = String::new();
        for entry in &self.entries {
            output.push_str(&format!(
                "{}\t{}\t{}\n",
                entry.text, entry.code, entry.commits
            ));
        }
        Ok(output.into_bytes())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidInput,
    Limit,
    UnknownCapability,
    IncompatibleVersion,
    Busy,
    BackupFailed,
    SnapshotMismatch,
    OperationFailed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput => {
                f.write_str("用户词典文本需要 UTF-8 和有效的词条、编码、整数提交次数")
            }
            Self::Limit => f.write_str("用户词典文本超过大小或行数限制"),
            Self::UnknownCapability => f.write_str("目标的兼容词典接口尚未确认"),
            Self::IncompatibleVersion => f.write_str("目标引擎与词典管理接口版本不兼容"),
            Self::Busy => f.write_str("输入法正在使用词典，请先完成安全释放"),
            Self::BackupFailed => f.write_str("未取得可读且属于当前词典的备份，操作已停止"),
            Self::SnapshotMismatch => f.write_str("快照格式或目标词典不匹配"),
            Self::OperationFailed(message) => write!(f, "词典操作失败：{message}"),
        }
    }
}

impl std::error::Error for Error {}

pub fn parse_tsv(bytes: &[u8]) -> Result<Preview, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::Limit);
    }
    let source = std::str::from_utf8(bytes).map_err(|_| Error::InvalidInput)?;
    let mut preview = Preview {
        entries: Vec::new(),
        issues: Vec::new(),
    };
    for (index, line) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        if index >= MAX_ROWS || line.len() > 64 * 1024 {
            return Err(Error::Limit);
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<_> = line.split('\t').collect();
        let commits = columns.get(2).map_or(Ok(0), |value| {
            if value.is_empty() {
                Ok(0)
            } else {
                value.parse::<i32>()
            }
        });
        if !(2..=3).contains(&columns.len())
            || columns[0].is_empty()
            || columns[1].trim().is_empty()
            || line.contains(['\0', '\r'])
            || !matches!(commits, Ok(value) if value >= 0)
        {
            preview.issues.push(Issue {
                line: index + 1,
                reason: "需要词条、编码和非负整数提交次数，最多三列",
            });
            continue;
        }
        preview.entries.push(Entry {
            line: index + 1,
            text: columns[0].into(),
            code: columns[1].trim().into(),
            commits: commits.unwrap_or_default(),
        });
    }
    Ok(preview)
}

/// 后端成功返回的会话必须持有当前词典的安全访问权限，直到会话析构。
/// open 应核对目标版本、运行实例和数据库占用，未知或不兼容时返回对应错误。
pub trait Backend {
    fn open(&mut self, dictionary: &str) -> Result<Box<dyn Session + '_>, Error>;
}

pub trait Session {
    /// 返回已完成且持久保存的可读快照内容。备份失败须返回 BackupFailed。
    fn backup(&mut self) -> Result<Vec<u8>, Error>;
    /// 使用目标引擎验证快照身份与可读性，通过后返回所属词典名称。
    fn snapshot_dictionary(&mut self, bytes: &[u8]) -> Result<String, Error>;
    fn export_text(&mut self) -> Result<Vec<u8>, Error>;
    fn import_text(&mut self, bytes: &[u8]) -> Result<usize, Error>;
    /// 调用目标的快照合并接口，保留既有学习数据，失败时报告可能部分合并。
    fn merge_snapshot(&mut self, bytes: &[u8]) -> Result<(), Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub struct ImportResult {
    pub imported: usize,
    pub backup: Vec<u8>,
}

fn dictionary_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.starts_with('.')
        || name.contains(['/', '\\', '\0', '\n', '\r', '\t', ':'])
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn verified_backup(session: &mut dyn Session, dictionary: &str) -> Result<Vec<u8>, Error> {
    let bytes = session.backup()?;
    if bytes.is_empty() || session.snapshot_dictionary(&bytes).as_deref() != Ok(dictionary) {
        return Err(Error::BackupFailed);
    }
    Ok(bytes)
}

pub fn import_text(
    backend: &mut dyn Backend,
    dictionary: &str,
    preview: &Preview,
) -> Result<ImportResult, Error> {
    dictionary_name(dictionary)?;
    if !preview.can_import() {
        return Err(Error::InvalidInput);
    }
    let text = preview.text()?;
    let mut session = backend.open(dictionary)?;
    let backup = verified_backup(session.as_mut(), dictionary)?;
    let imported = session.import_text(&text)?;
    Ok(ImportResult { imported, backup })
}

pub fn export_text(backend: &mut dyn Backend, dictionary: &str) -> Result<Preview, Error> {
    dictionary_name(dictionary)?;
    let bytes = backend.open(dictionary)?.export_text()?;
    let preview = parse_tsv(&bytes)?;
    if !preview.issues.is_empty() {
        return Err(Error::InvalidInput);
    }
    Ok(preview)
}

pub fn backup(backend: &mut dyn Backend, dictionary: &str) -> Result<Vec<u8>, Error> {
    dictionary_name(dictionary)?;
    let mut session = backend.open(dictionary)?;
    verified_backup(session.as_mut(), dictionary)
}

pub fn merge_snapshot(
    backend: &mut dyn Backend,
    dictionary: &str,
    snapshot: &[u8],
) -> Result<Vec<u8>, Error> {
    dictionary_name(dictionary)?;
    if snapshot.is_empty() || snapshot.len() > MAX_BYTES {
        return Err(Error::InvalidInput);
    }
    let mut session = backend.open(dictionary)?;
    if session.snapshot_dictionary(snapshot)?.as_str() != dictionary {
        return Err(Error::SnapshotMismatch);
    }
    let backup = verified_backup(session.as_mut(), dictionary)?;
    session.merge_snapshot(snapshot)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn chinese_text_and_commit_counts_are_distinct_from_phrase_weights() {
        let preview =
            parse_tsv("\u{feff}# export\r\n中文\tzhong wen\t3\r\n另词\tling ci\n".as_bytes())
                .unwrap();
        assert!(preview.can_import());
        let empty = parse_tsv(b"# empty dictionary\n").unwrap();
        assert!(!empty.can_import());
        assert_eq!(empty.text().unwrap(), b"");
        assert_eq!(preview.entries()[0].commits, 3);
        assert_eq!(preview.entries()[1].commits, 0);
        assert_eq!(
            parse_tsv(&preview.text().unwrap()).unwrap().entries().len(),
            2
        );
        let invalid =
            parse_tsv("词\tci\t1.5\n词\tci\t-1\n词\tci\t2147483648\n".as_bytes()).unwrap();
        assert_eq!(
            invalid
                .issues()
                .iter()
                .map(|issue| issue.line)
                .collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(invalid.text(), Err(Error::InvalidInput));
    }

    struct Fake {
        events: Rc<RefCell<Vec<&'static str>>>,
        blocked: Option<Error>,
        valid_backup: bool,
    }
    impl Backend for Fake {
        fn open(&mut self, _: &str) -> Result<Box<dyn Session + '_>, Error> {
            if let Some(error) = &self.blocked {
                return Err(error.clone());
            }
            Ok(Box::new(Fake {
                events: self.events.clone(),
                blocked: None,
                valid_backup: self.valid_backup,
            }))
        }
    }
    impl Session for Fake {
        fn backup(&mut self) -> Result<Vec<u8>, Error> {
            self.events.borrow_mut().push("backup");
            Ok(if self.valid_backup {
                b"snapshot".to_vec()
            } else {
                vec![]
            })
        }
        fn snapshot_dictionary(&mut self, bytes: &[u8]) -> Result<String, Error> {
            if bytes == b"snapshot" {
                Ok("learning".into())
            } else {
                Err(Error::SnapshotMismatch)
            }
        }
        fn export_text(&mut self) -> Result<Vec<u8>, Error> {
            Ok("词\tci\t2\n".as_bytes().to_vec())
        }
        fn import_text(&mut self, _: &[u8]) -> Result<usize, Error> {
            self.events.borrow_mut().push("import");
            Ok(1)
        }
        fn merge_snapshot(&mut self, _: &[u8]) -> Result<(), Error> {
            self.events.borrow_mut().push("merge");
            Ok(())
        }
    }

    #[test]
    fn imports_and_merges_require_access_and_readable_matching_backup() {
        let mut backend = Fake {
            events: Rc::default(),
            blocked: None,
            valid_backup: true,
        };
        let preview = parse_tsv("词\tci\t2\n".as_bytes()).unwrap();
        let result = import_text(&mut backend, "learning", &preview).unwrap();
        assert_eq!(result.imported, 1);
        assert_eq!(*backend.events.borrow(), ["backup", "import"]);
        backend.events.borrow_mut().clear();
        backend.valid_backup = false;
        assert_eq!(
            import_text(&mut backend, "learning", &preview),
            Err(Error::BackupFailed)
        );
        assert_eq!(*backend.events.borrow(), ["backup"]);
        backend.events.borrow_mut().clear();
        backend.valid_backup = true;
        merge_snapshot(&mut backend, "learning", b"snapshot").unwrap();
        assert_eq!(*backend.events.borrow(), ["backup", "merge"]);
        backend.events.borrow_mut().clear();
        assert_eq!(
            merge_snapshot(&mut backend, "other", b"snapshot"),
            Err(Error::SnapshotMismatch)
        );
        assert!(backend.events.borrow().is_empty());
        for error in [
            Error::Busy,
            Error::UnknownCapability,
            Error::IncompatibleVersion,
        ] {
            backend.blocked = Some(error.clone());
            assert_eq!(import_text(&mut backend, "learning", &preview), Err(error));
        }
        assert!(backend.events.borrow().is_empty());
    }
}
