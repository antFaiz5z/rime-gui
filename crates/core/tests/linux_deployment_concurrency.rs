//! 显式启用的 Linux 部署并发与恢复验证。
#![cfg(target_os = "linux")]

use rime_gui_core::{
    config::{ChangePlan, ConfigTarget, Field, Frontend, Scope},
    config_engine::{EngineCompiler, EngineIdentity},
    config_store::Store,
    config_yaml::PatchEdit,
    deployment::{
        DeploymentAdapter, DeploymentBook, DeploymentResult, DeploymentStatus, DeploymentTicket,
    },
};
use std::{
    collections::BTreeMap, env, fs, os::unix::fs::MetadataExt, path::PathBuf, time::Duration,
};

const CUSTOM: &str = "luna_pinyin.custom.yaml";
const SCHEMA: &str = "luna_pinyin.schema.yaml";

fn isolated_root() -> PathBuf {
    let root = PathBuf::from(env::var_os("RIME_GUI_LINUX_TEST_ROOT").expect("缺少隔离根目录"));
    assert!(root.is_absolute() && root.is_dir() && !root.is_symlink());
    assert_eq!(root.canonicalize().unwrap(), root);
    assert_eq!(
        fs::metadata(&root).unwrap().uid(),
        fs::metadata("/proc/self").unwrap().uid()
    );
    assert_ne!(
        fs::metadata(&root).unwrap().uid(),
        0,
        "不能以 root 执行实机会话验证"
    );
    assert_eq!(
        fs::read(root.join(".rime-gui-linux-test-root")).unwrap(),
        b"isolated-linux-session\n"
    );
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
        assert_eq!(path.canonicalize().unwrap(), path);
        assert!(
            path.starts_with(&root) && path != root && path.is_dir(),
            "{name} 不在隔离目录"
        );
    }
    root
}

#[derive(Default)]
struct Adapter {
    calls: usize,
}

impl DeploymentAdapter for Adapter {
    fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
        self.calls += 1;
        DeploymentResult::Accepted
    }
}

fn plan(
    store: &Store,
    target: ConfigTarget,
    value: i64,
    compiler: &EngineCompiler,
    identity: &EngineIdentity,
) -> rime_gui_core::config::ValidatedPlan {
    let mut change = ChangePlan::capture(
        store,
        target,
        &[CUSTOM.into(), "default.custom.yaml".into()],
    )
    .unwrap();
    change
        .edit(
            Scope::Schema,
            &Field {
                path: "menu/page_size".into(),
                component: "menu".into(),
                inherits_global: true,
            },
            &PatchEdit::Set(rime_gui_core::config_yaml::ConfigValue::Integer(value)),
        )
        .unwrap();
    let sources = BTreeMap::from([(
        SCHEMA.into(),
        "schema:\n  schema_id: luna_pinyin\n  name: Test\nmenu:\n  page_size: 5\n".into(),
    )]);
    change.try_compile(compiler, identity, &sources).unwrap()
}

#[test]
#[ignore = "需要 run-linux-sessions.sh 创建的 Linux 隔离目录与试编译工具"]
fn isolated_linux_deployment_preserves_new_drafts_across_conflicts_and_stale_tasks() {
    if env::var("RIME_GUI_LINUX_CONCURRENCY_TEST").as_deref() != Ok("1") {
        eprintln!("未启用 Linux 部署并发实机验证");
        return;
    }
    let root = isolated_root();
    let data = PathBuf::from(env::var_os("XDG_DATA_HOME").unwrap()).join("fcitx5/rime");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join(CUSTOM), b"patch:\n  menu/page_size: 5\n").unwrap();
    fs::write(
        data.join(SCHEMA),
        b"schema:\n  schema_id: luna_pinyin\n  name: Test\nmenu:\n  page_size: 5\n",
    )
    .unwrap();
    fs::write(
        data.join("default.custom.yaml"),
        b"patch:\n  menu/page_size: 5\n",
    )
    .unwrap();
    let state = PathBuf::from(env::var_os("XDG_STATE_HOME").unwrap()).join("rime-gui-concurrency");
    let store = Store::open(&data, &state).unwrap();
    assert!(
        Store::open(&data, state.join("second")).is_err(),
        "共享目录必须独占"
    );
    let target = ConfigTarget::new(&store, Frontend::IBus, "luna_pinyin", "ibus-real").unwrap();
    let switched =
        ConfigTarget::new(&store, Frontend::Fcitx5, "luna_pinyin", "fcitx-real").unwrap();
    let executable = PathBuf::from(env::var_os("RIME_GUI_TEST_DEPLOYER").expect("缺少真实部署器"));
    let version = env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap();
    let identity = EngineIdentity {
        version: version.clone(),
        modules: Vec::new(),
    };
    let compiler =
        EngineCompiler::new(executable, identity.clone(), Duration::from_secs(6)).unwrap();
    let mut book = DeploymentBook::default();
    let mut adapter = Adapter::default();

    book.apply(
        &store,
        plan(&store, target.clone(), 7, &compiler, &identity),
    )
    .unwrap();
    let saved = fs::read(data.join(CUSTOM)).unwrap();
    fs::write(data.join(CUSTOM), b"patch:\n  menu/page_size: 9\n").unwrap();
    assert!(
        book.request_saved(&store, &target, &mut adapter).is_err(),
        "外部修改必须阻断部署"
    );
    assert_eq!(adapter.calls, 0);
    assert_eq!(
        fs::read(data.join(CUSTOM)).unwrap(),
        b"patch:\n  menu/page_size: 9\n"
    );
    assert_eq!(book.status(&target), Some(DeploymentStatus::Unknown));

    fs::write(data.join(CUSTOM), &saved).unwrap();
    let ticket = book.request_saved(&store, &target, &mut adapter).unwrap();
    book.complete(&ticket, DeploymentResult::Unknown);
    assert!(
        !book.automatic_allowed(&target, 0),
        "未知结果后必须暂停自动部署"
    );
    assert!(
        book.request_saved(&store, &switched, &mut adapter).is_err(),
        "切换实例不能复用旧任务"
    );

    // 新草稿产生后，迟到的旧任务不能覆盖它。
    book.apply(
        &store,
        plan(&store, target.clone(), 11, &compiler, &identity),
    )
    .unwrap();
    let current = fs::read(data.join(CUSTOM)).unwrap();
    assert!(!book.complete(
        &ticket,
        DeploymentResult::Confirmed {
            observed_yaml: "menu:\n  page_size: 7\n".into()
        }
    ));
    assert_eq!(fs::read(data.join(CUSTOM)).unwrap(), current);

    let maintenance = book.pause_for_maintenance(&target).unwrap();
    assert!(
        book.request_saved(&store, &target, &mut adapter).is_err(),
        "维护期间不能启动旧部署"
    );
    assert!(!book.automatic_allowed(&target, book.draft_generation(&target)));
    book.cancel_maintenance(maintenance).unwrap();
    println!(
        "Linux 隔离部署并发：目录锁、外部冲突、实例切换、未知暂停和迟到任务保护通过，根目录={}",
        root.display()
    );
}
