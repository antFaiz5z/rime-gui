use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

use slint::ComponentHandle;

use rime_gui::{WorkbenchWindow, window_chrome, workbench};

const USAGE: &str = "用法：rime-gui [--config-dir <目录> | --sample]";

enum Launch {
    Help,
    Window(Option<PathBuf>, bool),
}

fn launch_options(mut args: impl Iterator<Item = OsString>) -> Result<Launch, &'static str> {
    match args.next() {
        None => Ok(Launch::Window(None, false)),
        Some(flag) if (flag == "--help" || flag == "-h") && args.next().is_none() => {
            Ok(Launch::Help)
        }
        Some(flag) if flag == "--sample" && args.next().is_none() => Ok(Launch::Window(None, true)),
        Some(flag) if flag == "--config-dir" => match args.next() {
            Some(path) if !path.is_empty() && args.next().is_none() => {
                Ok(Launch::Window(Some(PathBuf::from(path)), false))
            }
            _ => Err(USAGE),
        },
        _ => Err(USAGE),
    }
}

fn run_window(directory: Option<PathBuf>, sample: bool) -> Result<(), &'static str> {
    window_chrome::backend_selector()
        .select()
        .map_err(|_| "无法初始化桌面图形环境。请在桌面会话中运行，并检查 SLINT_BACKEND 设置。")?;
    let window =
        WorkbenchWindow::new().map_err(|_| "无法创建应用窗口。请确认当前桌面会话可用后重试。")?;
    let state = std::rc::Rc::new(std::cell::RefCell::new(
        workbench::Workbench::new(directory, sample).map_err(|_| "无法创建隔离配置工作区")?,
    ));
    workbench::bind(&window, state);
    window
        .run()
        .map_err(|_| "无法显示应用窗口或运行界面事件循环。请检查显示服务和桌面会话后重试。")
}

fn main() -> ExitCode {
    match launch_options(env::args_os().skip(1)) {
        Ok(Launch::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Launch::Window(directory, sample)) => match run_window(directory, sample) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("松烟墨：{message}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
