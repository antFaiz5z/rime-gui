//! 安装实例的只读发现。磁盘证据不代表目标进程正在运行或模块已加载。

use crate::{
    config::Frontend,
    config_yaml::{ConfigValue, compiled_value},
    extension_status::NativeModule,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Target {
    pub id: String,
    pub frontend: Frontend,
    pub installation: PathBuf,
    pub user_dir: PathBuf,
    pub shared_dir: Option<PathBuf>,
    pub tool: Option<PathBuf>,
    pub product_version: Option<String>,
    pub build_version: Option<String>,
    pub compiled_engine_version: Option<String>,
    pub module_files: Vec<(NativeModule, PathBuf)>,
    pub evidence: String,
    pub runtime_confirmed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Host {
    MacOS,
    Windows,
    Linux,
}

/// roots 是候选安装位置，扫描不会执行输入法或修改配置。
pub struct DiscoveryPaths {
    pub host: Host,
    pub home: PathBuf,
    pub xdg_data_home: Option<PathBuf>,
    pub roots: Vec<PathBuf>,
    pub weasel_user_dir: Option<PathBuf>,
}

pub fn discover() -> Vec<Target> {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    let host = if cfg!(target_os = "macos") {
        Host::MacOS
    } else if cfg!(target_os = "windows") {
        Host::Windows
    } else {
        Host::Linux
    };
    let mut paths = DiscoveryPaths {
        host,
        home: home.clone(),
        xdg_data_home: std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute()),
        roots: Vec::new(),
        weasel_user_dir: None,
    };
    match host {
        Host::MacOS => {
            paths.roots = vec![
                PathBuf::from("/Library/Input Methods"),
                home.join("Library/Input Methods"),
            ]
        }
        Host::Windows => {
            if let Some(root) = rime_plum::frontend::查詢小狼毫程序目錄() {
                paths.roots.push(root);
            }
            if let Ok(frontend) =
                rime_plum::解析前端(rime_plum::前端選擇::指定(rime_plum::前端類型::小狼毫))
            {
                paths.weasel_user_dir = Some(frontend.用戶目錄);
            }
        }
        Host::Linux => paths.roots = vec![PathBuf::from("/usr"), PathBuf::from("/usr/local")],
    }
    let mut targets = discover_with(&paths);
    for target in &mut targets {
        match host {
            Host::Windows => windows_version(target),
            Host::Linux => debian_version(target, Path::new("/var/lib/dpkg")),
            Host::MacOS => {}
        }
        target.compiled_engine_version = prior_build_engine(&target.user_dir);
    }
    targets
}

pub fn discover_with(paths: &DiscoveryPaths) -> Vec<Target> {
    let mut targets = Vec::new();
    for root in &paths.roots {
        match paths.host {
            Host::MacOS => {
                let candidates: Vec<PathBuf> =
                    if root.extension().is_some_and(|suffix| suffix == "app") {
                        vec![root.clone()]
                    } else {
                        fs::read_dir(root)
                            .into_iter()
                            .flatten()
                            .filter_map(Result::ok)
                            .map(|entry| entry.path())
                            .collect()
                    };
                for bundle in candidates {
                    if bundle.extension().is_none_or(|suffix| suffix != "app") {
                        continue;
                    }
                    if let Some(target) = squirrel(&bundle, &paths.home) {
                        targets.push(target);
                    }
                }
            }
            Host::Windows => {
                if root.join("WeaselServer.exe").is_file() {
                    let user = paths.weasel_user_dir.clone().or_else(|| {
                        std::env::var_os("APPDATA").map(|path| PathBuf::from(path).join("Rime"))
                    });
                    if let Some(user) = user {
                        targets.push(target(
                            Frontend::Weasel,
                            root,
                            user,
                            root.join("data"),
                            root.join("WeaselDeployer.exe"),
                            "注册表安装根和 WeaselServer 文件；版本及运行态待确认",
                        ));
                    }
                }
            }
            Host::Linux => {
                let libdirs = [
                    root.join("lib"),
                    root.join("lib64"),
                    root.join("lib/x86_64-linux-gnu"),
                    root.join("lib/aarch64-linux-gnu"),
                ];
                for lib in libdirs {
                    let fcitx = lib.join("fcitx5/librime.so");
                    if fcitx.is_file() {
                        targets.push(target(
                            Frontend::Fcitx5,
                            &fcitx,
                            paths
                                .xdg_data_home
                                .clone()
                                .unwrap_or_else(|| paths.home.join(".local/share"))
                                .join("fcitx5/rime"),
                            root.join("share/rime-data"),
                            PathBuf::new(),
                            "Fcitx5 Rime 插件文件；用户目录依据 XDG_DATA_HOME，运行实例待核对",
                        ));
                    }
                }
                let ibus = [
                    root.join("libexec/ibus-engine-rime"),
                    root.join("lib/ibus-rime/ibus-engine-rime"),
                ];
                for executable in ibus {
                    if executable.is_file() {
                        targets.push(target(
                            Frontend::IBus,
                            &executable,
                            paths.home.join(".config/ibus/rime"),
                            root.join("share/rime-data"),
                            PathBuf::new(),
                            "IBus-Rime 引擎文件；HOME 默认配置路径，发行版覆盖和运行态待核对",
                        ));
                    }
                }
            }
        }
    }
    targets.sort_by(|left, right| left.installation.cmp(&right.installation));
    let mut seen = BTreeSet::new();
    targets.retain(|target| seen.insert(target.id.clone()));
    targets
}

fn target(
    frontend: Frontend,
    installation: &Path,
    user_dir: PathBuf,
    shared: PathBuf,
    tool: PathBuf,
    evidence: &str,
) -> Target {
    let installation = installation
        .canonicalize()
        .unwrap_or_else(|_| installation.to_path_buf());
    let key = format!("{frontend:?}\0{}", installation.to_string_lossy());
    Target {
        id: format!("{:x}", Sha256::digest(key.as_bytes())),
        frontend,
        installation,
        user_dir,
        shared_dir: shared.is_dir().then_some(shared),
        tool: tool.is_file().then_some(tool),
        product_version: None,
        build_version: None,
        compiled_engine_version: None,
        module_files: Vec::new(),
        evidence: evidence.into(),
        runtime_confirmed: false,
    }
}

fn prior_build_engine(user: &Path) -> Option<String> {
    let build = user.join("build");
    if !fs::symlink_metadata(&build).ok()?.is_dir() {
        return None;
    }
    let artifact = build.join("default.yaml");
    if !fs::symlink_metadata(&artifact).ok()?.is_file() {
        return None;
    }
    let yaml = bounded_text(&artifact, 1024 * 1024)?;
    match compiled_value(&yaml, "__build_info/rime_version").ok()? {
        Some(ConfigValue::String(version))
            if version.len() <= 80
                && version
                    .bytes()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
                && version
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".+-_".contains(&byte)) =>
        {
            Some(version)
        }
        _ => None,
    }
}

fn bounded_text(path: &Path, maximum: usize) -> Option<String> {
    if fs::metadata(path).ok()?.len() > maximum as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > maximum {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn package_records(status: &str, package: &str) -> Vec<(String, String)> {
    status
        .split("\n\n")
        .filter_map(|record| {
            let mut fields = std::collections::BTreeMap::new();
            for line in record.lines().filter(|line| !line.starts_with([' ', '\t'])) {
                let (key, value) = line.split_once(':')?;
                if fields.insert(key, value.trim()).is_some() {
                    return None;
                }
            }
            if fields.get("Package") != Some(&package)
                || fields.get("Status") != Some(&"install ok installed")
            {
                return None;
            }
            let architecture = *fields.get("Architecture")?;
            let version = *fields.get("Version")?;
            if version.is_empty()
                || version.chars().any(char::is_control)
                || architecture.is_empty()
                || !architecture
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                return None;
            }
            Some((architecture.into(), version.into()))
        })
        .collect()
}

fn debian_version(target: &mut Target, database: &Path) {
    let package = match target.frontend {
        Frontend::Fcitx5 => "fcitx5-rime",
        Frontend::IBus => "ibus-rime",
        _ => return,
    };
    let Some(status) = bounded_text(&database.join("status"), 32 * 1024 * 1024) else {
        return;
    };
    let mut versions = BTreeSet::new();
    for (architecture, version) in package_records(&status, package) {
        for filename in [
            format!("{package}.list"),
            format!("{package}:{architecture}.list"),
        ] {
            let Some(files) = bounded_text(&database.join("info").join(filename), 4 * 1024 * 1024)
            else {
                continue;
            };
            if files.lines().any(|file| {
                let path = Path::new(file);
                path.is_absolute()
                    && path
                        .canonicalize()
                        .is_ok_and(|path| path == target.installation)
            }) {
                versions.insert(version.clone());
            }
        }
    }
    if versions.len() == 1 {
        target.product_version = versions.into_iter().next();
        target
            .evidence
            .push_str("；版本来自 dpkg 已安装包及当前插件文件归属，运行态待确认");
    }
}

fn windows_version(target: &mut Target) {
    if target.frontend != Frontend::Weasel {
        return;
    }
    let Some(system) = std::env::var_os("SystemRoot") else {
        return;
    };
    let shell = PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let file = target.installation.join("WeaselServer.exe");
    if !shell.is_file() || !file.is_file() {
        return;
    }
    // 路径通过环境传入固定脚本，LiteralPath 不解析通配符或表达式。
    let script = "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); $v=(Get-Item -LiteralPath $env:RIME_GUI_VERSION_FILE).VersionInfo; @{ProductVersion=$v.ProductVersion; FileVersion=$v.FileVersion} | ConvertTo-Json -Compress";
    let Ok(mut output) = tempfile::tempfile() else {
        return;
    };
    let Ok(writer) = output.try_clone() else {
        return;
    };
    let Ok(mut child) = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("RIME_GUI_VERSION_FILE", file)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
    use std::io::{Seek, SeekFrom};
    if output.seek(SeekFrom::Start(0)).is_err() {
        return;
    }
    let mut bytes = Vec::new();
    if output.take(16385).read_to_end(&mut bytes).is_err() || bytes.len() > 16384 {
        return;
    }
    let Ok(metadata) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return;
    };
    let version = |key| {
        metadata
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
            .map(str::to_owned)
    };
    target.product_version = version("ProductVersion");
    target.build_version = version("FileVersion");
    if target.product_version.is_some() || target.build_version.is_some() {
        target
            .evidence
            .push_str("；版本来自所选 WeaselServer 的文件版本信息，运行态待确认");
    }
}

fn squirrel(bundle: &Path, home: &Path) -> Option<Target> {
    let contents = bundle.join("Contents");
    if !contents.join("MacOS/Squirrel").is_file() {
        return None;
    }
    let plist = contents.join("Info.plist");
    let metadata = plist_json(&plist)?;
    if metadata.get("CFBundleIdentifier")?.as_str()? != "im.rime.inputmethod.Squirrel" {
        return None;
    }
    let mut result = target(
        Frontend::Squirrel,
        bundle,
        home.join("Library/Rime"),
        contents.join("SharedSupport"),
        contents.join("MacOS/rime_deployer"),
        "鼠须管 bundle 标识及安装元数据；引擎和模块运行态待确认",
    );
    let version = |key| {
        metadata
            .get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    result.product_version = version("CFBundleShortVersionString");
    result.build_version = version("CFBundleVersion");
    for module in [
        NativeModule::Lua,
        NativeModule::Octagram,
        NativeModule::Predict,
    ] {
        for folder in [
            contents.join("Frameworks"),
            contents.join("Frameworks/rime-plugins"),
        ] {
            let file = folder.join(format!("librime-{}.dylib", module.id()));
            if file.is_file() {
                result.module_files.push((module, file));
                break;
            }
        }
    }
    Some(result)
}

fn plist_json(path: &Path) -> Option<serde_json::Value> {
    // JSON 测试夹具也经过相同的标识和版本字段核对。
    if fs::metadata(path).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    if let Ok(json) = serde_json::from_slice(&bytes) {
        return Some(json);
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    let mut output = tempfile::tempfile().ok()?;
    let mut process = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match process.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = process.kill();
                let _ = process.wait();
                return None;
            }
        }
    }
    use std::io::{Seek, SeekFrom};
    output.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    output.take(1024 * 1024 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_build_version_only_uses_an_ordinary_compiled_artifact() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("build")).unwrap();
        let path = root.path().join("build/default.yaml");
        assert!(prior_build_engine(root.path()).is_none());
        fs::write(&path, "__build_info:\n  rime_version: 1.16.0\n").unwrap();
        assert_eq!(prior_build_engine(root.path()).as_deref(), Some("1.16.0"));
        fs::write(&path, "__build_info:\n  rime_version: '未知版本'\n").unwrap();
        assert!(prior_build_engine(root.path()).is_none());
    }
    fn bundle(root: &Path, name: &str) -> PathBuf {
        let bundle = root.join(name);
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/MacOS/Squirrel"), b"").unwrap();
        fs::write(
            bundle.join("Contents/Info.plist"),
            br#"{"CFBundleIdentifier":"im.rime.inputmethod.Squirrel","CFBundleVersion":"1.1.2"}"#,
        )
        .unwrap();
        bundle
    }
    #[test]
    fn instances_sharing_user_data_keep_distinct_identity_and_unknown_runtime() {
        let workspace = tempfile::tempdir().unwrap();
        let first = bundle(workspace.path(), "First.app");
        let second = bundle(workspace.path(), "Second.app");
        let paths = DiscoveryPaths {
            host: Host::MacOS,
            home: workspace.path().join("home"),
            xdg_data_home: None,
            roots: vec![first, second],
            weasel_user_dir: None,
        };
        let targets = discover_with(&paths);
        assert_eq!(targets.len(), 2);
        assert_ne!(targets[0].id, targets[1].id);
        assert_eq!(targets[0].user_dir, targets[1].user_dir);
        assert!(
            targets
                .iter()
                .all(|target| target.tool.is_none() && !target.runtime_confirmed)
        );
        assert_eq!(targets[0].build_version.as_deref(), Some("1.1.2"));
        assert!(targets[0].product_version.is_none());
    }
    #[test]
    fn linux_plugin_evidence_and_ibus_home_override_are_independent() {
        let workspace = tempfile::tempdir().unwrap();
        let prefix = workspace.path().join("usr");
        fs::create_dir_all(prefix.join("lib/fcitx5")).unwrap();
        fs::create_dir_all(prefix.join("libexec")).unwrap();
        fs::write(prefix.join("lib/fcitx5/librime.so"), b"").unwrap();
        fs::write(prefix.join("libexec/ibus-engine-rime"), b"").unwrap();
        let paths = DiscoveryPaths {
            host: Host::Linux,
            home: workspace.path().join("home"),
            xdg_data_home: Some(workspace.path().join("xdg")),
            roots: vec![prefix],
            weasel_user_dir: None,
        };
        let targets = discover_with(&paths);
        assert_eq!(targets.len(), 2);
        assert!(
            targets
                .iter()
                .any(|target| target.frontend == Frontend::Fcitx5
                    && target.user_dir
                        == paths.xdg_data_home.as_ref().unwrap().join("fcitx5/rime"))
        );
        assert!(
            targets
                .iter()
                .any(|target| target.frontend == Frontend::IBus
                    && target.user_dir == paths.home.join(".config/ibus/rime"))
        );
        assert!(targets.iter().all(|target| !target.runtime_confirmed));
    }
    #[test]
    fn weasel_requires_server_and_preserves_missing_deployer() {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path().join("Weasel");
        fs::create_dir(&root).unwrap();
        let paths = DiscoveryPaths {
            host: Host::Windows,
            home: workspace.path().join("home"),
            xdg_data_home: None,
            roots: vec![root.clone()],
            weasel_user_dir: Some(workspace.path().join("Rime")),
        };
        assert!(discover_with(&paths).is_empty());
        fs::write(root.join("WeaselServer.exe"), b"").unwrap();
        let targets = discover_with(&paths);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].frontend, Frontend::Weasel);
        assert_eq!(Some(&targets[0].user_dir), paths.weasel_user_dir.as_ref());
        assert!(targets[0].tool.is_none());
        assert!(!targets[0].runtime_confirmed);
    }

    #[test]
    fn dpkg_version_requires_installed_status_and_exact_plugin_ownership() {
        let workspace = tempfile::tempdir().unwrap();
        let executable = workspace.path().join("ibus-engine-rime");
        fs::write(&executable, b"").unwrap();
        let database = workspace.path().join("dpkg");
        fs::create_dir_all(database.join("info")).unwrap();
        let status = "Package: ibus-rime\nStatus: install ok installed\nArchitecture: amd64\nVersion: 1.5.1-1\n";
        fs::write(database.join("status"), status).unwrap();
        fs::write(database.join("info/ibus-rime.list"), "/unrelated/plugin").unwrap();
        let mut selected = target(
            Frontend::IBus,
            &executable,
            workspace.path().join("user"),
            PathBuf::new(),
            PathBuf::new(),
            "fixture",
        );
        debian_version(&mut selected, &database);
        assert!(selected.product_version.is_none());
        fs::write(
            database.join("info/ibus-rime.list"),
            executable.to_str().unwrap(),
        )
        .unwrap();
        debian_version(&mut selected, &database);
        assert_eq!(selected.product_version.as_deref(), Some("1.5.1-1"));
        assert!(!selected.runtime_confirmed);
        assert!(
            package_records(
                &status.replace("install ok installed", "deinstall ok config-files"),
                "ibus-rime"
            )
            .is_empty()
        );
        assert!(package_records(&format!("{status}Version: other\n"), "ibus-rime").is_empty());
    }

    #[test]
    fn corrupt_or_other_bundle_is_not_a_squirrel_instance() {
        let workspace = tempfile::tempdir().unwrap();
        let entry = bundle(workspace.path(), "Other.app");
        fs::write(entry.join("Contents/Info.plist"), b"invalid").unwrap();
        assert!(squirrel(&entry, workspace.path()).is_none());
    }
}
