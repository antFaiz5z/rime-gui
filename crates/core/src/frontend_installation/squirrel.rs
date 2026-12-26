//! 鼠须管官方 PKG 渠道及手动安装复检。所有探测均为只读。

use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    config::Frontend,
    deployment_observation::macos_account,
    frontend_discovery::{DiscoveryPaths, Host, Target, discover_with},
};

pub const EXPECTED_VERSION: &str = "1.1.2";
pub const RELEASE_PAGE: &str = "https://github.com/rime/squirrel/releases/tag/1.1.2";
const PACKAGE_ID: &str = "im.rime.inputmethod.Squirrel";
const INSTALL_LOCATION: &str = "/Library/Input Methods";
const BUNDLE_PATH: &str = "/Library/Input Methods/Squirrel.app";
const USER_DATA: &str = "Library/Rime";
// 两个文件均来自已验签的 1.1.2 PKG。主程序包含 arm64 和 x86_64。
const EXECUTABLE_SHA256: &str = "d90d5798f9e362f9416456dc2833322429d3374952fb8043fd3639f50819ba16";
const INFO_PLIST_SHA256: &str = "e02fef67f669a2c5611f53334452414596c5f1f30d86a130ac59292463e17b98";
const SIGNING_REQUIREMENT: &str = r#"=anchor apple generic and identifier "im.rime.inputmethod.Squirrel" and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = "28HU5A7B46""#;

#[derive(Debug, Eq, PartialEq)]
struct Receipt {
    version: String,
    location: PathBuf,
    installed_at: u64,
}

#[derive(Debug, Eq, PartialEq)]
enum CheckState {
    Pending,
    Confirmed,
    Cancelled,
}

#[derive(Debug)]
pub struct SquirrelInstallCheck {
    before: Option<Receipt>,
    prepared_at: u64,
    home: PathBuf,
    state: CheckState,
}

impl SquirrelInstallCheck {
    /// 在打开官方发布页前记录系统 PKG 登记。读取失败时无法建立可复检的计划。
    pub fn prepare() -> Result<Self, String> {
        if !cfg!(target_os = "macos") {
            return Err("鼠须管安装核验仅支持 macOS。".into());
        }
        let version = command_output("/usr/bin/sw_vers", &["-productVersion"])
            .map_err(|_| "无法读取 macOS 版本，请按官方发布页手动核验。")?;
        if !version
            .trim()
            .split('.')
            .next()
            .and_then(|major| major.parse::<u32>().ok())
            .is_some_and(|major| major >= 13)
        {
            return Err("此渠道要求 macOS 13 或更新版本，请查看官方发布页。".into());
        }
        let (_, home) = macos_account().map_err(|_| "无法核对当前账号的鼠须管资料目录。")?;
        let before = read_receipt()?;
        let prepared_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "无法读取本机时间，请按官方发布页手动核验。")?
            .as_secs();
        Ok(Self {
            before,
            prepared_at,
            home,
            state: CheckState::Pending,
        })
    }

    pub fn can_recheck(&self) -> bool {
        self.state == CheckState::Pending
    }

    pub fn status_message(&self) -> &'static str {
        match self.state {
            CheckState::Pending => "安装前登记已记录。请手动安装官方 PKG，完成后返回复检。",
            CheckState::Confirmed => {
                "已确认本次鼠须管安装登记和程序。系统输入源及会话生效请另行确认。"
            }
            CheckState::Cancelled => "已取消本次核验。可重新生成计划。",
        }
    }

    pub fn cancel(&mut self) -> String {
        if self.can_recheck() {
            self.state = CheckState::Cancelled;
        }
        self.status_message().into()
    }

    pub fn recheck(&mut self) -> String {
        self.recheck_with(|check| {
            let receipt = read_receipt()?;
            let bundle = PathBuf::from(BUNDLE_PATH);
            let targets = discover_with(&DiscoveryPaths {
                host: Host::MacOS,
                home: check.home.clone(),
                xdg_data_home: None,
                roots: vec![bundle.clone()],
                weasel_user_dir: None,
            });
            check.validate_observation(receipt.as_ref(), targets.first())?;
            if !verify_bundle(&bundle) {
                return Err("鼠须管程序或签名与官方 PKG 不一致，请按官方渠道手动核验。".into());
            }
            if read_receipt()? != receipt {
                return Err("安装登记在复检期间变化，请稍后重试。".into());
            }
            Ok(())
        })
    }

    fn recheck_with(&mut self, observe: impl FnOnce(&Self) -> Result<(), String>) -> String {
        if self.can_recheck() {
            match observe(self) {
                Ok(()) => self.state = CheckState::Confirmed,
                Err(reason) => return reason,
            }
        }
        self.status_message().into()
    }

    fn validate_observation(
        &self,
        receipt: Option<&Receipt>,
        target: Option<&Target>,
    ) -> Result<(), String> {
        let target = target
            .filter(|target| {
                target.frontend == Frontend::Squirrel
                    && target.installation == Path::new(BUNDLE_PATH)
                    && target.user_dir == self.home.join(USER_DATA)
            })
            .ok_or("尚未在官方安装位置发现鼠须管，安装结果待确认。")?;
        // 1.1.2 的官方 Info.plist 只提供 CFBundleVersion。
        let version = target
            .product_version
            .as_deref()
            .or(target.build_version.as_deref());
        if version != Some(EXPECTED_VERSION) {
            return Err(format!(
                "鼠须管版本不匹配。计划为 {EXPECTED_VERSION}，当前为 {}。",
                version.unwrap_or("未知")
            ));
        }
        let receipt = receipt.ok_or("未发现对应的 PKG 登记，请按官方渠道手动核验。")?;
        if receipt.version != EXPECTED_VERSION || receipt.location != Path::new(INSTALL_LOCATION) {
            return Err("PKG 登记版本或位置与本次计划不一致，请按官方渠道手动核验。".into());
        }
        if receipt.installed_at < self.prepared_at
            || self
                .before
                .as_ref()
                .is_some_and(|before| receipt.installed_at <= before.installed_at)
        {
            return Err("已发现鼠须管，但没有本次新增的 PKG 登记，安装结果待确认。".into());
        }
        Ok(())
    }
}

fn command_output(program: &str, args: &[&str]) -> Result<String, ()> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    String::from_utf8(output.stdout).map_err(|_| ())
}

fn read_receipt() -> Result<Option<Receipt>, String> {
    const PKGUTIL: &str = "/usr/sbin/pkgutil";
    const UNVERIFIED: &str = "无法核对鼠须管的系统 PKG 登记，请按官方渠道手动核验。";
    match command_output(PKGUTIL, &["--volume", "/", "--pkg-info", PACKAGE_ID]) {
        Ok(info) => parse_receipt(&info)
            .map(Some)
            .ok_or_else(|| UNVERIFIED.into()),
        // 区分无登记和读取故障。只有系统查询成功且无匹配登记时，才可记录为空。
        Err(()) => {
            let matches = command_output(
                PKGUTIL,
                &["--volume", "/", r"--pkgs=^im\.rime\.inputmethod\.Squirrel$"],
            )
            .map_err(|()| UNVERIFIED)?;
            if matches.trim().is_empty() {
                Ok(None)
            } else {
                Err(UNVERIFIED.into())
            }
        }
    }
}

fn parse_receipt(info: &str) -> Option<Receipt> {
    let field = |key: &str| {
        let mut values = info
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(|(name, _)| *name == key)
            .map(|(_, value)| value.trim());
        let value = values.next().filter(|value| !value.is_empty())?;
        values.next().is_none().then_some(value)
    };
    if field("package-id")? != PACKAGE_ID || field("volume")? != "/" {
        return None;
    }
    let installed_at = field("install-time")?.parse().ok()?;
    if installed_at == 0 {
        return None;
    }
    Some(Receipt {
        version: field("version")?.to_owned(),
        location: Path::new("/").join(field("location")?),
        installed_at,
    })
}

fn verify_bundle(bundle: &Path) -> bool {
    // 官方 postinstall 会在 SharedSupport 生成方案产物。核对不可变程序和 Info.plist，
    // 并验证所有架构的开发者签名，不要求已安装的 SharedSupport 与原始包完全相同。
    [
        ("Contents/MacOS/Squirrel", EXECUTABLE_SHA256),
        ("Contents/Info.plist", INFO_PLIST_SHA256),
    ]
    .into_iter()
    .all(|(relative, digest)| matches_payload(&bundle.join(relative), digest))
        && bundle.to_str().is_some_and(|path| {
            command_output(
                "/usr/bin/codesign",
                &[
                    "--verify",
                    "--strict",
                    "--ignore-resources",
                    "--all-architectures",
                    "-R",
                    SIGNING_REQUIREMENT,
                    path,
                ],
            )
            .is_ok()
        })
}

pub(super) fn registration_owns_target(target: &Target) -> Result<bool, String> {
    Ok(target.frontend == Frontend::Squirrel
        && target.installation == Path::new(BUNDLE_PATH)
        && macos_account()?.1.join(USER_DATA) == target.user_dir
        && read_receipt()?.is_some_and(|record| {
            record.version == EXPECTED_VERSION && record.location == Path::new(INSTALL_LOCATION)
        })
        && verify_bundle(&target.installation))
}

pub(super) fn removal_confirmed(target: &Target) -> Result<bool, String> {
    if target.frontend != Frontend::Squirrel || target.installation != Path::new(BUNDLE_PATH) {
        return Ok(false);
    }
    match fs::symlink_metadata(&target.installation) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(read_receipt()?.is_none()),
        Err(_) => Err("无法复检鼠须管原安装位置。".into()),
    }
}

fn matches_payload(path: &Path, expected: &str) -> bool {
    const MAX_SIZE: u64 = 1024 * 1024;
    if !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_SIZE) {
        return false;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_SIZE + 1).read_to_end(&mut bytes))
        .is_ok()
        && bytes.len() as u64 <= MAX_SIZE
        && format!("{:x}", Sha256::digest(bytes)) == expected
}

#[cfg(test)]
mod tests;
