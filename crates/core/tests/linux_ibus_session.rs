//! 显式启用的 IBus 实机会话回归；只允许 runner 创建的隔离目录。

#![cfg(target_os = "linux")]

use rime_gui_core::{
    config::{ConfigTarget, Frontend},
    config_yaml::ConfigValue,
    deployment_observation::{BuildObservation, Observation},
    frontend_discovery,
    ibus_settings::IbusSettings,
};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const FILE: &str = "ibus_rime.custom.yaml";

fn isolated_root() -> PathBuf {
    let root = PathBuf::from(env::var_os("RIME_GUI_LINUX_TEST_ROOT").expect("缺少隔离测试根目录"));
    assert!(root.is_absolute() && root.parent().is_some());
    let metadata = fs::symlink_metadata(&root).expect("隔离根目录必须已存在");
    assert!(metadata.is_dir() && !metadata.is_symlink());
    assert_eq!(metadata.mode() & 0o077, 0, "隔离目录不能向其他账号开放");
    assert_eq!(root.canonicalize().unwrap(), root);
    let uid = fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    assert_ne!(uid, 0, "实机会话验证不能以 root 运行");
    assert_eq!(metadata.uid(), uid);
    let marker = root.join(".rime-gui-linux-test-root");
    let metadata = fs::symlink_metadata(&marker).expect("缺少隔离目录标记");
    assert!(metadata.is_file() && !metadata.is_symlink());
    assert_eq!(metadata.uid(), uid);
    assert_eq!(metadata.len(), b"isolated-linux-session\n".len() as u64);
    assert_eq!(fs::read(marker).unwrap(), b"isolated-linux-session\n");
    for name in [
        "HOME",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR",
        "TMPDIR",
    ] {
        let path = PathBuf::from(env::var_os(name).unwrap_or_else(|| panic!("缺少 {name}")));
        assert!(path.is_absolute(), "{name} 必须为绝对路径");
        let canonical = path.canonicalize().unwrap();
        assert!(canonical.starts_with(&root) && canonical != root);
        assert!(canonical.is_dir());
        assert_eq!(fs::metadata(canonical).unwrap().uid(), uid);
    }
    assert!(env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some());
    root
}

fn read_output(file: &mut fs::File) -> String {
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes).unwrap();
    assert!(bytes.len() <= 1024 * 1024, "菜单驱动输出超限");
    String::from_utf8(bytes).expect("菜单驱动输出需要 UTF-8")
}

fn menu_deploy(root: &Path, expected: bool, deadline: Instant) {
    let driver =
        PathBuf::from(env::var_os("RIME_GUI_LINUX_IBUS_DRIVER").expect("缺少真实 IBus 菜单驱动"));
    assert!(driver.is_absolute());
    assert_eq!(driver.canonicalize().unwrap(), driver);
    let metadata = fs::symlink_metadata(&driver).unwrap();
    assert!(metadata.is_file() && !metadata.is_symlink());
    let mut stdout = tempfile::tempfile_in(root).unwrap();
    let mut stderr = tempfile::tempfile_in(root).unwrap();
    let mut child = Command::new("/usr/bin/python3")
        .arg(&driver)
        .args([
            "--expected",
            if expected { "true" } else { "false" },
            "--deploy",
        ])
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().unwrap())
        .stderr(stderr.try_clone().unwrap())
        .spawn()
        .expect("无法启动真实 IBus 菜单驱动");
    let timeout = (Instant::now() + Duration::from_secs(30)).min(deadline);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < timeout => thread::sleep(Duration::from_millis(20)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "真实 IBus 菜单驱动超时或中断：{result:?}\n{}",
                    read_output(&mut stderr)
                );
            }
        }
    };
    let output = read_output(&mut stdout);
    assert!(
        status.success(),
        "菜单驱动失败：{}",
        read_output(&mut stderr)
    );
    let evidence: serde_json::Value =
        serde_json::from_str(output.lines().last().expect("菜单驱动没有返回输入证据"))
            .expect("菜单驱动最后一行需要 JSON 证据");
    assert_eq!(
        evidence.get("ok").and_then(|value| value.as_bool()),
        Some(true)
    );
    println!("IBus 菜单同路径与输入协议证据：{evidence}");
    assert!(Instant::now() < deadline, "IBus 实机测试超过总期限");
}

struct DirectoryPermissions {
    path: PathBuf,
    original: fs::Permissions,
}

impl DirectoryPermissions {
    fn read_only(path: &Path) -> Self {
        let guard = Self {
            path: path.into(),
            original: fs::metadata(path).unwrap().permissions(),
        };
        fs::set_permissions(path, fs::Permissions::from_mode(0o500)).unwrap();
        guard
    }
}

impl Drop for DirectoryPermissions {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, self.original.clone());
    }
}

#[test]
#[ignore = "需要 run-linux-sessions.sh 创建的真实 IBus 隔离会话"]
fn installed_ibus_menu_deploy_and_transaction_recovery() {
    if env::var("RIME_GUI_LINUX_IBUS_TEST").as_deref() != Ok("1") {
        eprintln!("未启用隔离 IBus 实机会话测试");
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(120);
    let root = isolated_root();
    let expected_user = PathBuf::from(env::var_os("HOME").unwrap())
        .join(".config/ibus/rime")
        .canonicalize()
        .expect("runner 尚未准备 IBus 用户目录");
    assert!(expected_user.starts_with(&root));
    let targets: Vec<_> = frontend_discovery::discover()
        .into_iter()
        .filter(|target| target.frontend == Frontend::IBus)
        .collect();
    assert_eq!(targets.len(), 1, "需要唯一可核对的 IBus 安装实例");
    let target = &targets[0];
    assert_eq!(target.user_dir.canonicalize().unwrap(), expected_user);
    assert!(target.product_version.is_some(), "IBus 包版本归属未确认");
    assert!(target.evidence.contains("dpkg"));
    assert!(!target.runtime_confirmed, "发现证据不能升级为运行态确认");
    let custom = expected_user.join(FILE);
    assert!(!custom.exists(), "测试仅接受尚无前端覆盖的全新目录");
    // 用户库是目录；顶层 .bin 属于 librime 会移入 trash 的旧编译缓存。
    let protected_directory = expected_user.join("rime-gui-protected.userdb");
    fs::create_dir(&protected_directory).unwrap();
    let protected = protected_directory.join("test-record");
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&protected)
        .unwrap()
        .write_all(b"protected-user-data")
        .unwrap();
    let settings = IbusSettings::open(
        target,
        &root.join("ibus-transaction-state"),
        Path::new("/usr/bin/rime_deployer"),
    )
    .expect("无法打开真实包归属的 IBus 配置");
    let current = settings.preedit().unwrap();
    assert!(current.effective);
    assert_eq!(current.explicit, None);
    let bound =
        ConfigTarget::new(settings.store(), Frontend::IBus, "luna_pinyin", &target.id).unwrap();

    // 外部改写必须拒绝陈旧预览；只删除本测试自己创建的合成覆盖。
    let preview = settings.preview_preedit(Some(false)).unwrap();
    let external = b"# external conflict\npatch:\n  custom/key: true\n";
    fs::write(&custom, external).unwrap();
    assert!(settings.apply(preview).is_err());
    assert_eq!(fs::read(&custom).unwrap(), external);
    fs::remove_file(&custom).unwrap();

    // 普通账户的目录写权限被撤销后，恢复权限并显式恢复事务才能继续。
    let preview = settings.preview_preedit(Some(false)).unwrap();
    {
        let _permissions = DirectoryPermissions::read_only(&expected_user);
        assert!(settings.apply(preview).is_err());
        assert!(!custom.exists());
    }
    settings.store().recover().expect("权限恢复后无法恢复事务");
    assert!(!custom.exists());

    let mut source_second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for expected in [false, true] {
        let observation = BuildObservation::capture_frontend(
            &bound,
            BTreeMap::from([("style/inline_preedit".into(), ConfigValue::Bool(expected))]),
        )
        .unwrap();
        assert_eq!(observation.observe(&bound).unwrap(), Observation::Pending);
        settings
            .apply(settings.preview_preedit(Some(expected)).unwrap())
            .unwrap();
        // librime 的依赖时间只保留整数秒；只让隔离用例的独立动作具有不同时间。
        source_second += 1;
        fs::File::open(&custom)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(source_second))
            .unwrap();
        assert_eq!(settings.preedit().unwrap().explicit, Some(expected));
        menu_deploy(&root, expected, deadline);
        assert_eq!(
            observation.observe(&bound).unwrap(),
            Observation::CompatibleArtifact,
            "菜单动作后没有观察到本次值相容的新产物"
        );
    }

    let initial = settings.store().initial().unwrap().unwrap();
    settings
        .apply(settings.preview_restore(&initial.id).unwrap())
        .unwrap();
    let inherited = settings.preedit().unwrap();
    assert!(inherited.effective);
    assert_eq!(inherited.explicit, None);
    assert!(!custom.exists(), "初始恢复必须恢复为无覆盖状态");
    // 恢复前后有效值同为 true，不能要求产物字节必变；另验菜单与输入信号。
    menu_deploy(&root, true, deadline);
    assert_eq!(fs::read(protected).unwrap(), b"protected-user-data");
    println!(
        "IBus 包 {}；独立试编译引擎 {}；隔离事务、拒绝写入与菜单路径恢复通过",
        target.product_version.as_deref().unwrap(),
        settings.engine_version()
    );
}
