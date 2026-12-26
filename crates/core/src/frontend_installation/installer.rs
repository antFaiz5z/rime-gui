//! 固定官方安装器交接。下载、核验与系统启动分别完成，最终结果由平台复检。

use std::{ffi::OsString, fs::File, io::Read, path::Path, process::Command};

use sha2::{Digest, Sha256};

use super::weasel;

const SQUIRREL_URL: &str =
    "https://github.com/rime/squirrel/releases/download/1.1.2/Squirrel-1.1.2.pkg";
const SQUIRREL_HASH: &str = "614746013212937623d5bbab9901e9c43d1ec937aa32307d6b6092a05e308287";
const WEASEL_URL: &str =
    "https://github.com/rime/weasel/releases/download/0.17.4/weasel-0.17.4.0-installer.exe";

#[derive(Clone, Copy, Debug)]
pub enum NativeInstaller {
    Squirrel,
    Weasel,
}

pub enum Handoff {
    Opened(tempfile::TempDir),
    Revealed(tempfile::TempDir),
}

pub struct VerifiedInstaller {
    source: NativeInstaller,
    work: tempfile::TempDir,
}

impl NativeInstaller {
    pub fn action_label(self) -> &'static str {
        match self {
            Self::Squirrel => "打开安装器",
            Self::Weasel => "查看已校验安装包",
        }
    }

    fn asset(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Squirrel => (SQUIRREL_URL, "Squirrel-1.1.2.pkg", SQUIRREL_HASH),
            Self::Weasel => (
                WEASEL_URL,
                "weasel-0.17.4.0-installer.exe",
                weasel::INSTALLER_SHA256,
            ),
        }
    }

    /// 下载并核对固定版本，不启动系统安装器。
    pub fn prepare(self) -> Result<VerifiedInstaller, String> {
        let curl = match self {
            Self::Squirrel if cfg!(target_os = "macos") => "/usr/bin/curl".into(),
            Self::Weasel if cfg!(target_os = "windows") => {
                windows_system_tool("System32/curl.exe")?
            }
            _ => return Err("当前宿主没有该原生安装器。".into()),
        };
        let work = tempfile::tempdir().map_err(|_| "无法创建私有安装包工作区。")?;
        let (url, filename, hash) = self.asset();
        let path = work.path().join(filename);
        let result = Command::new(curl)
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--location",
                "--max-redirs",
                "3",
                "--connect-timeout",
                "10",
                "--max-time",
                "120",
                "--max-filesize",
                "67108864",
                "--output",
            ])
            .arg(&path)
            .arg(url)
            .status()
            .map_err(|_| "无法启动固定渠道下载，请从官方发布页手动安装。")?;
        if !result.success() {
            return Err("官方安装包下载失败，请重试或从官方发布页手动安装。".into());
        }
        if !matches_digest(&path, hash) {
            return Err("安装包摘要核验失败，请从官方发布页手动核验。".into());
        }
        if matches!(self, Self::Squirrel) {
            verify_pkg(&path)?;
        }
        Ok(VerifiedInstaller { source: self, work })
    }

    pub fn handoff(self) -> Result<Handoff, String> {
        self.prepare()?.open()
    }
}

impl VerifiedInstaller {
    /// 用户确认后调用，保留私有文件到界面会话结束。
    pub fn open(self) -> Result<Handoff, String> {
        let path = self.work.path().join(self.source.asset().1);
        match self.source {
            NativeInstaller::Squirrel => open_pkg(self.work, &path),
            NativeInstaller::Weasel => reveal_exe(self.work, &path),
        }
    }
}

fn matches_digest(path: &Path, expected: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut file.take(64 * 1024 * 1024 + 1), &mut hash).is_ok_and(|bytes| {
        bytes <= 64 * 1024 * 1024 && format!("{:x}", hash.finalize()) == expected
    })
}

fn verify_pkg(path: &Path) -> Result<(), String> {
    let signature = Command::new("/usr/sbin/pkgutil")
        .arg("--check-signature")
        .arg(path)
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| "无法读取 macOS 安装包签名。")?;
    if !signature.status.success()
        || !String::from_utf8_lossy(&signature.stdout)
            .contains("Developer ID Installer: Yuncao Liu (28HU5A7B46)")
    {
        return Err("鼠须管安装包签名未通过，请使用官方发布页核验。".into());
    }
    Ok(())
}

fn open_pkg(work: tempfile::TempDir, path: &Path) -> Result<Handoff, String> {
    let status = Command::new("/usr/bin/open")
        .args(["-a", "/System/Library/CoreServices/Installer.app"])
        .arg(path)
        .status()
        .map_err(|_| "无法打开系统安装器。")?;
    if !status.success() {
        return Err("系统安装器未受理该安装包。".into());
    }
    Ok(Handoff::Opened(work))
}

fn windows_system_tool(relative: &str) -> Result<std::path::PathBuf, String> {
    std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(relative))
        .ok_or("无法定位 Windows 系统工具。".into())
}

fn reveal_exe(work: tempfile::TempDir, path: &Path) -> Result<Handoff, String> {
    // 固定发布包没有嵌入的 Authenticode 签名，只在 Explorer 定位核验过摘要的文件。
    let mut selection = OsString::from("/select,");
    selection.push(path);
    Command::new(windows_system_tool("explorer.exe")?)
        .arg(selection)
        .spawn()
        .map_err(|_| "无法在 Windows 资源管理器定位安装包，请使用官方发布页。")?;
    Ok(Handoff::Revealed(work))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_asset_digest_is_required() {
        let work = tempfile::tempdir().unwrap();
        let path = work.path().join("payload");
        std::fs::write(&path, b"abc").unwrap();
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(matches_digest(&path, hash));
        std::fs::write(&path, b"abd").unwrap();
        assert!(!matches_digest(&path, hash));
    }
}
