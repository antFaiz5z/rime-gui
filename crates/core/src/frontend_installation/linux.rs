//! 受核验的 Debian/Ubuntu APT 渠道只读计划与包归属复检。

use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::config::Frontend;
use crate::frontend_discovery::Target;

pub const GUIDE_PAGE: &str = "https://packages.ubuntu.com/noble/";
const MANUAL: &str = "包来源或归属无法确认，请通过发行版包管理器手动核验。";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AptProfile {
    channel: &'static str,
    codename: &'static str,
    origin: &'static str,
    label: &'static str,
    guide: &'static str,
    allow_any_site: bool,
}

const UBUNTU_NOBLE: AptProfile = AptProfile {
    channel: "Ubuntu 24.04 官方 APT",
    codename: "noble",
    origin: "Ubuntu",
    label: "Ubuntu",
    guide: GUIDE_PAGE,
    allow_any_site: false,
};

const DEBIAN_TRIXIE: AptProfile = AptProfile {
    channel: "Debian 13 官方 APT",
    codename: "trixie",
    origin: "Debian",
    label: "Debian",
    guide: "https://packages.debian.org/trixie/",
    allow_any_site: true,
};

fn apt_profile(os_release: &str) -> Result<&'static AptProfile, String> {
    match (field(os_release, "ID", '='), field(os_release, "VERSION_ID", '=')) {
        (Some("ubuntu"), Some("24.04")) => Ok(&UBUNTU_NOBLE),
        (Some("debian"), Some("13")) => Ok(&DEBIAN_TRIXIE),
        _ => Err("当前仅核验 Ubuntu 24.04 或 Debian 13 官方 APT 渠道，请手动管理其他发行版。".into()),
    }
}

/// 返回当前宿主已核验发行版的官方包页面。未知发行版不提供伪造的渠道链接。
pub fn guide_page_for_current_host() -> &'static str {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|os| apt_profile(&os).ok())
        .map_or("", |profile| profile.guide)
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Installed {
    version: String,
    architecture: String,
}

#[derive(Debug, Eq, PartialEq)]
enum State {
    Pending,
    Confirmed,
    Cancelled,
}

#[derive(Debug)]
pub struct LinuxInstallCheck {
    frontend: Frontend,
    package: &'static str,
    framework: &'static str,
    version: String,
    architecture: String,
    channel: &'static AptProfile,
    before: Option<Installed>,
    user_dir: PathBuf,
    operations: Vec<String>,
    state: State,
}

impl LinuxInstallCheck {
    pub fn prepare(frontend: Frontend) -> Result<Self, String> {
        let (package, framework) = match frontend {
            Frontend::Fcitx5 => ("fcitx5-rime", "fcitx5"),
            Frontend::IBus => ("ibus-rime", "ibus"),
            _ => return Err("请选择 Fcitx5-Rime 或 IBus-Rime。".into()),
        };
        if !cfg!(target_os = "linux") {
            return Err("此渠道需要已核验的 Linux APT 环境。".into());
        }
        let os = fs::read_to_string("/etc/os-release").map_err(|_| MANUAL)?;
        let channel = apt_profile(&os)?;
        let architecture = query("/usr/bin/dpkg", &["--print-architecture"])?;
        let architecture = architecture.trim();
        if !matches!(architecture, "amd64" | "arm64") {
            return Err("此渠道暂未核验当前体系架构，请手动管理。".into());
        }
        let qualified = format!("{package}:{architecture}");
        let policy = query("/usr/bin/apt-cache", &["policy", &qualified])?;
        let version = candidate(&policy, channel).ok_or(MANUAL)?;
        verify_indexes(&policy, &version, architecture, channel)?;
        let selection = format!("{qualified}={version}");
        let simulation = query("/usr/bin/apt-get", &["-s", "install", "--", &selection])?;
        let operations = install_preview(&simulation, package, &version)?;
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(MANUAL)?;
        let user_dir = if frontend == Frontend::Fcitx5 {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"))
                .join("fcitx5/rime")
        } else {
            home.join(".config/ibus/rime")
        };
        Ok(Self {
            frontend,
            package,
            framework,
            version,
            architecture: architecture.into(),
            channel,
            before: installed(package)?,
            user_dir,
            operations,
            state: State::Pending,
        })
    }

    pub fn can_recheck(&self) -> bool {
        self.state == State::Pending
    }

    pub fn status_message(&self) -> &'static str {
        match self.state {
            State::Pending => "已记录包版本与安装前状态，完成系统安装后返回复检。",
            State::Confirmed => "已确认目标版本的包及文件归属。输入框架启用与会话生效仍需确认。",
            State::Cancelled => "已取消本次核验，可重新生成计划。",
        }
    }

    pub fn description(&self) -> String {
        let operations = self.preview_summary();
        format!(
            "{} · {} {} · {} · 框架 {} · 软件包计划 {} · 用户资料 {}",
            self.channel.channel,
            self.package,
            self.version,
            self.architecture,
            self.framework,
            operations,
            self.user_dir.display()
        )
    }

    fn preview_summary(&self) -> String {
        if self.operations.is_empty() {
            return "系统包已就位".into();
        }
        const VISIBLE: usize = 6;
        let count = self.operations.len();
        if count <= VISIBLE {
            return self.operations.join("，");
        }
        let visible = self.operations[..VISIBLE].join("，");
        format!("共 {count} 项（{visible} 等）。请在 APT 确认提示中核对完整清单")
    }

    pub fn manual_install_command(&self) -> String {
        format!(
            "sudo apt-get install -- {}:{}={}",
            self.package, self.architecture, self.version
        )
    }

    pub fn guide_page(&self) -> &'static str {
        self.channel.guide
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
        match self.observe() {
            Ok(()) => {
                self.state = State::Confirmed;
                self.status_message().into()
            }
            Err(reason) => reason,
        }
    }

    fn validate(&self, actual: Option<&Installed>) -> Result<(), String> {
        let actual = actual.ok_or("尚未发现完整安装的目标软件包，结果待确认。")?;
        if actual.version != self.version || actual.architecture != self.architecture {
            return Err(format!(
                "软件包版本或架构不匹配，预期 {} {}，实际 {} {}。",
                self.version, self.architecture, actual.version, actual.architecture
            ));
        }
        if self.before.as_ref() == Some(actual) {
            return Err("软件包与安装前相同，尚无本次安装的独立证据，结果待确认。".into());
        }
        Ok(())
    }

    fn observe(&self) -> Result<(), String> {
        let qualified = format!("{}:{}", self.package, self.architecture);
        let policy = query("/usr/bin/apt-cache", &["policy", &qualified])?;
        if candidate(&policy, self.channel).as_deref() != Some(&self.version) {
            return Err("软件源或候选版本已变化，请重新生成计划。".into());
        }
        verify_indexes(&policy, &self.version, &self.architecture, self.channel)?;
        let actual = installed(self.package)?;
        self.validate(actual.as_ref())?;
        let framework = installed(self.framework)?.ok_or("输入框架尚未完整安装。")?;
        if framework.architecture != self.architecture {
            return Err(MANUAL.into());
        }
        let files = query("/usr/bin/dpkg-query", &["--listfiles", &qualified])?;
        let expected = match (self.frontend, self.architecture.as_str()) {
            (Frontend::Fcitx5, "amd64") => "/usr/lib/x86_64-linux-gnu/fcitx5/librime.so",
            (Frontend::Fcitx5, "arm64") => "/usr/lib/aarch64-linux-gnu/fcitx5/librime.so",
            (Frontend::IBus, _) => "/usr/lib/ibus-rime/ibus-engine-rime",
            _ => return Err(MANUAL.into()),
        };
        if !files.lines().any(|line| line == expected)
            || !fs::symlink_metadata(expected).is_ok_and(|m| m.is_file())
            || fs::canonicalize(expected).ok().as_deref() != Some(Path::new(expected))
        {
            return Err(MANUAL.into());
        }
        let owners = query("/usr/bin/dpkg-query", &["--search", expected])?;
        if !owned_by(&owners, self.package, &self.architecture, expected) {
            return Err(MANUAL.into());
        }
        if !package_files_verified(
            &query("/usr/bin/dpkg", &["--verify", &qualified])?,
            self.package,
        ) {
            return Err("软件包文件与系统登记不一致，请手动核验。".into());
        }
        if installed(self.package)? != actual {
            return Err("安装登记正在变化，请稍后重新检测。".into());
        }
        Ok(())
    }
}

fn package_files_verified(output: &str, package: &str) -> bool {
    output.lines().all(|line| {
        let line = line.trim();
        if line.is_empty() {
            return true;
        }
        // 精简 Ubuntu 镜像可能省略翻译和文档。程序、方案数据和已存在文件的异常仍须拒绝。
        let Some(path) = line
            .strip_prefix("missing")
            .and_then(|message| message.strip_prefix(char::is_whitespace))
            .map(str::trim_start)
        else {
            return false;
        };
        if let Some(doc) = path
            .strip_prefix("/usr/share/doc/")
            .and_then(|path| path.strip_prefix(package))
            .and_then(|path| path.strip_prefix('/'))
        {
            return !doc.is_empty()
                && Path::new(doc)
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)));
        }
        let Some(translation) = path.strip_prefix("/usr/share/locale/") else {
            return false;
        };
        let mut parts = translation.split('/');
        let locale = parts.next().unwrap_or_default();
        let directory = parts.next();
        let catalog = parts.next().unwrap_or_default();
        !locale.is_empty()
            && locale
                .bytes()
                .all(|character| character.is_ascii_alphanumeric() || b"_@-".contains(&character))
            && directory == Some("LC_MESSAGES")
            && catalog.ends_with(".mo")
            && !catalog
                .bytes()
                .any(|character| character.is_ascii_whitespace())
            && parts.next().is_none()
    })
}

fn install_preview(output: &str, package: &str, expected: &str) -> Result<Vec<String>, String> {
    let mut operations = Vec::new();
    let mut packages = std::collections::BTreeMap::new();
    for line in output.lines() {
        // APT 模拟用空方括号标记无影响的中间状态。
        let line = line.strip_suffix(" []").unwrap_or(line);
        if line.starts_with("Remv ") || line.starts_with("Purg ") {
            return Err("安装计划涉及移除其他软件包，请在系统包管理器核对完整范围。".into());
        }
        if let Some(install) = line.strip_prefix("Inst ") {
            let (name, details) = install.split_once(' ').ok_or(MANUAL)?;
            if !valid_package_name(name) || packages.contains_key(name) {
                return Err(MANUAL.into());
            }
            let (_, details) = details.split_once('(').ok_or(MANUAL)?;
            let version = details
                .split_whitespace()
                .next()
                .ok_or(MANUAL)?
                .trim_end_matches(')');
            if !valid_version(version) || !line.ends_with(')') {
                return Err(MANUAL.into());
            }
            if name.split(':').next() == Some(package) && version != expected {
                return Err(MANUAL.into());
            }
            packages.insert(name.to_owned(), (version.to_owned(), false));
            operations.push(format!("{name} {version}"));
        } else if let Some(configure) = line.strip_prefix("Conf ") {
            let (name, details) = configure.split_once(" (").ok_or(MANUAL)?;
            let version = details
                .split_whitespace()
                .next()
                .ok_or(MANUAL)?
                .trim_end_matches(')');
            let (expected_version, configured) = packages.get_mut(name).ok_or(MANUAL)?;
            if expected_version != version || *configured || !line.ends_with(')') {
                return Err(MANUAL.into());
            }
            *configured = true;
        } else if line.starts_with("Inst")
            || line.starts_with("Remv")
            || line.starts_with("Purg")
            || line.starts_with("Conf")
        {
            return Err(MANUAL.into());
        }
    }
    // APT 的完整模拟结果应有明确的升级、新装和移除统计，截断输出保持未知。
    let summary = output
        .lines()
        .find(|line| {
            line.contains(" upgraded, ")
                && line.contains(" newly installed, ")
                && line.contains(" to remove")
        })
        .ok_or(MANUAL)?;
    let numbers: Vec<_> = summary
        .split_whitespace()
        .filter_map(|word| word.parse::<usize>().ok())
        .collect();
    if numbers.len() < 3
        || numbers[2] != 0
        || numbers[0].checked_add(numbers[1]) != Some(operations.len())
        || packages.values().any(|(_, configured)| !configured)
    {
        return Err(MANUAL.into());
    }
    Ok(operations)
}

fn valid_package_name(name: &str) -> bool {
    name.len() <= 160
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+-.:".contains(&c))
}

fn field<'a>(text: &'a str, name: &str, separator: char) -> Option<&'a str> {
    let mut values = text
        .lines()
        .filter_map(|line| line.split_once(separator))
        .filter(|(key, _)| *key == name)
        .map(|(_, value)| value.trim().trim_matches('"'));
    let value = values.next().filter(|s| !s.is_empty())?;
    values.next().is_none().then_some(value)
}

fn candidate(policy: &str, profile: &AptProfile) -> Option<String> {
    let normalized = policy.lines().map(str::trim).collect::<Vec<_>>().join("\n");
    let version = field(&normalized, "Candidate", ':')?.to_owned();
    if !valid_version(&version) {
        return None;
    }
    let mut selected = false;
    let mut source_seen = false;
    for line in policy.lines() {
        let columns: Vec<_> = line.split_whitespace().collect();
        let columns = if columns.first() == Some(&"***") {
            &columns[1..]
        } else {
            &columns[..]
        };
        if columns.len() == 2 && columns[1].parse::<u32>().is_ok() {
            selected = columns[0] == version;
        } else if selected && columns.len() >= 2 && columns[0].parse::<u32>().is_ok() {
            if columns[1] == "/var/lib/dpkg/status" {
                continue;
            }
            let origin = columns[1]
                .strip_prefix("https://")
                .or_else(|| columns[1].strip_prefix("http://"))?;
            let site_ok = profile.allow_any_site
                || matches!(
                    origin,
                    "archive.ubuntu.com/ubuntu"
                        | "security.ubuntu.com/ubuntu"
                        | "ports.ubuntu.com/ubuntu-ports"
                );
            let suite_ok = columns.get(2).is_some_and(|suite| {
                suite.split('/').next() == Some(profile.codename)
            });
            if !site_ok || !suite_ok {
                return None;
            }
            source_seen = true;
        }
    }
    source_seen.then_some(version)
}

fn valid_version(version: &str) -> bool {
    version.len() < 100
        && version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+:~-".contains(&c))
}

fn verify_indexes(
    policy: &str,
    version: &str,
    architecture: &str,
    profile: &AptProfile,
) -> Result<(), String> {
    let indexes = query(
        "/usr/bin/apt-get",
        &["indextargets", "Identifier: Packages"],
    )?;
    if indexes_match(&indexes, policy, version, architecture, profile) {
        Ok(())
    } else {
        Err(MANUAL.into())
    }
}

fn indexes_match(
    indexes: &str,
    policy: &str,
    version: &str,
    architecture: &str,
    profile: &AptProfile,
) -> bool {
    let mut selected = false;
    let mut found = false;
    for line in policy.lines() {
        let columns: Vec<_> = line
            .split_whitespace()
            .filter(|word| *word != "***")
            .collect();
        if columns.len() == 2 && columns[1].parse::<u32>().is_ok() {
            selected = columns[0] == version;
        } else if selected && columns.len() >= 3 && columns[0].parse::<u32>().is_ok() {
            let site = columns[1];
            let Some((suite, component)) = columns[2].split_once('/') else {
                return false;
            };
            let matches = indexes.split("\n\n").any(|stanza| {
                field(stanza, "Site", ':') == Some(site)
                    && (field(stanza, "Suite", ':') == Some(suite)
                        || field(stanza, "Release", ':') == Some(suite))
                    && field(stanza, "Component", ':') == Some(component)
                    && field(stanza, "Architecture", ':') == Some(architecture)
                    && field(stanza, "Origin", ':') == Some(profile.origin)
                    && field(stanza, "Label", ':') == Some(profile.label)
                    && (field(stanza, "Codename", ':') == Some(profile.codename)
                        || field(stanza, "Release", ':') == Some(profile.codename))
                    && field(stanza, "Trusted", ':') == Some("yes")
            });
            if !matches {
                return false;
            }
            found = true;
        }
    }
    found
}

fn installed(package: &str) -> Result<Option<Installed>, String> {
    let output = query(
        "/usr/bin/dpkg-query",
        &[
            "--show",
            "--showformat=${Package}\\t${Status}\\t${Version}\\t${Architecture}\\n",
        ],
    )?;
    parse_installed(&output, package)
}

fn parse_installed(output: &str, package: &str) -> Result<Option<Installed>, String> {
    let mut rows = output.lines().filter_map(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        (fields.first() == Some(&package)).then_some(fields)
    });
    let Some(row) = rows.next() else {
        return Ok(None);
    };
    if rows.next().is_some() || row.len() != 4 {
        return Err(MANUAL.into());
    }
    if matches!(
        row[1],
        "deinstall ok config-files" | "unknown ok not-installed"
    ) {
        return Ok(None);
    }
    if row[1] != "install ok installed" || !valid_version(row[2]) {
        return Err(MANUAL.into());
    }
    Ok(Some(Installed {
        version: row[2].into(),
        architecture: row[3].into(),
    }))
}

fn owned_by(output: &str, package: &str, architecture: &str, path: &str) -> bool {
    let rows: Vec<_> = output.lines().collect();
    rows.len() == 1
        && (rows[0] == format!("{package}: {path}")
            || rows[0] == format!("{package}:{architecture}: {path}"))
}

/// 只证明系统包登记拥有所选文件。未知渠道仍需手动处理卸载。
pub fn package_owns_target(target: &Target) -> Result<bool, String> {
    let package = match target.frontend {
        Frontend::Fcitx5 => "fcitx5-rime",
        Frontend::IBus => "ibus-rime",
        _ => return Ok(false),
    };
    let Some(record) = installed(package)? else {
        return Ok(false);
    };
    if target.product_version.as_deref() != Some(&record.version) {
        return Ok(false);
    }
    if !fs::symlink_metadata(&target.installation).is_ok_and(|meta| meta.is_file()) {
        return Ok(false);
    }
    let path = target.installation.to_str().ok_or(MANUAL)?;
    let owner = query("/usr/bin/dpkg-query", &["--search", path])?;
    Ok(owned_by(&owner, package, &record.architecture, path))
}

/// 包登记与原文件均已消失，才确认手动移除的程序结果。
pub fn removal_confirmed(target: &Target) -> Result<bool, String> {
    let package = match target.frontend {
        Frontend::Fcitx5 => "fcitx5-rime",
        Frontend::IBus => "ibus-rime",
        _ => return Ok(false),
    };
    if installed(package)?.is_some() {
        return Ok(false);
    }
    match fs::symlink_metadata(&target.installation) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(_) => Err(MANUAL.into()),
        Ok(_) => Ok(false),
    }
}

/// 仅在 APT 模拟只移除所选插件包时提供手动命令；用户资料另行备份和复核。
pub fn approved_remove_command(target: &Target) -> Result<&'static str, String> {
    if !package_owns_target(target)? {
        return Err(MANUAL.into());
    }
    let package = match target.frontend {
        Frontend::Fcitx5 => "fcitx5-rime",
        Frontend::IBus => "ibus-rime",
        _ => return Err(MANUAL.into()),
    };
    let record = installed(package)?.ok_or(MANUAL)?;
    if !matches!(record.architecture.as_str(), "amd64" | "arm64") {
        return Err(MANUAL.into());
    }
    let qualified = format!("{package}:{}", record.architecture);
    let simulation = query("/usr/bin/apt-get", &["-s", "remove", "--", &qualified])?;
    if !single_removal(&simulation, package, &qualified) {
        return Err("移除计划涉及其他组件或范围不明确，请通过系统包管理器手动核对。".into());
    }
    match (target.frontend, record.architecture.as_str()) {
        (Frontend::Fcitx5, "amd64") => Ok("sudo apt-get remove -- fcitx5-rime:amd64"),
        (Frontend::Fcitx5, "arm64") => Ok("sudo apt-get remove -- fcitx5-rime:arm64"),
        (Frontend::IBus, "amd64") => Ok("sudo apt-get remove -- ibus-rime:amd64"),
        (Frontend::IBus, "arm64") => Ok("sudo apt-get remove -- ibus-rime:arm64"),
        _ => Err(MANUAL.into()),
    }
}

fn single_removal(output: &str, package: &str, qualified: &str) -> bool {
    let mut count = 0;
    for line in output.lines() {
        if let Some(removal) = line.strip_prefix("Remv ") {
            let Some((name, version)) = removal.split_once(" [") else {
                return false;
            };
            if (name != package && name != qualified)
                || !version.strip_suffix(']').is_some_and(valid_version)
            {
                return false;
            }
            count += 1;
        } else if line.starts_with("Inst")
            || line.starts_with("Conf")
            || line.starts_with("Purg")
            || line.starts_with("Remv")
        {
            return false;
        }
    }
    count == 1
        && output
            .lines()
            .any(|line| line.starts_with("0 upgraded, 0 newly installed, 1 to remove"))
}

fn query(program: &str, args: &[&str]) -> Result<String, String> {
    let mut output = tempfile::tempfile().map_err(|_| MANUAL)?;
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .env_remove("APT_CONFIG")
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|_| MANUAL)?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| MANUAL)?;
    let timeout = if program == "/usr/bin/apt-get" && args.first() == Some(&"-s") {
        // 干净环境的依赖求解比读取安装登记耗时，模拟仍受独立超时约束。
        Duration::from_secs(30)
    } else {
        Duration::from_secs(5)
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(MANUAL.into()),
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("包管理查询超时，请手动核验。".into());
            }
        }
    }
    output.seek(SeekFrom::Start(0)).map_err(|_| MANUAL)?;
    let mut bytes = Vec::new();
    output
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| MANUAL)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(MANUAL.into());
    }
    String::from_utf8(bytes).map_err(|_| MANUAL.into())
}

#[cfg(test)]
mod tests;
