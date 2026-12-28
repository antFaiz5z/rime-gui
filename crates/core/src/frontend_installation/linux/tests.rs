use super::*;

fn check() -> LinuxInstallCheck {
    LinuxInstallCheck {
        frontend: Frontend::Fcitx5,
        package: "fcitx5-rime",
        framework: "fcitx5",
        version: "5.1.4-2build2".into(),
        architecture: "amd64".into(),
        channel: &UBUNTU_NOBLE,
        before: None,
        user_dir: "/home/test/.local/share/fcitx5/rime".into(),
        operations: Vec::new(),
        state: State::Pending,
    }
}

#[test]
fn install_preview_includes_dependencies_and_refuses_removal_or_truncation() {
    let simulation = "1 upgraded, 1 newly installed, 0 to remove and 0 not upgraded.\nInst librime1t64 (1.11 Ubuntu:24.04/noble [amd64])\nInst fcitx5-rime [5.1.3] (5.1.4-2build2 Ubuntu:24.04/noble [amd64])\nConf librime1t64 (1.11 Ubuntu:24.04/noble [amd64])\nConf fcitx5-rime (5.1.4-2build2 Ubuntu:24.04/noble [amd64])\n";
    assert_eq!(
        install_preview(simulation, "fcitx5-rime", "5.1.4-2build2").unwrap(),
        vec!["librime1t64 1.11", "fcitx5-rime 5.1.4-2build2"]
    );
    assert!(
        install_preview(
            &simulation.replace("[amd64])\n", "[amd64]) []\n"),
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_ok()
    );
    assert!(
        install_preview(
            &simulation.replace("[amd64])\n", "[amd64]) [other:amd64]\n"),
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_err()
    );
    assert!(
        install_preview(
            &format!("{simulation}Remv fcitx5 [5.1.7]\n"),
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_err()
    );
    assert!(
        install_preview(
            &simulation.replace("0 to remove", "1 to remove"),
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_err()
    );
    assert!(install_preview(simulation, "fcitx5-rime", "unexpected").is_err());
    assert!(
        install_preview(
            "Inst fcitx5-rime (5.1.4-2build2)",
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_err()
    );
    assert!(
        install_preview(
            simulation
                .trim_end_matches("Conf fcitx5-rime (5.1.4-2build2 Ubuntu:24.04/noble [amd64])\n"),
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .is_err()
    );
    assert!(
        install_preview(
            "0 upgraded, 0 newly installed, 0 to remove and 4 not upgraded.",
            "fcitx5-rime",
            "5.1.4-2build2"
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn clean_install_dependency_plan_is_validated_fully_but_displayed_compactly() {
    use std::fmt::Write;

    let mut simulation =
        "0 upgraded, 343 newly installed, 0 to remove and 0 not upgraded.\n".to_owned();
    for index in 1..=343 {
        writeln!(
            &mut simulation,
            "Inst dependency-{index} (1.0 Ubuntu:24.04/noble [amd64])"
        )
        .unwrap();
    }
    for index in 1..=343 {
        writeln!(
            &mut simulation,
            "Conf dependency-{index} (1.0 Ubuntu:24.04/noble [amd64])"
        )
        .unwrap();
    }
    let mut check = check();
    check.operations = install_preview(&simulation, check.package, &check.version).unwrap();
    let summary = check.preview_summary();
    assert_eq!(check.operations.len(), 343);
    assert!(summary.contains("共 343 项"));
    assert!(!summary.contains("dependency-343"));
}

#[test]
fn removal_preview_refuses_shared_dependency_removal_or_install() {
    let simulation = "0 upgraded, 0 newly installed, 1 to remove and 0 not upgraded.\nRemv fcitx5-rime [5.1.4-2build2]\n";
    assert!(single_removal(
        simulation,
        "fcitx5-rime",
        "fcitx5-rime:amd64"
    ));
    assert!(!single_removal(
        &format!("{simulation}Remv fcitx5 [5.1.7]\n"),
        "fcitx5-rime",
        "fcitx5-rime:amd64"
    ));
    assert!(!single_removal(
        &format!("{simulation}Inst replacement (1.0)\n"),
        "fcitx5-rime",
        "fcitx5-rime:amd64"
    ));
    assert!(!single_removal(
        &simulation.replace("Remv", "Purg"),
        "fcitx5-rime",
        "fcitx5-rime:amd64"
    ));
}

#[test]
fn existing_and_wrong_version_never_confirm() {
    let mut check = check();
    let current = Installed {
        version: check.version.clone(),
        architecture: check.architecture.clone(),
    };
    assert!(check.validate(Some(&current)).is_ok());
    check.before = Some(current.clone());
    assert!(
        check
            .validate(Some(&current))
            .unwrap_err()
            .contains("安装前相同")
    );
    let wrong = Installed {
        version: "0.0.1".into(),
        ..current.clone()
    };
    assert!(check.validate(Some(&wrong)).unwrap_err().contains("不匹配"));
    let wrong = Installed {
        architecture: "arm64".into(),
        ..current
    };
    assert!(check.validate(Some(&wrong)).is_err());
    assert!(check.validate(None).is_err());
    assert!(check.can_recheck());
}

#[test]
fn ibus_initial_install_and_upgrade_require_planned_version() {
    let mut check = check();
    check.frontend = Frontend::IBus;
    check.package = "ibus-rime";
    check.framework = "ibus";
    check.version = "1.5.0-5build2".into();
    let current = Installed {
        version: check.version.clone(),
        architecture: check.architecture.clone(),
    };
    assert!(check.validate(Some(&current)).is_ok());
    check.before = Some(Installed {
        version: "1.5.0-5build1".into(),
        architecture: check.architecture.clone(),
    });
    assert!(check.validate(Some(&current)).is_ok());
    check.before = Some(current.clone());
    assert!(check.validate(Some(&current)).is_err());
    assert_eq!(
        check.manual_install_command(),
        "sudo apt-get install -- ibus-rime:amd64=1.5.0-5build2"
    );
}

#[test]
fn cancelled_recheck_is_terminal_without_calling_package_tools() {
    let mut check = check();
    let cancelled = check.cancel();
    assert!(!check.can_recheck());
    assert_eq!(check.recheck(), cancelled);
}

#[test]
fn apt_policy_rejects_mixed_foreign_origins_and_missing_candidate() {
    let policy = "fcitx5-rime:\n  Installed: (none)\n  Candidate: 5.1.4-2build2\n  Version table:\n     5.1.4-2build2 500\n        500 http://archive.ubuntu.com/ubuntu noble/universe amd64 Packages\n";
    assert_eq!(candidate(policy, &UBUNTU_NOBLE).as_deref(), Some("5.1.4-2build2"));
    assert!(
        candidate(&policy.replace("archive.ubuntu.com/ubuntu", "ppa.example/ubuntu"), &UBUNTU_NOBLE).is_none()
    );
    assert!(
        candidate(&format!(
            "{policy}        500 http://ppa.example/ubuntu noble/main amd64 Packages\n"
        ), &UBUNTU_NOBLE)
        .is_none()
    );
    assert!(candidate(&policy.replace("Candidate: 5.1.4-2build2", "Candidate: (none)"), &UBUNTU_NOBLE).is_none());
    assert!(candidate(&policy.replace("noble/universe", "other/universe"), &UBUNTU_NOBLE).is_none());
}

#[test]
fn dpkg_state_and_owner_must_be_exact_and_unambiguous() {
    let row = "fcitx5-rime\tinstall ok installed\t5.1.4-2build2\tamd64\n";
    assert_eq!(
        parse_installed(row, "fcitx5-rime")
            .unwrap()
            .unwrap()
            .version,
        "5.1.4-2build2"
    );
    assert!(parse_installed(&row.replace("installed", "unpacked"), "fcitx5-rime").is_err());
    assert!(parse_installed(&format!("{row}{row}"), "fcitx5-rime").is_err());
    assert!(parse_installed(row, "ibus-rime").unwrap().is_none());
    let path = "/usr/lib/x86_64-linux-gnu/fcitx5/librime.so";
    assert!(owned_by(
        &format!("fcitx5-rime:amd64: {path}\n"),
        "fcitx5-rime",
        "amd64",
        path
    ));
    assert!(!owned_by(
        &format!("foreign: {path}\n"),
        "fcitx5-rime",
        "amd64",
        path
    ));
    assert!(!owned_by(
        &format!("fcitx5-rime, foreign: {path}\n"),
        "fcitx5-rime",
        "amd64",
        path
    ));
}

#[test]
fn dpkg_verify_allows_only_missing_optional_translations_and_own_docs() {
    let locale = "missing     /usr/share/locale/zh_CN/LC_MESSAGES/fcitx5-rime.mo\n";
    assert!(package_files_verified("", "fcitx5-rime"));
    assert!(package_files_verified(locale, "fcitx5-rime"));
    assert!(package_files_verified(
        "missing     /usr/share/doc/ibus-rime/README.md\nmissing     /usr/share/doc/ibus-rime/TODO.Debian\n",
        "ibus-rime",
    ));
    assert!(!package_files_verified(
        &format!("{locale}missing     /usr/lib/x86_64-linux-gnu/fcitx5/librime.so\n"),
        "fcitx5-rime",
    ));
    assert!(!package_files_verified(
        "??5??????   /usr/share/locale/zh_CN/LC_MESSAGES/fcitx5-rime.mo\n",
        "fcitx5-rime",
    ));
    assert!(!package_files_verified(
        "missing     /usr/share/ibus/component/rime.xml\n",
        "ibus-rime",
    ));
    assert!(!package_files_verified(
        "missing     /usr/share/locale/../LC_MESSAGES/fcitx5-rime.mo\n",
        "fcitx5-rime",
    ));
    assert!(!package_files_verified(
        "missing     /usr/share/doc/other/README.md\n",
        "ibus-rime",
    ));
}

#[test]
fn official_url_still_requires_trusted_ubuntu_release_metadata() {
    let policy = "Candidate: 5.1.4-2build2\n 5.1.4-2build2 500\n  500 http://archive.ubuntu.com/ubuntu noble/universe amd64 Packages\n";
    let indexes = "Site: http://archive.ubuntu.com/ubuntu\nSuite: noble\nComponent: universe\nArchitecture: amd64\nOrigin: Ubuntu\nLabel: Ubuntu\nCodename: noble\nTrusted: yes\n";
    assert!(indexes_match(indexes, policy, "5.1.4-2build2", "amd64", &UBUNTU_NOBLE));
    for invalid in [
        indexes.replace("Trusted: yes", "Trusted: no"),
        indexes.replace("Origin: Ubuntu", "Origin: Foreign"),
        indexes.replace("Suite: noble", "Suite: noble-updates"),
        indexes.replace("Architecture: amd64", "Architecture: arm64"),
    ] {
        assert!(!indexes_match(&invalid, policy, "5.1.4-2build2", "amd64", &UBUNTU_NOBLE));
    }
}

#[test]
fn debian_trixie_indexes_require_release_identity_and_trust() {
    let policy = "Candidate: 5.1.10-2\n 5.1.10-2 500\n  500 http://mirrors.tencentyun.com/debian trixie/main amd64 Packages\n";
    let indexes = "Site: http://mirrors.tencentyun.com/debian\nSuite: stable\nRelease: trixie\nComponent: main\nArchitecture: amd64\nOrigin: Debian\nLabel: Debian\nCodename: trixie\nTrusted: yes\n";
    assert!(indexes_match(
        indexes,
        policy,
        "5.1.10-2",
        "amd64",
        &DEBIAN_TRIXIE
    ));
    assert!(!indexes_match(
        &indexes.replace("Origin: Debian", "Origin: Foreign"),
        policy,
        "5.1.10-2",
        "amd64",
        &DEBIAN_TRIXIE
    ));
    assert!(!indexes_match(
        &indexes.replace("Trusted: yes", "Trusted: no"),
        policy,
        "5.1.10-2",
        "amd64",
        &DEBIAN_TRIXIE
    ));
}
