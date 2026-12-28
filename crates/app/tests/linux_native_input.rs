//! 显式隔离的 Linux/X11 原生输入验证；默认不启动窗口或外部工具。

#[cfg(target_os = "linux")]
mod linux {
    use rime_gui::{WorkbenchWindow, window_chrome, workbench};
    use slint::ComponentHandle;
    use std::{
        cell::RefCell,
        env, fs,
        io::{Read, Seek, SeekFrom, Write},
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::{Path, PathBuf},
        process::{Command, Stdio},
        rc::Rc,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    fn command(program: &str, args: &[&str]) -> Result<String, String> {
        let mut output = tempfile::tempfile().map_err(|e| e.to_string())?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(output.try_clone().map_err(|e| e.to_string())?)
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{program} 启动失败: {e}"))?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err(format!("{program} 返回失败")),
                Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                    thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{program} 超时或中断"));
                }
            }
        }
        output.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        output
            .take(65537)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 65536 {
            return Err("工具输出超限".into());
        }
        String::from_utf8(bytes).map_err(|_| "工具输出不是 UTF-8".into())
    }

    fn isolated() -> PathBuf {
        let uid: u32 = command("/usr/bin/id", &["-u"])
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_ne!(uid, 0, "仅允许普通账号运行");
        let root = PathBuf::from(env::var_os("RIME_GUI_LINUX_TEST_ROOT").expect("缺隔离根"));
        assert!(root.is_absolute());
        assert_eq!(root.canonicalize().unwrap(), root);
        assert!(root.is_dir() && fs::metadata(&root).unwrap().uid() == uid);
        let marker = root.join(".rime-gui-linux-test-root");
        let meta = fs::symlink_metadata(&marker).unwrap();
        assert!(meta.is_file() && !meta.is_symlink() && meta.uid() == uid);
        assert_eq!(
            fs::read_to_string(marker).unwrap(),
            "isolated-linux-session\n"
        );
        for key in [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            let path = PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("缺 {key}")));
            let canonical = path.canonicalize().unwrap();
            assert!(
                canonical != root && canonical.starts_with(&root) && canonical.is_dir(),
                "{key} 不在隔离目录内"
            );
            assert_eq!(canonical, path, "{key} 含未核对的链接");
            assert_eq!(fs::metadata(&path).unwrap().uid(), uid);
            if key == "XDG_RUNTIME_DIR" {
                assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
            }
        }
        assert_eq!(env::var("XMODIFIERS").unwrap(), "@im=ibus");
        assert!(env::var_os("WAYLAND_DISPLAY").is_none(), "此测试仅覆盖 X11");
        assert!(
            env::var("DISPLAY").unwrap().starts_with(':'),
            "需要 runner 的本地 Xvfb"
        );
        assert!(
            env::var("DBUS_SESSION_BUS_ADDRESS").is_ok(),
            "缺私有会话总线"
        );
        root
    }

    fn snapshot(window: &WorkbenchWindow, root: &Path) -> Result<(), String> {
        let Some(path) = env::var_os("RIME_GUI_LINUX_INPUT_EVIDENCE") else {
            return Ok(());
        };
        let path = PathBuf::from(path);
        let parent = path
            .parent()
            .ok_or("证据路径无父目录")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !path.is_absolute()
            || !parent.starts_with(root)
            || path.extension().is_none_or(|ext| ext != "ppm")
        {
            return Err("证据必须是隔离根下的新 PPM 文件".into());
        }
        let pixels = window.window().take_snapshot().map_err(|e| e.to_string())?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        write!(file, "P6\n{} {}\n255\n", pixels.width(), pixels.height())
            .map_err(|e| e.to_string())?;
        let rgb: Vec<_> = pixels
            .as_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| p[..3].iter().copied())
            .collect();
        file.write_all(&rgb).map_err(|e| e.to_string())
    }

    pub fn run() {
        let root = isolated();
        window_chrome::backend_selector().select().unwrap();
        let window = WorkbenchWindow::new().unwrap();
        let state = Rc::new(RefCell::new(workbench::Workbench::new(None, true).unwrap()));
        workbench::bind(&window, state.clone());
        assert!(
            window.get_test_text().is_empty(),
            "原生输入验证必须从空字段开始"
        );
        window
            .window()
            .set_size(slint::LogicalSize::new(1280.0, 820.0));
        let original_draft = window.get_draft_count();
        let original_status = window.get_task_status();
        let (sender, receiver) = mpsc::channel();
        let started = Instant::now();
        let launched = Rc::new(RefCell::new(false));
        let injection_done = Rc::new(RefCell::new(false));
        let outcome = Rc::new(RefCell::new(None::<Result<(), String>>));
        let observed = outcome.clone();
        let weak = window.as_weak();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let window = weak.upgrade().unwrap();
                if !*launched.borrow() && started.elapsed() > Duration::from_millis(500) {
                    *launched.borrow_mut() = true;
                    let size = window.window().size();
                    let pid = std::process::id().to_string();
                    let sender = sender.clone();
                    thread::spawn(move || {
                        let result = (|| {
                            let ids =
                                command("xdotool", &["search", "--onlyvisible", "--pid", &pid])?;
                            let id = ids
                                .lines()
                                .find(|id| !id.is_empty())
                                .ok_or("未发现测试窗口")?;
                            if !id.bytes().all(|b| b.is_ascii_digit()) {
                                return Err("窗口 ID 无效".into());
                            }
                            command("xdotool", &["windowfocus", "--sync", id])?;
                            command(
                                "xdotool",
                                &[
                                    "mousemove",
                                    "--window",
                                    id,
                                    &size.width.saturating_sub(120).to_string(),
                                    &size.height.saturating_sub(18).to_string(),
                                ],
                            )?;
                            command("xdotool", &["click", "1"])?;
                            thread::sleep(Duration::from_millis(200));
                            command(
                                "xdotool",
                                &["type", "--clearmodifiers", "--delay", "100", "nihao"],
                            )?;
                            command("xdotool", &["key", "--clearmodifiers", "space"])?;
                            Ok(())
                        })();
                        let _ = sender.send(result);
                    });
                }
                match receiver.try_recv() {
                    Ok(Ok(())) => *injection_done.borrow_mut() = true,
                    Ok(Err(error)) => *observed.borrow_mut() = Some(Err(error)),
                    Err(mpsc::TryRecvError::Disconnected) if !*injection_done.borrow() => {
                        *observed.borrow_mut() = Some(Err("原生输入线程中断".into()));
                    }
                    _ => {}
                }
                let text = window.get_test_text();
                if *injection_done.borrow() && text == "你好" {
                    let unchanged = window.get_draft_count() == original_draft
                        && window.get_task_status() == original_status;
                    *observed.borrow_mut() = Some(if unchanged {
                        snapshot(&window, &root)
                    } else {
                        Err("原生试输入改变了草稿或任务状态".into())
                    });
                } else if started.elapsed() >= Duration::from_secs(20) {
                    let _ = snapshot(&window, &root);
                    *observed.borrow_mut() = Some(Err(format!(
                        "原生 X11/IBus 输入未产生中文提交，合成试输入框内容：{text:?}"
                    )));
                }
                if observed.borrow().is_some() {
                    slint::quit_event_loop().unwrap();
                }
            },
        );
        window.run().unwrap();
        outcome
            .borrow_mut()
            .take()
            .expect("事件循环提前退出")
            .unwrap();
        assert!(state.borrow().sample_mode());
        println!(
            "Linux X11/IBus 原生中文提交通过；草稿和任务状态保持不变。未覆盖 Wayland 或物理候选窗定位。"
        );
    }
}

fn main() {
    if std::env::var("M5_VALIDATE_LINUX_INPUT").as_deref() != Ok("1") {
        println!("跳过 Linux 原生输入验证：需显式 M5_VALIDATE_LINUX_INPUT=1 和隔离会话。");
        return;
    }
    #[cfg(target_os = "linux")]
    linux::run();
    #[cfg(not(target_os = "linux"))]
    panic!("Linux 原生输入验证只能在 Linux 隔离会话运行");
}
