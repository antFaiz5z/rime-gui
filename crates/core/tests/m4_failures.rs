//! M4 公共接口失败矩阵，全部输入位于临时目录，学习库字节单独核对。

use rime_gui_core::{
    config_engine::{EngineCompiler, EngineIdentity},
    config_store::{Change, ResourceUpdate, Store, StoreError},
    recipe_staging::{self, PlannedFile, RecipePlan},
    resource_manifest::Manifest,
    resource_plan::{self, Plan},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    time::Duration,
};

fn manifest() -> Manifest {
    Manifest {
        version: 1,
        target: "fixture".into(),
        resources: BTreeMap::new(),
        files: BTreeMap::new(),
        patches: Vec::new(),
    }
}

fn fixture() -> (tempfile::TempDir, Store) {
    let workspace = tempfile::tempdir().unwrap();
    let user = workspace.path().join("user");
    fs::create_dir(&user).unwrap();
    fs::write(user.join("personal.userdb"), b"learning-bytes").unwrap();
    let store = Store::open(&user, workspace.path().join("state")).unwrap();
    (workspace, store)
}

fn learning_unchanged(store: &Store) {
    assert_eq!(
        fs::read(store.root().join("personal.userdb")).unwrap(),
        b"learning-bytes"
    );
}

#[test]
fn incomplete_dependency_and_staged_digest_failure_never_write_target() {
    let (_workspace, store) = fixture();
    assert!(
        recipe_staging::prepare_checkouts(
            "luna-pinyin",
            &BTreeMap::new(),
            store.root(),
            resource_plan::digest
        )
        .is_err()
    );
    let bytes = b"config_version: '1'\n".to_vec();
    let staged = RecipePlan {
        recipes: rime_gui_core::recipe_catalog::resolve("prelude").unwrap(),
        files: vec![PlannedFile {
            path: "default.yaml".into(),
            digest: resource_plan::digest(b"different"),
            before: None,
            after: bytes,
        }],
        owners: BTreeMap::from([("default.yaml".into(), BTreeSet::from(["prelude".into()]))]),
    };
    assert!(resource_plan::recipe_install(&store, "fixture", staged).is_err());
    assert!(!store.root().join("default.yaml").exists());
    assert!(store.resource_manifest().unwrap().is_none());
    learning_unchanged(&store);
}

#[test]
fn failed_trial_and_late_conflict_preserve_learning_and_original_content() {
    let (_workspace, store) = fixture();
    let identity = EngineIdentity {
        version: "fixture".into(),
        modules: Vec::new(),
    };
    // 身份不匹配在启动任何进程前失败，各平台均能复现。
    let compiler = EngineCompiler::new(
        std::env::current_exe().unwrap(),
        identity,
        Duration::from_secs(1),
    )
    .unwrap();
    let changed_identity = EngineIdentity {
        version: "incompatible".into(),
        modules: Vec::new(),
    };
    let plan = Plan::from_update(
        ResourceUpdate {
            files: vec![Change {
                file: "example.schema.yaml".into(),
                before: None,
                after: Some(b"schema: {schema_id: example}\n".to_vec()),
            }],
            before: None,
            after: manifest(),
        },
        Vec::new(),
    )
    .unwrap();
    assert!(
        plan.try_compile(&compiler, &changed_identity, &BTreeMap::new(), "example")
            .is_err()
    );
    assert!(!store.root().join("example.schema.yaml").exists());
    let update = ResourceUpdate {
        files: vec![Change {
            file: "example.schema.yaml".into(),
            before: None,
            after: Some(b"new".to_vec()),
        }],
        before: None,
        after: manifest(),
    };
    fs::write(store.root().join("example.schema.yaml"), b"external").unwrap();
    assert!(matches!(
        store.apply_resources(&[], update),
        Err(StoreError::Conflict(_))
    ));
    store.recover().unwrap();
    assert_eq!(
        fs::read(store.root().join("example.schema.yaml")).unwrap(),
        b"external"
    );
    assert!(store.resource_manifest().unwrap().is_none());
    learning_unchanged(&store);
}

#[cfg(unix)]
#[test]
fn deployment_failure_and_unknown_pause_automatic_and_preserve_last_confirmation() {
    use rime_gui_core::{
        config::{ChangePlan, ConfigTarget, Frontend},
        deployment::{DeploymentAdapter, DeploymentBook, DeploymentResult, DeploymentTicket},
    };
    use std::os::unix::fs::PermissionsExt;
    struct Adapter(Option<DeploymentResult>);
    impl DeploymentAdapter for Adapter {
        fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
            self.0.take().unwrap()
        }
    }
    let (workspace, store) = fixture();
    let binary = workspace.path().join("compile-fixture");
    fs::write(
        &binary,
        "#!/bin/sh\n/bin/cp \"$2\" \"$5/example.schema.yaml\"\n",
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let identity = EngineIdentity {
        version: "fixture".into(),
        modules: Vec::new(),
    };
    let compiler = EngineCompiler::new(binary, identity.clone(), Duration::from_secs(2)).unwrap();
    let target = ConfigTarget::new(&store, Frontend::Squirrel, "example", "matrix").unwrap();
    let source = "schema:\n  schema_id: example\nmenu:\n  page_size: 5\n";
    let sources = BTreeMap::from([("example.schema.yaml".into(), source.into())]);
    let plan = ChangePlan::capture(&store, target.clone(), &["default.custom.yaml".into()])
        .unwrap()
        .try_compile(&compiler, &identity, &sources)
        .unwrap();
    let yaml = plan.preview().compiled_yaml.clone();
    let mut book = DeploymentBook::default();
    book.apply(&store, plan).unwrap();
    book.request_saved(
        &store,
        &target,
        &mut Adapter(Some(DeploymentResult::Confirmed {
            observed_yaml: yaml.clone(),
        })),
    )
    .unwrap();
    for result in [DeploymentResult::Failed, DeploymentResult::Unknown] {
        book.request_saved(&store, &target, &mut Adapter(Some(result)))
            .unwrap();
        assert!(!book.automatic_allowed(&target, book.draft_generation(&target)));
        assert_eq!(book.confirmed(&target).unwrap().yaml(), yaml);
        learning_unchanged(&store);
    }
}
