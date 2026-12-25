//! 窗口装饰与顶部命令栏的宿主集成。

/// 应用和原生窗口验收共用同一组宿主窗口属性。
pub fn backend_selector() -> slint::BackendSelector {
    let selector = slint::BackendSelector::new();
    #[cfg(target_os = "macos")]
    let selector = selector.with_winit_window_attributes_hook(|attributes| {
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;

        // 保留原生窗口按钮、缩放和全屏，让内容直接延伸到透明标题栏。
        attributes
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
    });
    selector
}

/// 跟随宿主窗口焦点与 Linux 合成器协商的实际装饰状态。
pub fn observe_decoration(window: &crate::WorkbenchWindow) {
    use slint::ComponentHandle;
    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};

    let weak = window.as_weak();
    // Winit 的窗口过滤器只有一个槽位，后续宿主事件处理应合并在这里。
    window.window().on_winit_window_event(move |window, event| {
        if let WindowEvent::Focused(focused) = event
            && let Some(component) = weak.upgrade()
        {
            component.set_window_active(*focused);
        }
        if cfg!(target_os = "linux")
            && matches!(
                event,
                WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::RedrawRequested
            )
            && let Some(decorated) = window.with_winit_window(|window| window.is_decorated())
            && let Some(component) = weak.upgrade()
        {
            component.set_window_manager_decoration(decorated);
        }
        EventResult::Propagate
    });
}
