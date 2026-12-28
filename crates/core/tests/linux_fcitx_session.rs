//! 显式启用的 Fcitx5 实机会话验证；外部 runner 负责创建并销毁隔离会话。
#![cfg(target_os = "linux")]

use rime_gui_core::{
    config::{ConfigTarget, Frontend},
    config_store::{Change, Store},
    config_yaml::{ConfigValue, PatchEdit, compiled_value, edit_patch, patch_value},
    deployment::DeploymentResult,
    fcitx_deploy::{FcitxDeployment, GdbusTransport, SessionTransport},
    frontend_discovery,
};
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PATCH: &str = "default.custom.yaml";
const LIMIT: usize = 1024 * 1024;

fn isolated_directory(name: &str, root: &Path) -> PathBuf {
    let path = PathBuf::from(env::var_os(name).unwrap_or_else(|| panic!("缺少 {name}")));
    assert!(path.is_absolute(), "{name} 必须使用绝对路径");
    assert_eq!(path.canonicalize().unwrap(), path, "{name} 不允许链接");
    assert!(
        path != root && path.starts_with(root),
        "{name} 超出隔离目录"
    );
    assert!(path.is_dir());
    assert_eq!(
        fs::metadata(&path).unwrap().uid(),
        fs::metadata(root).unwrap().uid()
    );
    path
}

fn read_artifact(path: &Path) -> Option<(Vec<u8>, SystemTime)> {
    let metadata = fs::symlink_metadata(path).ok()?;
    assert!(metadata.is_file() && !metadata.is_symlink());
    assert!(metadata.len() <= LIMIT as u64, "编译产物超过验证上限");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .unwrap()
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() <= LIMIT, "读取期间产物超过验证上限");
    Some((bytes, metadata.modified().unwrap()))
}

fn page_size(bytes: &[u8]) -> Option<ConfigValue> {
    compiled_value(std::str::from_utf8(bytes).ok()?, "menu/page_size")
        .ok()
        .flatten()
}

/// 测试用 default.yaml 观察：新内容、产物时间非递减及有效值同时成立。
/// 不与请求瞬间的纳秒时间比较，避免文件系统时间粒度造成误判；不改变产品观察逻辑。
fn wait_for_artifact(
    path: &Path,
    before: &[u8],
    baseline_modified: SystemTime,
    expected: i64,
    deadline: Instant,
) {
    while Instant::now() < deadline {
        if let Some((bytes, modified)) = read_artifact(path)
            && modified >= baseline_modified
            && bytes != before
            && page_size(&bytes) == Some(ConfigValue::Integer(expected))
        {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let current = read_artifact(path);
    let diagnostic = current
        .as_ref()
        .map(|(bytes, modified)| (page_size(bytes), modified, bytes.as_slice() != before));
    panic!(
        "未得到新的 page_size={expected} 产物；当前(值,mtime,内容改变)={diagnostic:?}，基线mtime={baseline_modified:?}；不得标记生效"
    );
}

fn session_log(root: &Path) -> Option<PathBuf> {
    let log = PathBuf::from(env::var_os("RIME_GUI_LINUX_FCITX_LOG")?);
    assert!(log.is_absolute() && log.starts_with(root));
    assert_eq!(log.canonicalize().unwrap(), log);
    let metadata = fs::symlink_metadata(&log).unwrap();
    assert!(metadata.is_file() && !metadata.is_symlink());
    Some(log)
}

fn wait_for_log(log: &Path, offset: u64, needles: &[&str], deadline: Instant) {
    loop {
        let mut file = fs::File::open(log).unwrap();
        assert!(
            file.metadata().unwrap().len() >= offset,
            "观察期间日志被截断"
        );
        file.seek(SeekFrom::Start(offset)).unwrap();
        let mut bytes = Vec::new();
        file.take(16 * LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .unwrap();
        assert!(bytes.len() <= 16 * LIMIT, "本次日志超过验证上限");
        if String::from_utf8_lossy(&bytes)
            .lines()
            .any(|line| needles.iter().all(|needle| line.contains(needle)))
        {
            return;
        }
        assert!(Instant::now() < deadline, "缺少本次日志证据：{needles:?}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn reload_rime(owner: &str, root: &Path) {
    let mut output = tempfile::tempfile_in(root).unwrap();
    let mut child = Command::new("/usr/bin/gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            owner,
            "--object-path",
            "/controller",
            "--method",
            "org.fcitx.Fcitx.Controller1.ReloadAddonConfig",
            "rime",
        ])
        .stdin(Stdio::null())
        .stdout(output.try_clone().unwrap())
        .stderr(output.try_clone().unwrap())
        .spawn()
        .unwrap();
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "ReloadAddonConfig 请求未受理");
            break;
        }
        if started.elapsed() >= Duration::from_secs(2) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("ReloadAddonConfig 超过2秒，不能记为受理");
        }
        thread::sleep(Duration::from_millis(10));
    }
    output.seek(SeekFrom::Start(0)).unwrap();
    let mut bytes = Vec::new();
    output.take(4097).read_to_end(&mut bytes).unwrap();
    assert!(bytes.len() <= 4096, "配置重读输出超过上限");
    assert_eq!(std::str::from_utf8(&bytes).unwrap().trim(), "()");
}

fn save(store: &Store, bytes: Vec<u8>) {
    let path = store.root().join(PATCH);
    let previous_second = fs::metadata(&path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let current_second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let before = store.read(&[PATCH.into()]).unwrap().files[PATCH].clone();
    store
        .apply(&[Change {
            file: PATCH.into(),
            before,
            after: Some(bytes),
        }])
        .unwrap();
    // librime 的依赖时间按整数秒比较；仅在隔离测试中区分独立动作，不用 sleep 猜测。
    // 产品仍将同秒修改但没有新产物的情况保留为未知，不绕过实际产物观察。
    let next_second = previous_second
        .max(current_second)
        .checked_add(1)
        .expect("测试源文件时间超过范围");
    fs::File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(next_second))
        .unwrap();
}

struct RestoreSource<'a> {
    store: &'a Store,
    original: Vec<u8>,
}

impl Drop for RestoreSource<'_> {
    fn drop(&mut self) {
        // 失败也尝试恢复源文件；运行态恢复仍由成功的再次部署验证，不能据此宣称完成。
        let Ok(snapshot) = self.store.read(&[PATCH.into()]) else {
            eprintln!("读取失败，隔离源配置需由 runner 清理");
            return;
        };
        let before = snapshot.files[PATCH].clone();
        if before.as_deref() != Some(self.original.as_slice()) {
            let result = self.store.apply(&[Change {
                file: PATCH.into(),
                before,
                after: Some(self.original.clone()),
            }]);
            if let Err(error) = result {
                eprintln!("隔离源配置恢复失败：{error}");
            }
        }
    }
}

fn isolated_root() -> PathBuf {
    let root = PathBuf::from(env::var_os("RIME_GUI_LINUX_TEST_ROOT").expect("缺少隔离根目录"));
    assert!(root.is_absolute() && root.parent().is_some());
    assert_eq!(root.canonicalize().unwrap(), root, "隔离根目录不允许链接");
    assert_eq!(
        fs::read(root.join(".rime-gui-linux-test-root")).unwrap(),
        b"isolated-linux-session\n"
    );
    let uid = fs::metadata("/proc/self").unwrap().uid();
    assert_ne!(uid, 0, "真实会话验证必须使用普通用户");
    assert_eq!(fs::metadata(&root).unwrap().uid(), uid);
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        isolated_directory(name, &root);
    }
    isolated_directory("XDG_DATA_HOME", &root);
    isolated_directory("XDG_STATE_HOME", &root);
    root
}

#[test]
#[ignore = "需要 run-linux-sessions.sh 创建的真实 Fcitx5 隔离会话"]
fn discovered_fcitx_session_binds_and_deploys_only_its_isolated_directory() {
    if env::var("RIME_GUI_LINUX_FCITX_TEST").as_deref() != Ok("1") {
        eprintln!("未启用真实 Fcitx5 会话测试；此返回不作为实机验收证据");
        return;
    }
    let started = Instant::now();
    let deadline = started + Duration::from_secs(80);
    let root = isolated_root();
    let data = isolated_directory("XDG_DATA_HOME", &root);
    let state = isolated_directory("XDG_STATE_HOME", &root);
    assert!(
        !env::var("DBUS_SESSION_BUS_ADDRESS")
            .unwrap_or_default()
            .is_empty()
    );

    let targets = frontend_discovery::discover()
        .into_iter()
        .filter(|target| target.frontend == Frontend::Fcitx5)
        .collect::<Vec<_>>();
    assert_eq!(targets.len(), 1, "实机 runner 必须提供唯一 Fcitx5 插件");
    let discovered = &targets[0];
    assert!(
        discovered.product_version.is_some(),
        "必须核对已安装包版本及插件归属"
    );
    assert!(discovered.evidence.contains("dpkg 已安装包"));
    assert!(!discovered.runtime_confirmed);
    assert_eq!(discovered.user_dir, data.join("fcitx5/rime"));
    assert_eq!(
        discovered.user_dir.canonicalize().unwrap(),
        discovered.user_dir
    );
    let store = Store::open(&discovered.user_dir, state.join("rime-gui-fcitx-session")).unwrap();
    let target =
        ConfigTarget::new(&store, Frontend::Fcitx5, "luna_pinyin", &discovered.id).unwrap();
    let original = store.read(&[PATCH.into()]).unwrap().files[PATCH]
        .clone()
        .expect("runner 必须提供初始补丁");
    assert_eq!(
        patch_value(std::str::from_utf8(&original).unwrap(), "menu/page_size").unwrap(),
        Some(ConfigValue::Integer(5))
    );
    let _restore = RestoreSource {
        store: &store,
        original: original.clone(),
    };
    let build = store.root().join("build");
    let artifact = build.join("default.yaml");
    let initial_deadline = (Instant::now() + Duration::from_secs(25)).min(deadline);
    loop {
        if let Some((bytes, _)) = read_artifact(&artifact)
            && page_size(&bytes) == Some(ConfigValue::Integer(5))
        {
            break;
        }
        assert!(
            Instant::now() < initial_deadline,
            "初始部署未完成，不进入修改阶段"
        );
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(build.canonicalize().unwrap(), build, "build 不允许链接");

    let timeout = Duration::from_secs(3);
    let wrong_directory = root.join("wrong-directory");
    fs::create_dir_all(&wrong_directory).unwrap();
    let wrong_store = Store::open(&wrong_directory, state.join("wrong-directory-state")).unwrap();
    let wrong_target = ConfigTarget::new(
        &wrong_store,
        Frontend::Fcitx5,
        "luna_pinyin",
        &discovered.id,
    )
    .unwrap();
    let reason = GdbusTransport::connect(&wrong_target, discovered, timeout)
        .err()
        .expect("必须拒绝错误目录");
    eprintln!("错误目录已拒绝：{reason}");

    let fake_plugin = root.join("unmapped-plugin.so");
    fs::write(&fake_plugin, b"not a loaded plugin").unwrap();
    let mut wrong_plugin = discovered.clone();
    wrong_plugin.installation = fake_plugin;
    let reason = GdbusTransport::connect(&target, &wrong_plugin, timeout)
        .err()
        .expect("必须拒绝未加载的插件");
    eprintln!("错误插件已拒绝：{reason}");

    let mut transport = GdbusTransport::connect(&target, discovered, timeout).unwrap();
    let evidence = transport.inspect().unwrap();
    assert_eq!(evidence.instance, discovered.id);
    assert_eq!(evidence.directory, store.root());
    assert_eq!(evidence.input_signature, "sv");
    assert!(evidence.output_signature.is_empty());
    eprintln!(
        "已核对安装版本 {:?}、唯一会话 {} 及实际插件映像",
        discovered.product_version, evidence.unique_owner
    );
    let log = session_log(&root);
    if let Some(log) = &log {
        let reloaded = edit_patch(
            Some(std::str::from_utf8(&original).unwrap()),
            "menu/page_size",
            &PatchEdit::Set(ConfigValue::Integer(6)),
        )
        .unwrap()
        .unwrap()
        .into_bytes();
        let (before, baseline_modified) = read_artifact(&artifact).unwrap();
        let offset = fs::metadata(log).unwrap().len();
        save(&store, reloaded);
        reload_rime(&evidence.unique_owner, &root);
        wait_for_log(log, offset, &["Rime Start (fullcheck: 0)"], deadline);
        // 非完整维护可以跳过更新；只记录观察结果，不能预设它必改或必不改产物。
        let reload_deadline = (Instant::now() + Duration::from_secs(2)).min(deadline);
        let mut updated = false;
        while Instant::now() < reload_deadline {
            if let Some((bytes, modified)) = read_artifact(&artifact)
                && modified >= baseline_modified
                && bytes != before
                && page_size(&bytes) == Some(ConfigValue::Integer(6))
            {
                updated = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let current = read_artifact(&artifact).unwrap().0;
        assert!(matches!(
            page_size(&current),
            Some(ConfigValue::Integer(5 | 6))
        ));
        eprintln!(
            "ReloadAddonConfig 本轮 fullcheck=0；两秒观察窗口内{}，不将重读记为专用部署",
            if updated {
                "已得到新6产物"
            } else {
                "仍为原5产物"
            }
        );
    } else {
        eprintln!("未设置 RIME_GUI_LINUX_FCITX_LOG，未验证配置重读与专用部署的对照");
    }
    let mut deployment = FcitxDeployment::new(target.clone(), transport).unwrap();
    let changed = edit_patch(
        Some(std::str::from_utf8(&original).unwrap()),
        "menu/page_size",
        &PatchEdit::Set(ConfigValue::Integer(7)),
    )
    .unwrap()
    .unwrap()
    .into_bytes();

    for (source, expected) in [(changed, 7), (original.clone(), 5)] {
        assert!(Instant::now() < deadline, "部署前已达到验证时限");
        let (before, baseline_modified) = read_artifact(&artifact).unwrap();
        save(&store, source);
        let deploy_offset = log.as_ref().map(|path| fs::metadata(path).unwrap().len());
        assert!(
            matches!(
                deployment.request_target(&target),
                DeploymentResult::Accepted
            ),
            "{}",
            deployment.diagnostic
        );
        wait_for_artifact(&artifact, &before, baseline_modified, expected, deadline);
        if let (Some(log), Some(offset)) = (&log, deploy_offset) {
            wait_for_log(log, offset, &["Rime Start (fullcheck: 1)"], deadline);
            eprintln!("本轮专用部署日志已核对 fullcheck=1");
        }
        eprintln!("专用部署已受理，新 default.yaml 的 page_size={expected}；运行态保持待确认");
        if expected == 7 {
            if let Some(log) = &log {
                let offset = fs::metadata(log).unwrap().len();
                // 仅注入合成源；必须读到本次解析失败日志，不能按固定等待时间猜测失败。
                save(
                    &store,
                    b"patch:\n  \"menu/page_size\": 9\n  broken: [\n".to_vec(),
                );
                assert!(
                    matches!(
                        deployment.request_target(&target),
                        DeploymentResult::Accepted
                    ),
                    "{}",
                    deployment.diagnostic
                );
                wait_for_log(log, offset, &["Error parsing YAML", PATCH], deadline);
                if let Some((bytes, _)) = read_artifact(&artifact) {
                    assert_ne!(page_size(&bytes), Some(ConfigValue::Integer(9)));
                }
                eprintln!("专用请求受理后，本次合成补丁解析失败；产物不满足预期9，拒绝确认成功");
                // 坏补丁可能被忽略并生成默认5；先修复为9，避免把无内容变化的5冒充新恢复产物。
                let repaired = edit_patch(
                    Some(std::str::from_utf8(&original).unwrap()),
                    "menu/page_size",
                    &PatchEdit::Set(ConfigValue::Integer(9)),
                )
                .unwrap()
                .unwrap()
                .into_bytes();
                let (before, baseline_modified) = read_artifact(&artifact).unwrap();
                save(&store, repaired);
                assert!(
                    matches!(
                        deployment.request_target(&target),
                        DeploymentResult::Accepted
                    ),
                    "{}",
                    deployment.diagnostic
                );
                wait_for_artifact(&artifact, &before, baseline_modified, 9, deadline);
                eprintln!("源解析故障已修复，新产物为9；继续恢复原始5并再次部署");
            } else {
                eprintln!("未设置 RIME_GUI_LINUX_FCITX_LOG，未执行受理后源解析失败分支");
            }
        }
    }
    assert_eq!(
        store.read(&[PATCH.into()]).unwrap().files[PATCH].as_deref(),
        Some(original.as_slice())
    );
    assert!(!discovered.runtime_confirmed);
    assert!(started.elapsed() < Duration::from_secs(90));
}

#[test]
#[ignore = "需要 run-linux-sessions.sh 创建的普通用户隔离目录"]
fn missing_private_bus_rejects_deployment_without_changing_sources() {
    if env::var("RIME_GUI_LINUX_FCITX_NO_BUS_TEST").as_deref() != Ok("1") {
        eprintln!("未启用无总线实机测试；此返回不作为实机验收证据");
        return;
    }
    let root = isolated_root();
    assert_eq!(
        env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(),
        format!("unix:path={}", root.join("nonexistent-bus").display())
    );
    assert!(!root.join("nonexistent-bus").exists());
    let targets = frontend_discovery::discover()
        .into_iter()
        .filter(|target| target.frontend == Frontend::Fcitx5)
        .collect::<Vec<_>>();
    assert_eq!(targets.len(), 1);
    let discovered = &targets[0];
    assert!(discovered.product_version.is_some());
    assert_eq!(
        discovered.user_dir,
        isolated_directory("XDG_DATA_HOME", &root).join("fcitx5/rime")
    );
    let state = isolated_directory("XDG_STATE_HOME", &root);
    let store = Store::open(&discovered.user_dir, state.join("rime-gui-no-bus")).unwrap();
    let target =
        ConfigTarget::new(&store, Frontend::Fcitx5, "luna_pinyin", &discovered.id).unwrap();
    let before = store.read(&[PATCH.into()]).unwrap().files[PATCH].clone();
    let reason = GdbusTransport::connect(&target, discovered, Duration::from_millis(750))
        .err()
        .expect("不存在的私有总线必须拒绝部署");
    assert_eq!(store.read(&[PATCH.into()]).unwrap().files[PATCH], before);
    assert!(!discovered.runtime_confirmed);
    eprintln!("私有总线不可用，已拒绝且源文件未变：{reason}");
}
