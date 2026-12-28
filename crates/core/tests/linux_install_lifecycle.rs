//! Debian/Ubuntu APT 安装计划的真实只读复验。默认跳过，不执行安装或卸载。

use rime_gui_core::{
    config::Frontend,
    frontend_discovery,
    frontend_installation::linux::LinuxInstallCheck,
};

#[test]
fn debian_existing_packages_require_a_new_install_observation() {
    if std::env::var("RIME_GUI_LINUX_INSTALL_TEST").as_deref() != Ok("1") {
        eprintln!("未启用 Linux APT 安装生命周期实机测试");
        return;
    }
    assert!(std::env::var("RIME_GUI_LINUX_TEST_ROOT").is_ok());
    for frontend in [Frontend::Fcitx5, Frontend::IBus] {
        let mut check = LinuxInstallCheck::prepare(frontend).expect("Debian APT 计划应可读取");
        assert!(check.description().contains("Debian 13 官方 APT"));
        assert_eq!(check.guide_page(), "https://packages.debian.org/trixie/");
        assert!(check.manual_install_command().contains("apt-get install --"));
        let pending = check.recheck();
        assert!(pending.contains("安装前相同"), "已有包不能冒充本次安装完成：{pending}");
        assert!(check.can_recheck());
        let cancelled = check.cancel();
        assert!(cancelled.contains("已取消"));
        assert!(!check.can_recheck());
        assert_eq!(check.recheck(), cancelled);
    }
    let targets = frontend_discovery::discover();
    for frontend in [Frontend::Fcitx5, Frontend::IBus] {
        let target = targets
            .iter()
            .find(|target| target.frontend == frontend)
            .expect("已安装包应能被发现");
        assert!(target.product_version.is_some());
        assert!(target.evidence.contains("dpkg"));
    }
}
