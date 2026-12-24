use std::process::Command;

#[test]
fn help_does_not_initialize_the_desktop_backend() {
    let result = Command::new(env!("CARGO_BIN_EXE_rime-gui"))
        .arg("--help")
        .env("SLINT_BACKEND", "invalid")
        .output()
        .expect("应能启动应用进程");

    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("--config-dir"));
    assert!(result.stderr.is_empty());
}

#[test]
fn failed_backend_exits_without_printing_the_backend_value_or_directory() {
    let result = Command::new(env!("CARGO_BIN_EXE_rime-gui"))
        .args(["--config-dir", "synthetic-private-directory"])
        .env("SLINT_BACKEND", "syntheticprivatebackend")
        .output()
        .expect("应能启动应用进程");

    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(message.contains("无法初始化桌面图形环境"));
    assert!(!message.contains("syntheticprivatebackend"));
    assert!(!message.contains("synthetic-private-directory"));
}

#[test]
fn invalid_arguments_fail_before_opening_a_window() {
    let result = Command::new(env!("CARGO_BIN_EXE_rime-gui"))
        .arg("--config-dir")
        .env("SLINT_BACKEND", "invalid")
        .output()
        .expect("应能启动应用进程");

    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("用法"));
}
