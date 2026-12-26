use super::*;

fn receipt(installed_at: u64) -> Receipt {
    Receipt {
        version: EXPECTED_VERSION.into(),
        location: INSTALL_LOCATION.into(),
        installed_at,
    }
}

fn check(before: Option<Receipt>) -> SquirrelInstallCheck {
    SquirrelInstallCheck {
        before,
        prepared_at: 200,
        home: "/Users/test".into(),
        state: CheckState::Pending,
    }
}

fn target() -> Target {
    Target {
        id: "squirrel".into(),
        frontend: Frontend::Squirrel,
        installation: BUNDLE_PATH.into(),
        user_dir: "/Users/test/Library/Rime".into(),
        shared_dir: None,
        tool: None,
        product_version: None,
        build_version: Some(EXPECTED_VERSION.into()),
        compiled_engine_version: None,
        module_files: Vec::new(),
        evidence: "fixture".into(),
        runtime_confirmed: false,
    }
}

#[test]
fn existing_receipt_stays_pending_and_new_receipt_can_retry() {
    let mut check = check(Some(receipt(200)));
    let target = target();
    let message =
        check.recheck_with(|check| check.validate_observation(Some(&receipt(200)), Some(&target)));
    assert!(message.contains("没有本次新增"));
    assert_eq!(check.state, CheckState::Pending);
    check.recheck_with(|check| check.validate_observation(Some(&receipt(201)), Some(&target)));
    assert_eq!(check.state, CheckState::Confirmed);
}

#[test]
fn fresh_receipt_confirms_initial_install() {
    let mut check = check(None);
    check.recheck_with(|check| check.validate_observation(Some(&receipt(201)), Some(&target())));
    assert_eq!(check.state, CheckState::Confirmed);
    assert!(!check.can_recheck());
    check.recheck_with(|_| panic!("已确认任务不应重复探测"));
}

#[test]
fn cancellation_is_terminal_even_when_existing_instance_is_present() {
    let mut check = check(Some(receipt(100)));
    check.cancel();
    check.recheck_with(|_| panic!("取消后不应探测已有实例"));
    assert_eq!(check.state, CheckState::Cancelled);
    assert!(!check.can_recheck());
}

#[test]
fn wrong_bundle_version_stays_pending_and_preserves_expected_version() {
    let mut check = check(None);
    let mut target = target();
    target.build_version = Some("1.0.0".into());
    let message =
        check.recheck_with(|check| check.validate_observation(Some(&receipt(201)), Some(&target)));
    assert!(message.contains("版本不匹配"));
    assert!(message.contains(EXPECTED_VERSION));
    assert_eq!(check.state, CheckState::Pending);
    target.build_version = Some(EXPECTED_VERSION.into());
    check.recheck_with(|check| check.validate_observation(Some(&receipt(201)), Some(&target)));
    assert_eq!(check.state, CheckState::Confirmed);
}

#[test]
fn correct_bundle_does_not_accept_wrong_or_missing_registration() {
    let target = target();
    let mut wrong_version = receipt(201);
    wrong_version.version = "1.0.0".into();
    let mut wrong_location = receipt(201);
    wrong_location.location = "/Users/test/Library/Input Methods".into();
    for observation in [
        Some(wrong_version),
        Some(wrong_location),
        None,
        Some(receipt(199)),
    ] {
        let mut check = check(None);
        check.recheck_with(|check| check.validate_observation(observation.as_ref(), Some(&target)));
        assert_eq!(check.state, CheckState::Pending);
        assert!(check.can_recheck());
    }
}

#[test]
fn foreign_instance_and_user_directory_cannot_complete_plan() {
    for path_change in [true, false] {
        let mut target = target();
        if path_change {
            target.installation = "/Users/test/Library/Input Methods/Squirrel.app".into();
        } else {
            target.user_dir = "/Users/other/Library/Rime".into();
        }
        let mut check = check(None);
        check.recheck_with(|check| check.validate_observation(Some(&receipt(201)), Some(&target)));
        assert_eq!(check.state, CheckState::Pending);
    }
}

#[test]
fn parses_pkgutil_fixture_and_rejects_ambiguous_registration() {
    let fixture = "package-id: im.rime.inputmethod.Squirrel\nversion: 1.1.2\nvolume: /\nlocation: Library/Input Methods\ninstall-time: 201\n";
    assert_eq!(parse_receipt(fixture), Some(receipt(201)));
    for invalid in [
        fixture.replace("im.rime.inputmethod.Squirrel", "foreign.package"),
        fixture.replace("volume: /", "volume: /Volumes/Other"),
        fixture.replace("install-time: 201", "install-time: 0"),
        fixture.replace("install-time: 201", "install-time: invalid"),
        format!("{fixture}version: 1.0.0\n"),
        fixture.replace("location: Library/Input Methods\n", ""),
    ] {
        assert!(parse_receipt(&invalid).is_none());
    }
}
