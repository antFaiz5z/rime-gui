//! 手动卸载的预览及只读复核。资料基线仅记录存在性和类型，不复制个人内容。

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use crate::{config::Frontend, frontend_discovery::Target};

use super::{linux, squirrel, weasel};

pub struct RemovalCheck {
    target: Target,
    owned: bool,
    protected: BTreeMap<PathBuf, ItemKind>,
    pending: bool,
    journal: Option<PathBuf>,
    command: Result<&'static str, String>,
}

#[derive(Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum ItemKind {
    Directory,
    File,
    Link(PathBuf),
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Journal {
    frontend: Frontend,
    installation: PathBuf,
    user_dir: PathBuf,
    protected: BTreeMap<PathBuf, ItemKind>,
}

const JOURNAL_ERROR: &str = "无法读取或保存卸载核验记录，请保留备份并手动复检。";
const JOURNAL_LIMIT: u64 = 1024 * 1024;

impl RemovalCheck {
    pub fn prepare(target: Target) -> Result<Self, String> {
        let user_root = target
            .user_dir
            .canonicalize()
            .unwrap_or_else(|_| target.user_dir.clone());
        if target.installation.starts_with(&user_root)
            || user_root.starts_with(&target.installation)
        {
            return Err("安装位置与资料目录有重叠，请先确认路径并单独备份。".into());
        }
        let protected = capture(&target.user_dir)?;
        let owned = match target.frontend {
            Frontend::Squirrel => squirrel::registration_owns_target(&target),
            Frontend::Weasel => weasel::registration_owns_target(&target),
            Frontend::Fcitx5 | Frontend::IBus => linux::package_owns_target(&target),
        }
        .unwrap_or(false);
        let command = if owned && matches!(target.frontend, Frontend::Fcitx5 | Frontend::IBus) {
            linux::approved_remove_command(&target)
        } else {
            Ok("")
        };
        Ok(Self {
            target,
            owned,
            protected,
            pending: owned,
            journal: None,
            command,
        })
    }

    /// 安装工具完全由用户操作，重启只恢复复检记录，永远不会续跑卸载。
    pub fn save(&mut self, directory: &Path) -> Result<(), String> {
        if !self.pending || self.journal.is_some() {
            return Ok(());
        }
        let journal = Journal {
            frontend: self.target.frontend,
            installation: self.target.installation.clone(),
            user_dir: self.target.user_dir.clone(),
            protected: std::mem::take(&mut self.protected),
        };
        let bytes = serde_json::to_vec(&journal);
        self.protected = journal.protected;
        let bytes = bytes.map_err(|_| JOURNAL_ERROR)?;
        if bytes.len() as u64 > JOURNAL_LIMIT {
            return Err(JOURNAL_ERROR.into());
        }
        fs::create_dir_all(directory).map_err(|_| JOURNAL_ERROR)?;
        let mut file = tempfile::Builder::new()
            .prefix("removal-")
            .tempfile_in(directory)
            .map_err(|_| JOURNAL_ERROR)?;
        file.write_all(&bytes)
            .and_then(|()| file.as_file().sync_all())
            .map_err(|_| JOURNAL_ERROR)?;
        let completed_path = file.path().with_extension("json");
        file.persist_noclobber(&completed_path)
            .map_err(|_| JOURNAL_ERROR)?;
        self.journal = Some(completed_path);
        Ok(())
    }

    pub fn resume(directory: &Path) -> Result<Option<Self>, String> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(JOURNAL_ERROR.into()),
        };
        let mut files = Vec::new();
        for entry in entries.take(129) {
            let path = entry.map_err(|_| JOURNAL_ERROR)?.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("removal-") && name.ends_with(".json"))
            {
                files.push(path);
            }
        }
        files.sort();
        let Some(path) = files.pop() else {
            return Ok(None);
        };
        if !fs::symlink_metadata(&path)
            .is_ok_and(|info| info.is_file() && info.len() <= JOURNAL_LIMIT)
        {
            return Err(JOURNAL_ERROR.into());
        }
        let mut bytes = Vec::new();
        fs::File::open(&path)
            .and_then(|file| file.take(JOURNAL_LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|_| JOURNAL_ERROR)?;
        if bytes.len() as u64 > JOURNAL_LIMIT {
            return Err(JOURNAL_ERROR.into());
        }
        let journal: Journal = serde_json::from_slice(&bytes).map_err(|_| JOURNAL_ERROR)?;
        if !journal.installation.is_absolute()
            || !journal.user_dir.is_absolute()
            || journal.installation.starts_with(&journal.user_dir)
            || journal.user_dir.starts_with(&journal.installation)
            || journal.protected.len() > 4097
            || journal.protected.keys().any(|relative| {
                !relative.as_os_str().is_empty()
                    && !(relative.components().count() == 1 && relative.file_name().is_some())
            })
        {
            return Err(JOURNAL_ERROR.into());
        }
        Ok(Some(Self {
            target: Target {
                id: String::new(),
                frontend: journal.frontend,
                installation: journal.installation,
                user_dir: journal.user_dir,
                shared_dir: None,
                tool: None,
                product_version: None,
                build_version: None,
                compiled_engine_version: None,
                module_files: Vec::new(),
                evidence: String::new(),
                runtime_confirmed: false,
            },
            owned: true,
            protected: journal.protected,
            pending: true,
            journal: Some(path),
            command: Ok(""),
        }))
    }

    pub fn can_recheck(&self) -> bool {
        self.pending
    }

    pub fn frontend(&self) -> Frontend {
        self.target.frontend
    }

    pub fn pending_target(&self) -> Option<&Target> {
        self.pending.then_some(&self.target)
    }

    pub fn targets_overlap(planned: &Target, other: &Target) -> bool {
        planned.user_dir == other.user_dir
            || (planned.frontend == other.frontend && planned.installation == other.installation)
    }

    pub fn description(&self) -> String {
        let channel = if self.owned {
            match self.target.frontend {
                Frontend::Squirrel => "以原安装渠道提供的步骤手动移除，系统 PKG 登记可能保留。",
                Frontend::Weasel => {
                    "在 Windows 已安装的应用中核对小狼毫版本。若其他实例共享安装登记，请先确认影响范围。"
                }
                Frontend::Fcitx5 | Frontend::IBus => match self.preview_command() {
                    Some(_) => "请在终端再次确认 APT 清单，涉及其他组件时取消。",
                    None => "请在系统包管理器核对当前移除范围。",
                },
            }
        } else {
            "系统登记或包归属未确认，请备份并使用原渠道的手动指引。"
        };
        let mut description = format!(
            "目标 {}\n资料目录 {} · 已记录 {} 个条目\n切换到另一输入源并备份配置、学习词库、同步空间和恢复记录后再操作。{}",
            self.target.installation.display(),
            self.target.user_dir.display(),
            self.protected.len(),
            channel
        );
        if let Err(reason) = &self.command {
            description.push('\n');
            description.push_str(reason);
        }
        description
    }

    pub fn preview_command(&self) -> Option<&'static str> {
        self.command
            .as_ref()
            .ok()
            .copied()
            .filter(|value| !value.is_empty())
    }

    pub fn cancel(&mut self) -> String {
        match self.finish() {
            Ok(()) => "已取消本次卸载核验。".into(),
            Err(message) => message,
        }
    }

    pub fn recheck(&mut self) -> String {
        if !self.can_recheck() {
            return "当前没有待复检的卸载计划。".into();
        }
        let removed = match self.target.frontend {
            Frontend::Squirrel => squirrel::removal_confirmed(&self.target),
            Frontend::Weasel => weasel::removal_confirmed(&self.target),
            Frontend::Fcitx5 | Frontend::IBus => linux::removal_confirmed(&self.target),
        };
        match removed {
            Ok(true) => {
                if let Err(message) = self.finish() {
                    return message;
                }
                if self.protected.is_empty() {
                    return "已确认程序与安装登记移除。操作前未发现资料条目。".into();
                }
                match retained(&self.target.user_dir, &self.protected) {
                    Ok(true) => "已确认程序与安装登记移除，已记录的资料路径仍存在。".into(),
                    Ok(false) => {
                        "程序与安装登记已移除，部分资料路径变化，请检查备份与恢复记录。".into()
                    }
                    Err(message) => format!("程序与安装登记已移除。{message}"),
                }
            }
            Ok(false) => "原安装位置或系统登记仍存在，卸载结果待确认。".into(),
            Err(message) => message,
        }
    }

    fn finish(&mut self) -> Result<(), String> {
        if let Some(path) = self.journal.as_ref() {
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(_) => return Err(JOURNAL_ERROR.into()),
            }
        }
        self.journal = None;
        self.pending = false;
        Ok(())
    }
}

fn kind(path: &Path) -> io::Result<Option<ItemKind>> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(if info.is_symlink() {
        ItemKind::Link(fs::read_link(path)?)
    } else if info.is_dir() {
        ItemKind::Directory
    } else {
        ItemKind::File
    }))
}

fn capture(root: &Path) -> Result<BTreeMap<PathBuf, ItemKind>, String> {
    const FAILED: &str = "资料目录无法核对，请先检查访问权限和备份。";
    let mut baseline = BTreeMap::new();
    let Some(root_kind) = kind(root).map_err(|_| FAILED)? else {
        return Ok(baseline);
    };
    if root_kind != ItemKind::Directory {
        return Err("资料目录不是普通目录，请单独核对链接和备份。".into());
    }
    baseline.insert(PathBuf::new(), root_kind);
    for (index, entry) in fs::read_dir(root).map_err(|_| FAILED)?.enumerate() {
        if index >= 4096 {
            return Err("资料条目超过核验范围，请人工备份后处理。".into());
        }
        let entry = entry.map_err(|_| FAILED)?;
        if let Some(entry_kind) = kind(&entry.path()).map_err(|_| FAILED)? {
            baseline.insert(PathBuf::from(entry.file_name()), entry_kind);
        }
    }
    Ok(baseline)
}

fn retained(root: &Path, baseline: &BTreeMap<PathBuf, ItemKind>) -> Result<bool, String> {
    for (relative, before) in baseline {
        let after = kind(&root.join(relative)).map_err(|_| "资料路径复检失败，请检查备份。")?;
        if after.as_ref() != Some(before) {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_learning_directory_is_reported_separately_from_program_removal() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("default.custom.yaml"), "patch: {}").unwrap();
        fs::create_dir(root.join("luna.userdb")).unwrap();
        let before = capture(root).unwrap();
        assert!(retained(root, &before).unwrap());
        fs::remove_dir(root.join("luna.userdb")).unwrap();
        assert!(!retained(root, &before).unwrap());
    }

    #[test]
    fn resume_only_restores_verified_scope_and_cancel_removes_its_journal() {
        let root = tempfile::tempdir().unwrap();
        let target = Target {
            id: "test".into(),
            frontend: Frontend::Squirrel,
            installation: root.path().join("app"),
            user_dir: root.path().join("rime"),
            shared_dir: None,
            tool: None,
            product_version: None,
            build_version: None,
            compiled_engine_version: None,
            module_files: Vec::new(),
            evidence: String::new(),
            runtime_confirmed: false,
        };
        let journals = root.path().join("journals");
        let mut check = RemovalCheck {
            target: target.clone(),
            owned: true,
            protected: BTreeMap::new(),
            pending: true,
            journal: None,
            command: Ok("only for a fresh plan"),
        };
        check.save(&journals).unwrap();
        let mut resumed = RemovalCheck::resume(&journals).unwrap().unwrap();
        assert!(RemovalCheck::targets_overlap(
            resumed.pending_target().unwrap(),
            &target
        ));
        assert!(resumed.preview_command().is_none());
        assert!(resumed.cancel().contains("已取消"));
        assert!(RemovalCheck::resume(&journals).unwrap().is_none());
    }
}
