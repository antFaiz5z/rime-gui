//! 关于页只读投影。目标版本与输入法快捷键分别依赖探测和确认部署证据。

use rime_gui_core::{
    config::{ConfigTarget, Frontend},
    deployment::ConfirmedConfig,
};

pub(super) struct Component {
    pub name: String,
    pub version: String,
    pub evidence: String,
    pub project: i32,
}

pub(super) fn component_group(component: &Component) -> usize {
    match component.project {
        6..=8 => 1,
        9 | 10 => 2,
        0 if component.name.contains("脚本") || component.name.contains("模型") => 3,
        _ => 0,
    }
}

pub(super) fn project_url(project: i32) -> Option<&'static str> {
    match project {
        1 => Some("https://github.com/rime/squirrel"),
        2 => Some("https://github.com/rime/weasel"),
        3 => Some("https://github.com/fcitx/fcitx5-rime"),
        4 => Some("https://github.com/rime/ibus-rime"),
        5 => Some("https://github.com/rime/librime"),
        6 => Some("https://github.com/hchunhui/librime-lua"),
        7 => Some("https://github.com/lotem/librime-octagram"),
        8 => Some("https://github.com/rime/librime-predict"),
        9 => Some("https://github.com/rime/plum"),
        10 => Some("https://github.com/lotem/rime-cli"),
        11 => Some("https://github.com/fcitx/fcitx5"),
        12 => Some("https://github.com/ibus/ibus"),
        _ => None,
    }
}

pub(super) fn components(frontend: Option<Frontend>) -> Vec<Component> {
    let mut rows = vec![Component {
        name: "松烟墨（rime-gui）".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        evidence: format!(
            "应用构建元数据 · {} · {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        project: 0,
    }];
    let mut add = |name: &str, project: i32, reason: &str| {
        rows.push(Component {
            name: name.into(),
            version: "待确认".into(),
            evidence: reason.into(),
            project,
        })
    };
    match frontend {
        Some(Frontend::Squirrel) => add("鼠须管", 1, "所选目标 · 等待安装版本探测"),
        Some(Frontend::Weasel) => add("小狼毫", 2, "所选目标 · 等待安装版本探测"),
        Some(Frontend::Fcitx5) => {
            add("Fcitx 5", 11, "输入法框架 · 等待安装版本探测");
            add("Fcitx5-Rime", 3, "Rime 接入组件 · 等待安装版本探测");
        }
        Some(Frontend::IBus) => {
            add("IBus", 12, "输入法框架 · 等待安装版本探测");
            add("IBus-Rime", 4, "Rime 接入组件 · 等待安装版本探测");
        }
        None => add("输入法前端", 0, "尚未选择并验证管理目标"),
    }
    add("librime", 5, "等待目标前端运行时或发行清单证据");
    add("librime-lua", 6, "等待目标模块能力和独立版本证据");
    add("librime-octagram", 7, "等待目标模块能力和独立版本证据");
    add("librime-predict", 8, "等待目标模块能力和独立版本证据");
    add("Plum", 9, "等待已安装配方的来源及提交记录");
    add("rime-cli（可选）", 10, "等待本机可选工具版本证据");
    add("Lua 脚本与模型资源", 0, "等待受管资源清单");
    rows.push(Component {
        name: "内置配方库 rime-plum".into(),
        version: rime_gui_core::recipe_catalog::PLUM_VERSION.into(),
        evidence: "当前构建的锁定 Rust 依赖".into(),
        project: 10,
    });
    rows
}

/// 版本摘要排除路径、快捷键和测试输入，只复制固定组件名、版本与证据状态。
pub(super) fn version_summary(components: &[Component]) -> String {
    components
        .iter()
        .map(|row| format!("{} · {} · {}", row.name, row.version, row.evidence))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 快捷键读取入口不接受草稿或已保存计划。确认快照必须属于当前管理目标。
pub(super) fn confirmed_shortcuts<'a>(
    target: &ConfigTarget,
    confirmed: Option<&'a ConfirmedConfig>,
) -> Option<&'a str> {
    confirmed
        .filter(|snapshot| snapshot.target() == target)
        .map(ConfirmedConfig::yaml)
}

pub(super) fn tool_shortcuts() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘ K · 聚焦搜索\n⌘ I · 显示或收起检视栏\n⌘ Z · 撤销草稿\n⌘ Shift Z / ⌘ Y · 重做草稿\n↑ / ↓ · 弹出菜单中选择\nEnter · 确认单值或当前菜单选项\nTab / Shift+Tab · 移动焦点\nEsc · 取消局部编辑、菜单或弹窗\n输入框内使用系统的复制、粘贴与局部撤销。"
    } else {
        "Ctrl + K · 聚焦搜索\nCtrl + I · 显示或收起检视栏\nCtrl + Z · 撤销草稿\nCtrl + Shift + Z / Ctrl + Y · 重做草稿\n↑ / ↓ · 弹出菜单中选择\nEnter · 确认单值或当前菜单选项\nTab / Shift+Tab · 移动焦点\nEsc · 取消局部编辑、菜单或弹窗\n输入框内使用系统的复制、粘贴与局部撤销。"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_versions_are_explicit_about_unverified_target_evidence() {
        for frontend in [
            Frontend::Squirrel,
            Frontend::Weasel,
            Frontend::Fcitx5,
            Frontend::IBus,
        ] {
            let rows = components(Some(frontend));
            assert_eq!(rows[0].version, env!("CARGO_PKG_VERSION"));
            assert!(
                rows.iter()
                    .skip(1)
                    .filter(|row| row.name != "内置配方库 rime-plum")
                    .all(|row| row.version == "待确认")
            );
            assert!(
                rows.iter()
                    .any(|row| row.name == "内置配方库 rime-plum" && row.version == "0.4.0")
            );
            for row in rows {
                assert!(row.project == 0 || project_url(row.project).is_some());
            }
        }
        assert_eq!(project_url(-1), None);
        assert_eq!(project_url(999), None);
        let summary = version_summary(&components(None));
        assert!(!summary.contains("/Users/"));
        assert!(!summary.contains("/home/"));
    }
}

pub(super) fn input_shortcuts(
    target: &ConfigTarget,
    confirmed: Option<&ConfirmedConfig>,
    pending: bool,
) -> String {
    let Some(yaml) = confirmed_shortcuts(target, confirmed) else {
        return "生效待确认。当前目标尚无可核实的部署快照。".into();
    };
    let mut lines = vec![format!("方案 {} · 上次确认部署", target.schema)];
    if pending {
        lines.push("当前修改的生效结果待核对，显示上次确认的绑定。".into());
    }
    match input_rows(yaml) {
        Ok(rows) if rows.is_empty() => lines.push("确认快照中未提供可展示的绑定。".into()),
        Ok(rows) => lines.extend(rows),
        Err(error) => lines.push(format!("确认快照的快捷键结构无法安全解析 · {error}")),
    }
    lines.join("\n")
}

fn input_rows(yaml: &str) -> Result<Vec<String>, String> {
    use rime_gui_core::config_yaml::{ConfigValue, compiled_value};
    let mut rows = Vec::new();
    let read = |path| compiled_value(yaml, path).map_err(|error| error.to_string());
    if let Some(ConfigValue::List(keys)) = read("switcher/hotkeys")? {
        for key in keys {
            if let ConfigValue::String(key) = key {
                rows.push(format!("打开方案菜单 · {key} · switcher/hotkeys"));
            }
        }
    }
    if let Some(ConfigValue::Map(keys)) = read("ascii_composer/switch_key")? {
        for (key, value) in keys {
            if let ConfigValue::String(action) = value {
                if action == "noop" {
                    continue;
                }
                let label = match action.as_str() {
                    "commit_code" => "提交编码并切换",
                    "commit_text" => "提交候选并切换",
                    "clear" => "清除编码并切换",
                    "inline_ascii" | "set_ascii_mode" | "unset_ascii_mode"
                        if key == "Caps_Lock" =>
                    {
                        "清除编码并切换"
                    }
                    "inline_ascii" => "临时英文",
                    "set_ascii_mode" => "切换英文",
                    "unset_ascii_mode" => "切换中文",
                    _ => "自定义动作",
                };
                rows.push(format!(
                    "{label} · {key} · ascii_composer/switch_key · {action}"
                ));
            }
        }
    }
    if let Some(ConfigValue::List(bindings)) = read("key_binder/bindings")? {
        for (index, binding) in bindings.into_iter().enumerate() {
            let ConfigValue::Map(fields) = binding else {
                continue;
            };
            let text = |name: &str| {
                fields.iter().find_map(|(key, value)| {
                    if key == name
                        && let ConfigValue::String(value) = value
                    {
                        return Some(value.as_str());
                    }
                    None
                })
            };
            let Some(key) = text("accept") else {
                continue;
            };
            let condition = match text("when") {
                Some("always") => "始终",
                Some("composing") => "组字时",
                Some("has_menu") => "存在候选菜单时",
                Some("paging") => "已翻页时",
                Some("predicting") => "预测状态时",
                Some(custom) => custom,
                None => "条件未指定",
            };
            let action = [
                "send",
                "send_sequence",
                "toggle",
                "set_option",
                "unset_option",
                "select",
            ]
            .into_iter()
            .find_map(|name| text(name).map(|value| format!("{name} {value}")))
            .unwrap_or_else(|| "自定义绑定".into());
            rows.push(format!(
                "{action} · {key} · {condition} · key_binder/bindings/@{index}"
            ));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn compiled_binding_projection_keeps_rule_order_and_distinct_conditions() {
        let yaml = "switcher:\n  hotkeys: [F4, F9]\nascii_composer:\n  switch_key:\n    Shift_L: commit_code\n    Caps_Lock: inline_ascii\n    Shift_R: noop\nkey_binder:\n  bindings:\n    - {when: composing, accept: Tab, send: Right}\n    - {when: has_menu, accept: Tab, toggle: future_option}\n";
        let rows = input_rows(yaml).unwrap();
        assert!(rows[0].contains("F4"));
        assert!(rows[1].contains("F9"));
        assert!(
            rows.iter()
                .any(|row| row.contains("Caps_Lock") && row.contains("清除编码"))
        );
        assert!(!rows.iter().any(|row| row.contains("Shift_R")));
        assert!(rows[4].contains("组字时") && rows[4].contains("/@0"));
        assert!(rows[5].contains("存在候选菜单时") && rows[5].contains("/@1"));
    }

    #[test]
    fn target_without_confirmed_deployment_cannot_show_saved_hotkeys() {
        let mut state = super::super::Workbench::new(None, true).unwrap();
        state.edit(
            "menu/page_size",
            rime_gui_core::config_yaml::ConfigValue::Integer(7),
        );
        let sample = state.sample.as_ref().unwrap();
        assert!(input_shortcuts(&sample.target, None, true).contains("生效待确认"));
        assert!(
            confirmed_shortcuts(&sample.target, sample.deployments.confirmed(&sample.target))
                .is_none()
        );
    }
}

#[cfg(test)]
mod confirmed_tests {
    use super::*;
    use rime_gui_core::{
        config::{ChangePlan, Field, Scope},
        config_engine::{EngineCompiler, EngineIdentity},
        config_yaml::{ConfigValue, PatchEdit},
        deployment::{DeploymentAdapter, DeploymentResult, DeploymentTicket},
    };
    use std::time::Duration;

    #[test]
    fn saving_f9_keeps_f4_until_actual_deployment_is_confirmed() {
        let Some(binary) = std::env::var_os("RIME_GUI_TEST_DEPLOYER") else {
            return;
        };
        let identity = EngineIdentity {
            version: std::env::var("RIME_GUI_TEST_ENGINE_VERSION").unwrap(),
            modules: Vec::new(),
        };
        let compiler =
            EngineCompiler::new(binary.into(), identity.clone(), Duration::from_secs(6)).unwrap();
        let mut state = super::super::Workbench::new(None, true).unwrap();
        let sample = state.sample.as_mut().unwrap();
        sample.sources.insert(
            "synthetic.schema.yaml".into(),
            "schema:\n  schema_id: synthetic\n  name: Test\nswitcher:\n  hotkeys: [F4]\n".into(),
        );
        let plan =
            ChangePlan::capture(&sample.store, sample.target.clone(), &super::super::names())
                .unwrap();
        let valid = plan
            .clone()
            .try_compile(&compiler, &identity, &sample.sources)
            .unwrap();
        let yaml = valid.preview().compiled_yaml.clone();
        sample.deployments.apply(&sample.store, valid).unwrap();
        struct Observed(String);
        impl DeploymentAdapter for Observed {
            fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
                DeploymentResult::Confirmed {
                    observed_yaml: self.0.clone(),
                }
            }
        }
        sample
            .deployments
            .request_saved(&sample.store, &sample.target, &mut Observed(yaml))
            .unwrap();
        let mut saved = plan;
        saved
            .edit(
                Scope::Schema,
                &Field {
                    path: "switcher/hotkeys".into(),
                    component: "switcher".into(),
                    inherits_global: false,
                },
                &PatchEdit::Set(ConfigValue::List(vec![ConfigValue::String("F9".into())])),
            )
            .unwrap();
        let valid = saved
            .try_compile(&compiler, &identity, &sample.sources)
            .unwrap();
        sample.deployments.apply(&sample.store, valid).unwrap();
        let text = input_shortcuts(
            &sample.target,
            sample.deployments.confirmed(&sample.target),
            true,
        );
        assert!(text.contains("F4"));
        assert!(!text.contains("F9"));
        assert!(text.contains("待核对"));
    }
}
