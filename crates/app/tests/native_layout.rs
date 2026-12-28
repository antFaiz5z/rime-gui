//! 显式启用后，在真实桌面后端运行布局和交互验证，并输出当前窗口的渲染结果。

use std::{cell::RefCell, fs, io::Write, path::PathBuf, rc::Rc, time::Duration};

use slint::{
    ComponentHandle, LogicalPosition, Model,
    platform::{Key, PointerEventButton, WindowEvent},
};

use rime_gui::{WorkbenchWindow, window_chrome, workbench};

fn save_snapshot(window: &WorkbenchWindow, path: PathBuf) {
    let pixels = window
        .window()
        .take_snapshot()
        .expect("应能读取当前窗口渲染结果");
    let mut file = fs::File::create(path).expect("应能创建布局截图");
    write!(file, "P6\n{} {}\n255\n", pixels.width(), pixels.height()).unwrap();
    let rgb: Vec<_> = pixels
        .as_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| pixel[..3].iter().copied())
        .collect();
    file.write_all(&rgb).unwrap();
}

fn click(window: &WorkbenchWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    window
        .window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
}

fn key(window: &WorkbenchWindow, value: impl Into<slint::SharedString>) {
    let text = value.into();
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

fn command_right_inset(window: &WorkbenchWindow) -> f32 {
    if window.get_native_title_buttons() || window.get_window_manager_decoration() {
        0.0
    } else if window.get_host_style() == 1 {
        138.0
    } else {
        90.0
    }
}

fn check_keyboard_routing(window: &WorkbenchWindow) {
    let physical = window.window().size();
    let scale = window.window().scale_factor();
    let width = physical.width as f32 / scale;
    let height = physical.height as f32 / scale;
    let status = window.get_task_status();
    let draft_count = window.get_draft_count();
    window.set_test_text("".into());
    click(window, width - 120.0, height - 18.0);
    key(window, "n");
    key(window, Key::Return);
    key(window, Key::Escape);
    assert_eq!(window.get_test_text(), "n", "键盘输入应留在底栏试输入框");
    assert_eq!(window.get_task_status(), status);
    assert_eq!(window.get_draft_count(), draft_count);

    click(window, 28.0, height - 62.0);
    assert!(window.get_dialog_open(), "设置入口应打开弹窗");
    window.invoke_save_preferences();
    assert!(!window.get_dialog_open(), "设置保存应关闭弹窗");
    key(window, Key::Return);
    assert!(window.get_dialog_open(), "关闭设置后焦点应返回原入口");
    window.invoke_save_preferences();
    assert!(!window.get_dialog_open());
    println!("Native synthetic keys reached the test field and returned focus to Settings");
}

fn check_workbench_controls(window: &WorkbenchWindow) {
    let width = window.window().size().width as f32 / window.window().scale_factor();
    let count = window.get_rows().row_count();
    let status = window.get_task_status();
    let draft_count = window.get_draft_count();

    click(window, width / 2.0, 20.0);
    for text in ["z", "q", "z", "q", "7"] {
        key(window, text);
    }
    assert_eq!(
        window.get_rows().row_count(),
        count,
        "搜索输入保留现有的回车提交"
    );
    key(window, Key::Return);
    assert!(window.get_rows().row_count() < count, "应过滤可见设置行");
    for _ in 0..5 {
        key(window, Key::Backspace);
    }
    key(window, Key::Return);
    assert_eq!(window.get_rows().row_count(), count, "清空查询后恢复设置行");

    click(window, width - command_right_inset(window) - 56.0, 20.0);
    key(window, Key::DownArrow);
    key(window, Key::Return);
    assert_eq!(
        window.get_draft_count(),
        draft_count,
        "选择部署方式保留草稿"
    );
    assert_eq!(window.get_task_status(), status, "下拉选项只选择部署方式");

    let step_right = width - 298.0 - 16.0;
    click(window, step_right - 13.0, 137.0);
    assert!(window.get_preview_text().contains("menu/page_size\": 8"));
    click(window, step_right - 84.0, 137.0);
    assert!(window.get_preview_text().contains("menu/page_size\": 7"));
    println!("Search, deployment choice and numeric stepper kept their existing actions");
}

fn check_catalog_navigation(window: &WorkbenchWindow) {
    window.invoke_navigate(4);
    assert!(
        window.get_rows().row_count() > 150,
        "全部配置应使用内置字段目录"
    );
    let has = |id: &str| window.get_rows().iter().any(|row| row.id == id);
    assert!(has("engine-002"));
    assert!(has("squirrel.style/font_face"));
    assert!(!has("weasel.style/font_face"));

    window.invoke_filter_scope(3);
    assert!(has("squirrel.style/font_face"));
    assert!(!has("engine-002"), "平台前端筛选应排除方案字段");
    window.invoke_filter_scope(0);

    window.invoke_search("每页候选数".into());
    assert!(has("engine-002"));
    window.invoke_change_number("engine-002".into(), 8);
    assert!(window.get_preview_text().contains("menu/page_size\": 8"));
    window.invoke_search("".into());
    window.invoke_navigate(3);
    assert_eq!(window.get_draft_count(), 1);
    assert!(
        window
            .get_rows()
            .iter()
            .any(|row| row.id == "menu/page_size" && row.number == 8)
    );
    window.invoke_change_number("menu/page_size".into(), 7);
    let draft = window.get_draft_count();
    window.invoke_navigate(0);
    window.invoke_section(2);
    assert_eq!(window.get_resource_rows().row_count(), 3);
    assert!(
        window
            .get_resource_rows()
            .iter()
            .any(|row| row.name == "明月拼音")
    );
    window.invoke_navigate(2);
    assert_eq!(window.get_resource_rows().row_count(), 3);
    let extension_status =
        if std::env::var("RIME_GUI_TEST_EXTENSIONS").as_deref() == Ok("available") {
            "缺少资源"
        } else {
            "能力待确认"
        };
    assert!(
        window
            .get_resource_rows()
            .iter()
            .all(|row| row.status == extension_status)
    );
    window.invoke_navigate(3);
    assert_eq!(window.get_draft_count(), draft);
    println!("Native catalog filtering, Chinese search and shared draft passed");
}

fn check_modal_dismissal(window: &WorkbenchWindow) {
    let physical = window.window().size();
    let scale = window.window().scale_factor();
    let width = physical.width as f32 / scale;
    let height = physical.height as f32 / scale;
    let draft = window.get_preview_text();
    let status = window.get_task_status();
    let theme = window.get_theme_preference();

    for bottom in [170.0, 116.0, 62.0] {
        click(window, 28.0, height - bottom);
        assert!(window.get_dialog_open(), "底部入口应打开对话框");
        click(window, width / 2.0 - 243.0, height / 2.0);
        assert!(window.get_dialog_open(), "对话框内的留白不应关闭对话框");
        click(window, 28.0, 65.0);
        assert!(!window.get_dialog_open(), "工作区遮罩应关闭对话框");
        assert_eq!(window.get_selected_page(), 3, "关闭事件不应点到背景导航");
        key(window, Key::Return);
        assert!(window.get_dialog_open(), "焦点应返回原入口");
        click(window, width - command_right_inset(window) - 100.0, 20.0);
        assert!(!window.get_dialog_open());
        assert_eq!(window.get_task_status(), status, "关闭事件不应触发背景部署");
    }

    window.invoke_section(2);
    let list_x = width - 298.0 - 82.0;
    let list_y = 245.0;
    click(window, list_x, list_y);
    assert!(window.get_dialog_open(), "规则列表应打开编辑对话框");
    let initial_rules = window.get_list_value();
    key(window, "x");
    assert_ne!(window.get_list_value(), initial_rules, "列表应能暂存编辑");
    click(window, width - 120.0, height - 18.0);
    assert!(!window.get_dialog_open(), "底栏遮罩应关闭对话框");
    assert_eq!(window.get_test_text(), "n", "关闭时不应更改试输入");
    click(window, list_x, list_y);
    assert_eq!(
        window.get_list_value(),
        initial_rules,
        "重新打开应还原未保存的编辑"
    );
    click(window, 28.0, 65.0);
    assert_eq!(
        window.get_preview_text(),
        draft,
        "关闭弹窗应保留已有配置草稿"
    );
    assert_eq!(window.get_theme_preference(), theme, "关闭弹窗不应保存偏好");
    window.invoke_section(0);
    println!("Click-away canceled all four dialogs without activating background controls");
}

fn check_recovery_preview(window: &WorkbenchWindow) {
    let size = window.window().size();
    let scale = window.window().scale_factor();
    let height = size.height as f32 / scale;
    let draft = window.get_preview_text();
    click(window, 28.0, height - 116.0);
    assert!(window.get_dialog_open());
    window.invoke_recovery_action("backup".into());
    assert_eq!(window.get_versions().row_count(), 1);
    assert_eq!(window.get_selected_version(), -1, "初始版本尚未创建");
    window.invoke_recovery_select(0);
    window.invoke_recovery_action("review".into());
    assert!(window.get_recovery_preview_open());
    assert!(
        window
            .get_recovery_preview()
            .contains("没有可恢复的文件差异")
    );
    assert!(!window.get_can_confirm_recovery());
    click(window, 28.0, 65.0);
    assert!(!window.get_dialog_open());
    assert!(!window.get_recovery_preview_open());
    assert_eq!(window.get_preview_text(), draft);
    println!("Native saved-config backup and click-away recovery preview passed");
}

fn check_resource_dialogs(window: &WorkbenchWindow, directory: &std::path::Path) {
    let phrases = directory.join("sample-phrases.txt");
    let exported = directory.join("exported-phrases.txt");
    fs::write(&phrases, "词条\tci tiao\t1\n").unwrap();
    window.invoke_navigate(1);
    window.invoke_section(1);
    window.invoke_open_resource("custom_phrase.txt".into(), "导入与导出".into());
    assert!(window.get_dialog_open());
    window.invoke_phrase_preview(phrases.to_str().unwrap().into(), 0, 1, 1);
    assert!(
        window.get_phrase_can_apply(),
        "{}",
        window.get_phrase_status()
    );
    window.invoke_phrase_export(exported.to_str().unwrap().into());
    assert_eq!(fs::read(phrases).unwrap(), fs::read(exported).unwrap());
    click(window, 28.0, 65.0);
    assert!(!window.get_dialog_open());
    assert!(!window.get_phrase_can_apply());

    let dictionary = directory.join("native-test.dict.yaml");
    fs::write(
        &dictionary,
        "---\nname: native_fixture\nversion: '1'\n...\n例\tli\n",
    )
    .unwrap();
    window.invoke_section(0);
    window.invoke_open_resource("".into(), "导入词典".into());
    assert!(window.get_dialog_open());
    window.invoke_dictionary_resource_preview(dictionary.to_str().unwrap().into(), true);
    assert!(
        window
            .get_resource_preview()
            .contains("translator/dictionary = native_fixture")
    );
    click(window, 28.0, 65.0);
    assert!(!window.get_dialog_open());
    assert!(!window.get_resource_can_apply());
    if std::env::var("RIME_GUI_TEST_EXTENSIONS").as_deref() == Ok("available") {
        let before = window.get_preview_text();
        window.invoke_navigate(2);
        window.invoke_open_resource("lua".into(), "安装资源".into());
        assert_eq!(window.get_extension_action(), "确认安装");
        assert!(window.get_extension_summary().contains("内容摘要 sha256:"));
        window.invoke_extension_apply();
        assert!(window.get_extension_summary().contains("已安装"));
        click(window, 28.0, 65.0);
        window.invoke_open_resource("lua".into(), "启用扩展".into());
        assert_eq!(window.get_extension_action(), "加入草稿");
        window.invoke_extension_apply();
        assert!(window.get_preview_text().contains("lua_translator"));
        assert!(!window.get_deploy_enabled());
        assert!(
            window
                .get_about_components()
                .iter()
                .any(|entry| entry.name == "lua 隔离资源" && entry.version == "fixture-v1")
        );
        click(window, 28.0, 65.0);
        window.invoke_draft_undo();
        assert_eq!(window.get_preview_text(), before);
        println!("Native extension preview, isolated install, shared draft, About and undo passed");
    }
    window.invoke_navigate(3);
    println!("Native phrase and dictionary previews, export and cancel passed");
}

fn check_startup_and_preferences(window: &WorkbenchWindow, directory: &std::path::Path) {
    let physical = window.window().size();
    let height = physical.height as f32 / window.window().scale_factor();
    let theme = window.get_theme_preference();
    let original_preview = window.get_preview_text();
    click(window, 28.0, height - 62.0);
    assert!(window.get_dialog_open(), "设置入口应打开偏好页");
    assert_eq!(window.get_settings_tab_index(), 0);
    let draft = (theme + 1) % 3;
    window.invoke_choose_theme_draft(draft);
    window.invoke_select_settings_tab(1);
    assert_eq!(window.get_settings_tab_index(), 1);
    assert_eq!(window.get_settings_theme_draft(), draft);
    assert!(window.get_about_input_shortcuts().contains("生效待确认"));
    window.invoke_save_preferences();
    assert!(window.get_dialog_open(), "快捷键页不能提交未保存偏好");
    assert_eq!(window.get_theme_preference(), theme);
    save_snapshot(window, directory.join("layout-settings-shortcuts.ppm"));
    window.invoke_select_settings_tab(0);
    assert_eq!(
        window.get_settings_theme_draft(),
        draft,
        "页签往返保留偏好草稿"
    );
    key(window, Key::Escape);
    assert!(!window.get_dialog_open(), "Esc 关闭整个设置窗口");
    assert_eq!(window.get_theme_preference(), theme, "取消后保留已应用主题");
    click(window, 28.0, height - 62.0);
    assert_eq!(
        window.get_settings_theme_draft(),
        theme,
        "重新打开丢弃上次偏好草稿"
    );
    window.invoke_select_settings_tab(1);
    key(window, Key::Escape);
    assert!(
        !window.get_dialog_open(),
        "快捷键页的 Esc 同样关闭整个设置窗口"
    );
    assert_eq!(window.get_theme_preference(), theme);
    click(window, 28.0, height - 62.0);
    window.invoke_choose_theme_draft(draft);
    window.invoke_show_startup_versions();
    assert!(!window.get_dialog_open());
    assert!(
        window.get_startup_versions_visible(),
        "组件版本应进入启动画布"
    );
    assert!(window.get_about_components().row_count() > 5);
    assert!(
        window
            .get_about_components()
            .iter()
            .any(|row| row.group == "前端与引擎")
    );
    assert_eq!(
        window.get_theme_preference(),
        theme,
        "查看版本时保留已应用主题"
    );
    assert_eq!(
        window.get_preview_text(),
        original_preview,
        "版本刷新保留配置草稿"
    );
    save_snapshot(window, directory.join("layout-startup-versions.ppm"));
    window.set_startup_open(false);
    click(window, 28.0, height - 62.0);
    assert_eq!(window.get_settings_theme_draft(), theme);
    key(window, Key::Escape);
    println!(
        "Native settings tabs retained drafts, cancellation discarded preferences, and Startup versions preserved configuration"
    );
}

fn check_guided_settings(window: &WorkbenchWindow, directory: &std::path::Path) {
    let draft = window.get_draft_count();
    assert!(window.invoke_open_structured("engine-121".into()));
    assert!(window.get_binding_findings().row_count() >= 3);
    let first = window.get_binding_rows().row_data(0).unwrap().id;
    window.invoke_binding_operation("locate".into(), 0, 0, first.clone());
    assert_eq!(window.get_binding_selected(), 0);
    window.invoke_binding_operation("move".into(), 0, 1, "".into());
    assert_eq!(window.get_binding_rows().row_data(1).unwrap().id, first);
    assert_eq!(window.get_draft_count(), draft, "局部编辑暂存于弹窗");
    save_snapshot(window, directory.join("layout-bindings.ppm"));
    assert!(window.invoke_guided_commit(6));
    click(window, 28.0, 65.0);
    assert_eq!(window.get_draft_count(), draft + 1);
    assert!(window.get_preview_text().contains("custom_member"));
    window.invoke_draft_undo();
    assert_eq!(window.get_draft_count(), draft);

    assert!(window.invoke_open_structured("guide/opencc".into()));
    window.invoke_opencc_preview("traditional".into(), "traditional".into(), 2, true);
    assert!(!window.get_guided_can_apply());
    assert!(window.get_guided_status().contains("s2tw.json"));
    window.invoke_opencc_preview("traditional".into(), "traditional".into(), 1, true);
    assert!(window.get_guided_can_apply());
    assert!(window.get_guided_preview().contains("t2s.json"));
    click(window, 28.0, 65.0);

    assert!(window.invoke_open_structured("guide/dictionary".into()));
    window.invoke_dictionary_preview("translator".into(), 3, "learning".into(), true);
    assert!(!window.get_guided_can_apply());
    assert!(window.get_guided_status().contains("循环"));
    window.invoke_dictionary_preview("translator".into(), 2, "learning".into(), true);
    assert!(window.get_guided_can_apply());
    assert!(window.get_guided_status().contains("重建"));
    click(window, 28.0, 65.0);

    assert!(window.invoke_open_structured("engine-042".into()));
    window.invoke_spelling_operation("sample".into(), 0, 0, "ni".into());
    assert!(window.get_spelling_result().contains("li"));
    window.invoke_spelling_operation("update".into(), 0, 0, "derive/[/x/".into());
    assert!(window.get_guided_status().contains("未闭合"));
    click(window, 28.0, 65.0);

    assert!(window.invoke_open_structured("guide/menu".into()));
    window.invoke_menu_preview(5, "aab".into(), "1, 2".into());
    assert!(!window.get_guided_can_apply());
    assert!(window.get_guided_status().contains("重复选择键"));
    window.invoke_menu_preview(5, "abcde".into(), "一, 二, 三, 四, 五".into());
    assert!(window.get_guided_can_apply());
    click(window, 28.0, 65.0);

    assert!(window.invoke_open_structured("guide/appearance".into()));
    window.invoke_appearance_preview(0, 1, 1, "#123".into());
    assert!(window.get_guided_status().contains("0xBBGGRR"));
    assert!(!window.get_guided_can_apply());
    window.invoke_appearance_preview(0, 1, 1, "0xaa224488".into());
    assert!(window.get_guided_can_apply());
    assert!(
        window
            .get_guided_preview()
            .starts_with("squirrel.custom.yaml")
    );
    assert!(window.get_guided_status().contains("透明度 170"));
    save_snapshot(window, directory.join("layout-appearance.ppm"));
    assert!(window.invoke_guided_commit(11));
    click(window, 28.0, 65.0);
    assert!(window.get_preview_text().contains("squirrel.custom.yaml"));
    window.invoke_draft_undo();
    assert_eq!(window.get_draft_count(), draft);
    println!(
        "Native guided conflicts, OpenCC, dictionary, spelling, candidate and appearance previews passed"
    );
}

fn check_discovered_target() {
    window_chrome::backend_selector()
        .select()
        .expect("需要可用的桌面后端");
    let window = WorkbenchWindow::new().unwrap();
    let state = Rc::new(RefCell::new(
        workbench::Workbench::new(None, false).unwrap(),
    ));
    workbench::bind(&window, state.clone());
    let weak = window.as_weak();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let phase = std::cell::Cell::new(0);
    let original = RefCell::new(None::<(PathBuf, Option<Vec<u8>>)>);
    let package_directory = RefCell::new(None::<tempfile::TempDir>);
    let exported_source = RefCell::new(None::<Vec<u8>>);
    let imported = std::cell::Cell::new(false);
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let window = weak.upgrade().unwrap();
            assert!(std::time::Instant::now() < deadline, "真实安装发现或设置预览超时");
            if window.get_target_scanning() {
                return;
            }
            if phase.get() == 0 {
                let targets = window.get_target_choices();
                let index = targets.iter().position(|target| target.title.starts_with("鼠须管"))
                    .expect("当前验证环境需要已安装的鼠须管");
                window.invoke_open_target_picker();
                assert!(window.get_dialog_open());
                assert!(window.invoke_target_select(index as i32));
                assert_eq!(window.get_target_title(), "鼠须管");
                assert!(window.get_about_components().iter().any(|row| {
                    row.name == "鼠须管" && row.version != "待确认" && row.evidence.contains("运行态待确认")
                }));
                let directory = state.borrow().directory.clone().expect("已选目标应提供配置目录");
                let path = directory.join("squirrel.custom.yaml");
                let bytes = match fs::read(&path) {
                    Ok(bytes) => Some(bytes),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => panic!("无法读取验证基线：{error}"),
                };
                *original.borrow_mut() = Some((path, bytes));
                click(&window, 28.0, 65.0);
                window.invoke_navigate(3);
                window.invoke_section(1);
                phase.set(1);
                return;
            }
            if phase.get() == 1 {
                if !window.get_settings_available() {
                    if window.get_can_retry() {
                        assert!(std::env::var_os("M5_VALIDATE_ISOLATED_WRITE").is_none(), "隔离环境应能读取并编辑前端配置");
                        assert!(!window.get_deploy_enabled());
                        assert!(!window.get_task_status().is_empty());
                        assert!(window.get_rows().row_count() == 0);
                        println!("Native selected Squirrel settings explicitly refused unsupported source");
                        phase.set(4);
                    } else {
                        return;
                    }
                } else {
                    assert!(window.get_about_components().iter().any(|row| {
                        row.name == "鼠须管配套试编译引擎" && !row.version.is_empty()
                            && row.evidence.contains("运行态待确认")
                    }));
                    let setting = window.get_rows().iter()
                        .find(|row| row.id == "squirrel.style/candidate_list_layout")
                        .expect("已读取目标应提供前端默认排列设置");
                    assert!(setting.editable);
                    assert!(setting.option_index == 0 || setting.option_index == 1);
                    assert_eq!(window.get_draft_count(), 0);
                    window.invoke_select_option(setting.id, 1 - setting.option_index);
                    phase.set(2);
                    return;
                }
            }
            if phase.get() == 2 {
                if window.get_draft_count() != 1 || !window.get_can_undo() { return; }
                assert!(window.get_preview_text().contains("squirrel.custom.yaml"));
                assert!(window.get_preview_text().contains("candidate_list_layout"));
                window.invoke_navigate(4);
                window.invoke_section(3);
                assert!(window.get_rows().iter().any(|row| {
                    row.id == "squirrel.style/candidate_list_layout" && row.status == "草稿"
                }));
                assert_eq!(window.get_draft_count(), 1);
                if let Some(expected_root) = std::env::var_os("M5_VALIDATE_ISOLATED_WRITE") {
                    let directory = state.borrow().directory.clone().unwrap().canonicalize().unwrap();
                    let expected_root = PathBuf::from(expected_root).canonicalize().unwrap();
                    let temporary = PathBuf::from(std::env::var_os("TMPDIR").expect("隔离写入需要 TMPDIR"))
                        .canonicalize().unwrap();
                    assert_eq!(directory, expected_root, "写入目标必须是约定的隔离目录");
                    assert!(directory.starts_with(&temporary) && directory != temporary,
                        "隔离写入目标必须位于本次临时工作区内");
                    *package_directory.borrow_mut() = Some(tempfile::tempdir_in(&temporary).unwrap());
                    window.invoke_deploy(1);
                    phase.set(5);
                } else {
                    window.invoke_draft_undo();
                    phase.set(3);
                }
                return;
            }
            if phase.get() == 5 {
                if window.get_draft_count() != 0 || !window.get_deploy_enabled() { return; }
                let baseline = original.borrow();
                let (path, expected) = baseline.as_ref().unwrap();
                assert_ne!(fs::read(path).ok().as_ref(), expected.as_ref(), "确认保存应改变隔离文件");
                *exported_source.borrow_mut() = Some(fs::read(path).unwrap());
                let package = package_directory.borrow().as_ref().unwrap().path().join("layout.rime-config.json");
                assert!(window.get_can_export_package());
                window.invoke_recovery_package(package.to_string_lossy().as_ref().into(), 0, false);
                phase.set(9);
                return;
            }
            if phase.get() == 9 {
                if window.get_recovery_busy() { return; }
                let package = package_directory.borrow().as_ref().unwrap().path().join("layout.rime-config.json");
                let content = fs::read_to_string(package).expect("应导出配置包");
                assert!(content.contains("style/candidate_list_layout"));
                assert!(!content.contains("comment_font_point"), "包中只迁移受支持的设置项");
                assert!(!content.contains("fixture default"), "本地注释保留在本地备份");
                window.invoke_recovery_action("open".into());
                phase.set(6);
                return;
            }
            if phase.get() == 6 {
                let versions = window.get_versions();
                let Some(index) = versions.iter().position(|version| version.contains("初始")) else { return };
                if !window.get_deploy_enabled() { return; }
                window.invoke_recovery_select(index as i32);
                window.invoke_recovery_action("review".into());
                phase.set(7);
                return;
            }
            if phase.get() == 7 {
                if !window.get_can_confirm_recovery() { return; }
                assert!(window.get_recovery_preview().contains("squirrel.custom.yaml"));
                window.invoke_recovery_confirm();
                phase.set(8);
                return;
            }
            if phase.get() == 8 {
                if window.get_can_confirm_recovery() || !window.get_deploy_enabled() { return; }
                assert_eq!(window.get_draft_count(), 0);
                println!("Native isolated Squirrel confirmed save and initial-version recovery passed");
                if !imported.get() {
                    let baseline = original.borrow();
                    let (path, expected) = baseline.as_ref().unwrap();
                    assert_eq!(fs::read(path).ok().as_ref(), expected.as_ref());
                    let package = package_directory.borrow().as_ref().unwrap().path().join("layout.rime-config.json");
                    assert!(window.get_can_import_package());
                    window.invoke_recovery_package(package.to_string_lossy().as_ref().into(), 0, true);
                    phase.set(10);
                    return;
                }
                println!("Native isolated Squirrel package export, conflict policy, confirmed import and rollback passed");
                phase.set(4);
            }
            if phase.get() == 10 {
                if window.get_recovery_busy() { return; }
                assert!(window.get_recovery_status().contains("保留本地"));
                assert!(!window.get_can_confirm_recovery());
                let baseline = original.borrow();
                let (path, expected) = baseline.as_ref().unwrap();
                assert_eq!(fs::read(path).ok().as_ref(), expected.as_ref(), "默认冲突策略保留本地文件");
                let package = package_directory.borrow().as_ref().unwrap().path().join("layout.rime-config.json");
                window.invoke_recovery_package(package.to_string_lossy().as_ref().into(), 1, true);
                phase.set(11);
                return;
            }
            if phase.get() == 11 {
                if window.get_recovery_busy() { return; }
                assert!(window.get_can_confirm_recovery());
                assert!(window.get_importing_recovery());
                assert!(window.get_recovery_preview().contains("candidate_list_layout"));
                let baseline = original.borrow();
                let (path, expected) = baseline.as_ref().unwrap();
                assert_eq!(fs::read(path).ok().as_ref(), expected.as_ref(), "导入预览保留原始配置");
                window.invoke_recovery_confirm();
                phase.set(12);
                return;
            }
            if phase.get() == 12 {
                if window.get_recovery_busy() { return; }
                assert!(!window.get_can_confirm_recovery());
                let baseline = original.borrow();
                let (path, _) = baseline.as_ref().unwrap();
                assert_eq!(fs::read(path).ok(), *exported_source.borrow(), "导入只改受支持字段并保留其余原始内容");
                imported.set(true);
                phase.set(6);
                return;
            }
            if phase.get() == 3 {
                if window.get_draft_count() != 0 || !window.get_can_redo() { return; }
                println!("Native selected Squirrel async read, helper identity, layout preview and undo passed");
                phase.set(4);
            }
            if phase.get() == 4 {
                let baseline = original.borrow();
                let (path, expected) = baseline.as_ref().unwrap();
                let actual = match fs::read(path) {
                    Ok(bytes) => Some(bytes),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => panic!("无法复核真实文件基线：{error}"),
                };
                assert_eq!(&actual, expected, "原生读取、预览和撤销应保留真实配置文件");
                window.invoke_navigate(2);
                assert!(window.get_resource_rows().iter().all(|row| row.status == "能力待确认"));
                println!("Native target discovery preserved actual source bytes and unknown runtime evidence");
                slint::quit_event_loop().unwrap();
            }
        },
    );
    window.run().unwrap();
}

fn main() {
    if std::env::var_os("M5_VALIDATE_DISCOVERY").is_some() {
        check_discovered_target();
        return;
    }
    let Some(directory) = std::env::var_os("M2_LAYOUT_EVIDENCE") else {
        println!("Native layout checks require M2_LAYOUT_EVIDENCE and an active desktop session");
        return;
    };
    let directory = PathBuf::from(directory);
    fs::create_dir_all(&directory).unwrap();
    window_chrome::backend_selector()
        .select()
        .expect("需要可用的真实桌面后端");
    let window = WorkbenchWindow::new().unwrap();
    let state = Rc::new(RefCell::new(workbench::Workbench::new(None, true).unwrap()));
    workbench::bind(&window, state.clone());
    window.set_inspector_open(true);
    // 此处只验证状态保持与中文字形。系统 IME 需要另行实机按键验收。
    window.set_test_text("中文输入 · 字体回退测试".into());
    window.invoke_change_number("menu/page_size".into(), 7);
    let initial_preview = window.get_preview_text();
    let initial_target = window.get_target_title();
    for page in [0, 1, 2, 4, 3] {
        window.invoke_navigate(page);
        assert_eq!(window.get_preview_text(), initial_preview);
        assert_eq!(window.get_target_title(), initial_target);
        assert_eq!(window.get_test_text(), "中文输入 · 字体回退测试");
    }
    // 拉长只读样本的标题和路径，检查两栏和三栏模式下的换行与控件定位。
    window.invoke_section(1);
    let mut layout_rows: Vec<_> = window.get_rows().iter().collect();
    let resource = layout_rows
        .iter_mut()
        .find(|row| row.id == "squirrel.style/font_face")
        .unwrap();
    resource.title = "候选窗使用的字体以及缺少字形时的回退字体".into();
    resource.path =
        "style/candidate_window/font_fallback/missing_glyph/optional_resource_identifier".into();
    window.set_rows(Rc::new(slint::VecModel::from(layout_rows)).into());
    let scenarios: Vec<(u32, i32)> = [960, 1080, 1120, 1280, 1440]
        .into_iter()
        .flat_map(|width| [(width, 1), (width, 2)])
        .collect();
    let has_deployer = std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_some()
        && std::env::var_os("RIME_GUI_TEST_ENGINE_VERSION").is_some();
    let check_auto = has_deployer && std::env::var_os("M3_VALIDATE_AUTOMATIC").is_some();
    let check_guided = std::env::var_os("M3_VALIDATE_GUIDED").is_some();
    let auto_start = std::cell::Cell::new(None::<std::time::Instant>);
    let step = Rc::new(RefCell::new((0usize, false)));
    let timer = slint::Timer::default();
    let weak = window.as_weak();
    let timer_state = step.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(220), move || {
        let window = weak.upgrade().unwrap();
        let mut cursor = timer_state.borrow_mut();
        if cursor.0 == scenarios.len() {
            if !cursor.1 {
                window.invoke_section(0);
                check_keyboard_routing(&window);
                check_modal_dismissal(&window);
                check_workbench_controls(&window);
                check_catalog_navigation(&window);
                check_recovery_preview(&window);
                check_resource_dialogs(&window, &directory);
                check_startup_and_preferences(&window, &directory);
                if check_guided { check_guided_settings(&window, &directory); }
                if check_auto {
                    assert!(!window.get_auto_enabled());
                    window.invoke_auto_set(true);
                    assert!(window.get_auto_status().contains("开启前已有"));
                    while window.get_draft_count() > 0 && window.get_can_undo() {
                        window.invoke_draft_undo();
                    }
                    assert_eq!(window.get_draft_count(), 0);
                    window.set_window_active(true);
                    window.invoke_change_number("menu/page_size".into(), 6);
                    window.invoke_change_number("menu/page_size".into(), 7);
                    assert!(window.get_auto_status().contains("等待合并"));
                    auto_start.set(Some(std::time::Instant::now()));
                } else {
                    window.invoke_deploy(0);
                    assert!(!window.get_deploy_enabled());
                    assert!(window.get_task_status().contains("正在校验"));
                }
                window.invoke_navigate(0);
                assert_eq!(window.get_selected_page(), 0);
                cursor.1 = true;
                return;
            }
            if !window.get_deploy_enabled() {
                return;
            }
            if let Some(start) = auto_start.get() {
                if !window.get_task_status().contains("模拟请求") {
                    assert!(start.elapsed() < Duration::from_secs(8), "自动部署没有从合并等待进入部署");
                    return;
                }
                assert!(start.elapsed() >= Duration::from_secs(2));
                assert!(window.get_auto_status().contains("已暂停"));
                assert_eq!(window.get_draft_count(), 0);
                window.invoke_change_number("menu/page_size".into(), 8);
                assert_eq!(window.get_draft_count(), 1);
                assert!(window.get_auto_status().contains("已暂停"));
                assert!(window.get_deploy_enabled());
                println!("Native two-second automatic deployment, pending state and manual retry passed");
                slint::quit_event_loop().unwrap();
                return;
            }
            if has_deployer {
                assert!(window.get_task_status().contains("生效待确认"));
                assert_eq!(window.get_draft_count(), 0);
            } else {
                assert!(window.get_task_status().contains("配置"));
                assert_eq!(window.get_draft_count(), 1);
            }
            println!("isolated deployment outcome: {}", window.get_task_status());
            slint::quit_event_loop().unwrap();
            return;
        }
        let (width, theme) = scenarios[cursor.0];
        if !cursor.1 {
            window.set_theme_preference(theme);
            window.window().set_size(slint::LogicalSize::new(width as f32, 820.0));
            cursor.1 = true;
            return;
        }
        let scale = window.window().scale_factor();
        let physical = window.window().size();
        let logical_width = physical.width as f32 / scale;
        assert!((logical_width - width as f32).abs() < 3.0, "窗口宽度不符合预期");
        assert_eq!(window.get_is_compact(), width < 1120);
        assert!(window.get_inspector_open());
        assert_eq!(window.get_inspector_panel_visible(), width >= 1120);
        assert_eq!(window.get_test_text(), "中文输入 · 字体回退测试");
        let name = format!("layout-{width}-theme-{theme}");
        save_snapshot(&window, directory.join(format!("{name}.ppm")));
        if width < 1120 {
            assert!(!window.get_inspector_drawer_visible());
            window.set_drawer_requested(true);
            assert!(window.get_inspector_drawer_visible());
            save_snapshot(&window, directory.join(format!("{name}-drawer.ppm")));
            click(&window, logical_width - 10.0, 240.0);
            assert!(window.get_inspector_drawer_visible(), "抽屉内留白保持抽屉打开");
            click(&window, 28.0, 65.0);
            assert!(!window.get_inspector_drawer_visible());
            assert_eq!(window.get_selected_page(), 3, "关闭抽屉不应切页");
            window.set_inspector_open(true);
        }
        fs::write(directory.join(format!("{name}.txt")), format!(
            "logical_width={logical_width}\nphysical_width={}\nphysical_height={}\nscale={scale}\ncompact={}\n",
            physical.width, physical.height, window.get_is_compact()
        )).unwrap();
        cursor.0 += 1;
        cursor.1 = false;
    });
    window.run().unwrap();
    assert_eq!(step.borrow().0, 10, "布局验证提前结束");
    assert!(state.borrow().sample_mode());
    println!("10 native layout scenarios completed");
}
