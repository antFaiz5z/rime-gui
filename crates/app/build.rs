fn main() {
    println!("cargo:rerun-if-env-changed=SLINT_STYLE");
    let host_style = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "cupertino",
        Ok("linux") => "cosmic",
        _ => "fluent",
    };
    let style = std::env::var("SLINT_STYLE").unwrap_or_else(|_| host_style.into());
    let workbench_host = match style.as_str() {
        "cupertino" => "0",
        "fluent" => "1",
        "cosmic" => "2",
        _ => match host_style {
            "cupertino" => "0",
            "cosmic" => "2",
            _ => "1",
        },
    };
    println!("cargo:rustc-env=RIME_GUI_WORKBENCH_HOST={workbench_host}");
    let config = slint_build::CompilerConfiguration::new().with_style(style);
    slint_build::compile_with_config("../../ui/workbench.slint", config)
        .expect("无法编译松烟墨桌面工作台");
}
