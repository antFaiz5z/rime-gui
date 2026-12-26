//! 小狼毫固定发布渠道的只读登记核验。登记确认与输入源生效分别记录。

use crate::{config::Frontend, frontend_discovery::Target};
use serde::Deserialize;
use std::{
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub const EXPECTED_VERSION: &str = "0.17.4";
pub const RELEASE_PAGE: &str = "https://github.com/rime/weasel/releases/tag/0.17.4";
pub const INSTALLER_SHA256: &str =
    "cf509534a8f5f8af9c98ed7cbb8f135439f145a8cbe7e50ede42bb5b5ab45c29";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
struct Registration {
    root: PathBuf,
    version: String,
    file_version: String,
    user_dir: PathBuf,
    architecture: u16,
    expected_architecture: u16,
    coherent: bool,
}

impl Registration {
    fn valid(&self) -> bool {
        self.coherent
            && self.root.is_absolute()
            && self
                .root
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("weasel-0.17.4"))
            && self.user_dir.is_absolute()
            && version_matches(&self.version)
            && version_matches(&self.file_version)
            && matches!(self.architecture, 0x014c | 0x8664)
            && self.architecture == self.expected_architecture
    }
}

fn version_matches(version: &str) -> bool {
    version == EXPECTED_VERSION || version == "0.17.4.0"
}

#[derive(Debug, Eq, PartialEq)]
enum State {
    Pending,
    Confirmed,
    Cancelled,
}

#[derive(Debug)]
pub struct WeaselInstallCheck {
    before: Option<Registration>,
    state: State,
}

impl WeaselInstallCheck {
    pub fn prepare() -> Result<Self, String> {
        let before = registration()?;
        if before.as_ref().is_some_and(|record| {
            !record.coherent
                || record.version.trim_end_matches(".0")
                    != record.file_version.trim_end_matches(".0")
                || record.architecture != record.expected_architecture
        }) {
            return Err("现有小狼毫登记与程序不一致，请先手动核验。".into());
        }
        Ok(Self {
            before,
            state: State::Pending,
        })
    }

    pub fn can_recheck(&self) -> bool {
        self.state == State::Pending
    }

    pub fn status_message(&self) -> &'static str {
        match self.state {
            State::Pending => "已记录小狼毫安装登记。请手动安装官方版本后返回复检。",
            State::Confirmed => "已确认本次小狼毫登记与程序版本。输入源和会话生效请另行确认。",
            State::Cancelled => "已取消本次小狼毫核验，可重新生成计划。",
        }
    }

    pub fn cancel(&mut self) -> String {
        if self.can_recheck() {
            self.state = State::Cancelled;
        }
        self.status_message().into()
    }

    pub fn recheck(&mut self) -> String {
        if !self.can_recheck() {
            return self.status_message().into();
        }
        match registration().and_then(|current| self.observe(current.as_ref())) {
            Ok(()) => {
                self.state = State::Confirmed;
                self.status_message().into()
            }
            Err(message) => message,
        }
    }

    fn observe(&self, current: Option<&Registration>) -> Result<(), String> {
        let current = current.ok_or("尚未发现小狼毫系统登记，安装结果待确认。")?;
        if !version_matches(&current.version) || !version_matches(&current.file_version) {
            return Err(format!(
                "小狼毫版本不匹配。计划为 {EXPECTED_VERSION}，登记为 {}，程序为 {}。",
                current.version, current.file_version
            ));
        }
        if !current.valid() {
            return Err("小狼毫登记、路径或架构不一致，请按官方渠道手动核验。".into());
        }
        if let Some(before) = &self.before {
            if before.root.parent() != current.root.parent() || before.user_dir != current.user_dir
            {
                return Err("小狼毫实例或用户目录发生变化，请重新生成核验计划。".into());
            }
            if version_matches(&before.version) {
                return Err("已发现小狼毫，但缺少本次安装的新登记证据，结果待确认。".into());
            }
        }
        Ok(())
    }
}

pub fn registration_owns_target(target: &Target) -> Result<bool, String> {
    Ok(target.frontend == Frontend::Weasel
        && registration()?.is_some_and(|record| {
            record.valid()
                && same_existing_path(&record.root, &target.installation)
                && user_path_identity(&target.user_dir).is_ok_and(|path| path == record.user_dir)
        }))
}

fn same_existing_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    std::fs::canonicalize(left)
        .is_ok_and(|left| std::fs::canonicalize(right).is_ok_and(|right| left == right))
}

/// 首装后资料目录可能尚未生成。规范化已存在的父目录并保留缺失后缀。
fn user_path_identity(path: &std::path::Path) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    if !path.is_absolute() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut tail = Vec::new();
    for ancestor in path.ancestors() {
        match std::fs::canonicalize(ancestor) {
            Ok(mut resolved) => {
                resolved.extend(tail.into_iter().rev());
                return Ok(resolved);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                tail.push(ancestor.file_name().ok_or(ErrorKind::InvalidInput)?);
            }
            Err(error) => return Err(error),
        }
    }
    Err(Error::from(ErrorKind::NotFound))
}

pub fn removal_confirmed(target: &Target) -> Result<bool, String> {
    if target.frontend != Frontend::Weasel {
        return Ok(false);
    }
    let current = registration()?;
    let missing = match std::fs::symlink_metadata(&target.installation) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Ok(_) => false,
        Err(_) => return Err("无法读取原小狼毫安装位置。".into()),
    };
    Ok(missing && current.is_none())
}

fn registration() -> Result<Option<Registration>, String> {
    if !cfg!(target_os = "windows") {
        return Err("小狼毫安装核验需要 Windows 环境。".into());
    }
    let system = std::env::var_os("SystemRoot").ok_or("无法定位 Windows 系统工具。")?;
    let shell = PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    // 使用固定脚本读取 Registry32；卸载命令只比对字符串，永不执行。
    let script = r#"
$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$lm=[Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine','Registry32')
$cu=[Microsoft.Win32.RegistryKey]::OpenBaseKey('CurrentUser','Registry32')
$r=$lm.OpenSubKey('Software\Rime\Weasel'); $u=$lm.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall\Weasel')
if($null -eq $r -and $null -eq $u){'null';exit 0}
if($null -eq $r -or $null -eq $u){throw 'partial registration'}
$root=[string]$r.GetValue('WeaselRoot'); if(-not [IO.Path]::IsPathRooted($root)){throw 'invalid root'}
$root=[IO.Path]::GetFullPath($root).TrimEnd('\')
$exe=[IO.Path]::Combine($root,'WeaselServer.exe'); $item=Get-Item -LiteralPath $exe
$stream=[IO.File]::OpenRead($exe)
try {
 $reader=[IO.BinaryReader]::new($stream)
 if($stream.Length -lt 64 -or $reader.ReadUInt16() -ne 23117){throw 'invalid executable'}
 $stream.Position=60; $offset=$reader.ReadInt32()
 if($offset -lt 64 -or $offset -gt $stream.Length-6 -or $offset -gt 1048576){throw 'invalid PE offset'}
 $stream.Position=$offset; if($reader.ReadUInt32() -ne 17744){throw 'invalid PE'}
 $machine=$reader.ReadUInt16()
} finally {$stream.Dispose()}
$native=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString(); $wanted=if($native -eq 'X64' -or ($native -eq 'Arm64' -and [Environment]::OSVersion.Version.Build -ge 22000)){34404}else{332}
$user=$cu.OpenSubKey('Software\Rime\Weasel'); $dir=if($null -ne $user){[string]$user.GetValue('RimeUserDir')}else{''}
if([string]::IsNullOrEmpty($dir)){$dir=[IO.Path]::Combine([Environment]::GetFolderPath('ApplicationData'),'Rime')}
$icon=[string]$u.GetValue('DisplayIcon'); $uninstall=[string]$u.GetValue('UninstallString')
$valid=($icon -eq ('"'+$exe+'"')) -and ($uninstall -eq ('"'+[IO.Path]::Combine($root,'uninstall.exe')+'"')) -and (Test-Path -LiteralPath ([IO.Path]::Combine($root,'uninstall.exe')) -PathType Leaf)
@{root=$root;version=[string]$u.GetValue('DisplayVersion');file_version=[string]$item.VersionInfo.FileVersion;user_dir=$dir;architecture=$machine;expected_architecture=$wanted;coherent=$valid}|ConvertTo-Json -Compress
"#;
    let mut output = tempfile::tempfile().map_err(|_| "无法创建登记观察记录。")?;
    let mut child = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|_| "无法记录登记结果。")?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法读取小狼毫登记。")?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("小狼毫登记核验失败，请使用官方渠道手动核验。".into());
            }
        }
    }
    output
        .seek(SeekFrom::Start(0))
        .map_err(|_| "无法读取登记记录。")?;
    let mut bytes = Vec::new();
    output
        .take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取登记记录。")?;
    if bytes.len() > 16384 {
        return Err("小狼毫登记记录超限。".into());
    }
    let mut record: Option<Registration> =
        serde_json::from_slice(&bytes).map_err(|_| "小狼毫登记格式无法确认。")?;
    if let Some(record) = &mut record {
        record.root =
            std::fs::canonicalize(&record.root).map_err(|_| "无法核对小狼毫安装目录身份。")?;
        record.user_dir =
            user_path_identity(&record.user_dir).map_err(|_| "无法核对小狼毫用户目录身份。")?;
    }
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_install_can_have_a_located_but_uncreated_user_directory() {
        let home = tempfile::tempdir().unwrap();
        let suffix = std::path::Path::new("AppData").join("Rime");
        assert_eq!(
            user_path_identity(&home.path().join(&suffix)).unwrap(),
            home.path().canonicalize().unwrap().join(&suffix)
        );
    }

    fn record(version: &str) -> Registration {
        Registration {
            root: std::env::temp_dir().join("weasel-0.17.4"),
            user_dir: std::env::temp_dir().join("rime"),
            version: version.into(),
            file_version: version.into(),
            architecture: 0x8664,
            expected_architecture: 0x8664,
            coherent: true,
        }
    }

    #[test]
    fn existing_same_version_and_cancelled_task_cannot_report_success() {
        let record = record(EXPECTED_VERSION);
        let mut check = WeaselInstallCheck {
            before: Some(record.clone()),
            state: State::Pending,
        };
        assert!(check.observe(Some(&record)).is_err());
        let cancelled = check.cancel();
        assert_eq!(check.recheck(), cancelled);
        assert!(!check.can_recheck());
    }

    #[test]
    fn initial_install_and_version_transition_require_matching_registration() {
        let current = record(EXPECTED_VERSION);
        for before in [None, Some(record("0.16.3"))] {
            let check = WeaselInstallCheck {
                before,
                state: State::Pending,
            };
            assert!(check.observe(Some(&current)).is_ok());
            assert!(check.observe(None).is_err());
            assert!(check.observe(Some(&record("0.16.3"))).is_err());
            let mut mismatch = current.clone();
            mismatch.file_version = "0.16.3".into();
            assert!(check.observe(Some(&mismatch)).is_err());
            mismatch = current.clone();
            mismatch.coherent = false;
            assert!(check.observe(Some(&mismatch)).is_err());
            mismatch = current.clone();
            mismatch.architecture = 0x014c;
            assert!(check.observe(Some(&mismatch)).is_err());
        }
    }

    #[test]
    fn upgrading_a_different_instance_requires_new_plan() {
        let check = WeaselInstallCheck {
            before: Some(record("0.16.3")),
            state: State::Pending,
        };
        let mut current = record(EXPECTED_VERSION);
        current.root.push("other");
        assert!(check.observe(Some(&current)).is_err());
    }
}
