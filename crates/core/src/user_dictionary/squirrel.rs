//! 鼠须管工具的隔离学习库。工作目录由模块独占创建，不接受真实用户目录。

use super::{Backend, Error, Session, dictionary_name, parse_tsv};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub struct IsolatedSquirrel {
    executable: PathBuf,
    workspace: tempfile::TempDir,
}

impl IsolatedSquirrel {
    /// executable 由调用方选择已验证安装实例。构造时只创建私有目录。
    pub fn new(executable: impl AsRef<Path>) -> Result<Self, Error> {
        let executable = executable
            .as_ref()
            .canonicalize()
            .map_err(|_| Error::UnknownCapability)?;
        if !executable.is_file() {
            return Err(Error::UnknownCapability);
        }
        let workspace = tempfile::tempdir().map_err(io_error)?;
        Ok(Self {
            executable,
            workspace,
        })
    }

    /// 显式创建隔离词典，空文本也会让上游初始化元数据。已存在时拒绝覆盖。
    pub fn create_dictionary(&mut self, dictionary: &str) -> Result<(), Error> {
        dictionary_name(dictionary)?;
        if self
            .workspace
            .path()
            .join(format!("{dictionary}.userdb"))
            .exists()
        {
            return Err(Error::OperationFailed("隔离词典已存在".into()));
        }
        let input = self.workspace.path().join("create.txt");
        fs::write(&input, []).map_err(io_error)?;
        let output = self.run(&["--import", dictionary, "create.txt"])?;
        count(&output, "imported")?;
        let bytes = self.export(dictionary)?;
        parse_tsv(&bytes)?;
        Ok(())
    }

    fn run(&self, args: &[&str]) -> Result<String, Error> {
        let root = self.workspace.path();
        let out = tempfile::tempfile().map_err(io_error)?;
        let err = tempfile::tempfile().map_err(io_error)?;
        let mut child = Command::new(&self.executable)
            .args(args)
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("TMPDIR", root)
            .stdin(Stdio::null())
            .stdout(out.try_clone().map_err(io_error)?)
            .stderr(err)
            .spawn()
            .map_err(io_error)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::OperationFailed(
                        "词典工具超时或执行中断，隔离目录待核查".into(),
                    ));
                }
            }
        };
        if !status.success() {
            return Err(Error::OperationFailed(
                "隔离词典工具执行失败，学习数据保留".into(),
            ));
        }
        use std::io::{Seek, SeekFrom};
        let mut out = out;
        out.seek(SeekFrom::Start(0)).map_err(io_error)?;
        let mut bytes = Vec::new();
        out.take(65537).read_to_end(&mut bytes).map_err(io_error)?;
        if bytes.len() > 65536 {
            return Err(Error::Limit);
        }
        String::from_utf8(bytes).map_err(|_| Error::InvalidInput)
    }

    fn export(&self, dictionary: &str) -> Result<Vec<u8>, Error> {
        let output = self.workspace.path().join("export.txt");
        if output.exists() {
            fs::remove_file(&output).map_err(io_error)?;
        }
        let stdout = self.run(&["--export", dictionary, "export.txt"])?;
        let expected = count(&stdout, "exported")?;
        let bytes = bounded_read(&output)?;
        let preview = parse_tsv(&bytes)?;
        if !preview.issues().is_empty() || preview.entries().len() != expected {
            return Err(Error::InvalidInput);
        }
        Ok(bytes)
    }
}

fn io_error(_: std::io::Error) -> Error {
    Error::OperationFailed("无法访问隔离词典工作文件".into())
}

fn bounded_read(path: &Path) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(io_error)?
        .take(super::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > super::MAX_BYTES {
        return Err(Error::Limit);
    }
    Ok(bytes)
}

fn count(output: &str, operation: &str) -> Result<usize, Error> {
    output
        .trim()
        .strip_prefix(&format!("{operation} "))
        .and_then(|text| text.strip_suffix(" entries."))
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| Error::OperationFailed("词典工具未返回可核对的处理数量".into()))
}

fn snapshot_name(bytes: &[u8]) -> Result<String, Error> {
    if bytes.len() > super::MAX_BYTES {
        return Err(Error::Limit);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::SnapshotMismatch)?;
    let mut name = None;
    let mut kind = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("#@/db_name\t")
            && name.replace(value).is_some()
        {
            return Err(Error::SnapshotMismatch);
        }
        if let Some(value) = line.strip_prefix("#@/db_type\t")
            && kind.replace(value).is_some()
        {
            return Err(Error::SnapshotMismatch);
        }
    }
    let name = name.ok_or(Error::SnapshotMismatch)?;
    dictionary_name(name).map_err(|_| Error::SnapshotMismatch)?;
    if kind != Some("userdb") || !text.starts_with("# Rime user dictionary\n") {
        return Err(Error::SnapshotMismatch);
    }
    Ok(name.into())
}

struct IsolatedSession<'a> {
    backend: &'a mut IsolatedSquirrel,
    dictionary: String,
}

impl Backend for IsolatedSquirrel {
    fn open(&mut self, dictionary: &str) -> Result<Box<dyn Session + '_>, Error> {
        dictionary_name(dictionary)?;
        if !self
            .workspace
            .path()
            .join(format!("{dictionary}.userdb"))
            .is_dir()
        {
            return Err(Error::UnknownCapability);
        }
        Ok(Box::new(IsolatedSession {
            backend: self,
            dictionary: dictionary.into(),
        }))
    }
}

impl Session for IsolatedSession<'_> {
    fn backup(&mut self) -> Result<Vec<u8>, Error> {
        self.backend
            .run(&["--backup", &self.dictionary])
            .map_err(|_| Error::BackupFailed)?;
        bounded_read(
            &self
                .backend
                .workspace
                .path()
                .join("sync/unknown")
                .join(format!("{}.userdb.txt", self.dictionary)),
        )
        .map_err(|_| Error::BackupFailed)
    }

    fn snapshot_dictionary(&mut self, bytes: &[u8]) -> Result<String, Error> {
        let name = snapshot_name(bytes)?;
        // 用另一独立数据库验证引擎能够恢复并重新导出该快照。
        let checker = IsolatedSquirrel::new(&self.backend.executable)?;
        fs::write(checker.workspace.path().join("verify.userdb.txt"), bytes).map_err(io_error)?;
        checker.run(&["--restore", "verify.userdb.txt"])?;
        checker.export(&name)?;
        Ok(name)
    }

    fn export_text(&mut self) -> Result<Vec<u8>, Error> {
        self.backend.export(&self.dictionary)
    }

    fn import_text(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        let preview = parse_tsv(bytes)?;
        if !preview.can_import() {
            return Err(Error::InvalidInput);
        }
        fs::write(
            self.backend.workspace.path().join("import.txt"),
            preview.text()?,
        )
        .map_err(io_error)?;
        let stdout = self
            .backend
            .run(&["--import", &self.dictionary, "import.txt"])?;
        count(&stdout, "imported")
    }

    fn merge_snapshot(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if snapshot_name(bytes)? != self.dictionary {
            return Err(Error::SnapshotMismatch);
        }
        fs::write(
            self.backend.workspace.path().join("merge.userdb.txt"),
            bytes,
        )
        .map_err(io_error)?;
        self.backend.run(&["--restore", "merge.userdb.txt"])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_tool_roundtrip_is_opt_in_and_only_uses_private_directories() {
        let Some(executable) = std::env::var_os("RIME_GUI_TEST_DICT_MANAGER") else {
            return;
        };
        let mut backend = IsolatedSquirrel::new(executable).unwrap();
        backend.create_dictionary("isolated_learning").unwrap();
        let empty = super::super::backup(&mut backend, "isolated_learning").unwrap();
        let text = parse_tsv("测试词\tce shi ci\t3\n".as_bytes()).unwrap();
        let result = super::super::import_text(&mut backend, "isolated_learning", &text).unwrap();
        assert_eq!(result.imported, 1);
        let exported = super::super::export_text(&mut backend, "isolated_learning").unwrap();
        assert_eq!(exported.entries()[0].commits, 3);
        let snapshot = super::super::backup(&mut backend, "isolated_learning").unwrap();
        let mut destination = IsolatedSquirrel::new(&backend.executable).unwrap();
        destination.create_dictionary("isolated_learning").unwrap();
        super::super::merge_snapshot(&mut destination, "isolated_learning", &snapshot).unwrap();
        assert_eq!(
            super::super::export_text(&mut destination, "isolated_learning")
                .unwrap()
                .entries()
                .len(),
            1
        );
        // 合并初始空快照会保留既有词条，验证其语义。
        super::super::merge_snapshot(&mut destination, "isolated_learning", &empty).unwrap();
        assert_eq!(
            super::super::export_text(&mut destination, "isolated_learning")
                .unwrap()
                .entries()
                .len(),
            1
        );
    }
}
