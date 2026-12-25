use super::{Workbench, row};
use crate::SettingRowData;
use rime_gui_core::{
    config::{Field, Frontend, Scope},
    settings_catalog::{Catalog, SettingMetadata, WriteAccess},
};
use slint::{ModelRc, VecModel};
use std::rc::Rc;

const FRONTEND: Frontend = Frontend::Squirrel;
const GROUPS: [(&str, &str); 10] = [
    ("global", "全局与方案切换"),
    ("menu", "候选菜单"),
    ("keys", "中西文与按键"),
    ("spelling", "拼写与分段"),
    ("translator", "词典与翻译"),
    ("filter", "转换与标点"),
    ("schema", "方案与引擎"),
    ("frontend", "平台前端"),
    ("plugins", "插件与模型"),
    ("advanced", "高级与未适配"),
];

pub(super) fn metadata(id: &str) -> Option<&'static SettingMetadata> {
    Catalog::bundled().find(id)
}

pub(super) fn field(setting: &SettingMetadata) -> Field {
    Field {
        path: setting.path.clone(),
        component: setting.id.clone(),
        inherits_global: setting.scope.contains("default") || setting.path == "menu/page_size",
    }
}

pub(super) fn writable_scope(setting: &SettingMetadata) -> Option<Scope> {
    if !matches!(
        setting.path.as_str(),
        "menu/page_size" | "menu/page_down_cycle" | "menu/alternative_select_keys"
    ) {
        return None;
    }
    match setting.write_access(FRONTEND) {
        WriteAccess::Scalar(scope) => Some(scope),
        WriteAccess::ReadOnly(_) => None,
    }
}

pub(super) fn options(setting: &SettingMetadata) -> ModelRc<slint::SharedString> {
    let labels = Catalog::bundled()
        .options(&setting.id)
        .iter()
        .map(|option| option.label.as_str().into())
        .collect::<Vec<_>>();
    Rc::new(VecModel::from(labels)).into()
}

pub(super) fn rows(state: &Workbench) -> Vec<SettingRowData> {
    let matches = Catalog::bundled().search(FRONTEND, &state.query);
    let group_filter = match state.section {
        1 => &["menu"][..],
        2 => &["global", "keys", "filter"],
        3 => &["frontend"],
        4 => &["spelling", "translator", "schema", "plugins", "advanced"],
        _ => &[],
    };
    let mut rows = Vec::new();
    for (key, title) in GROUPS {
        if state.query.is_empty() && !group_filter.is_empty() && !group_filter.contains(&key) {
            continue;
        }
        let group_id = format!("catalog/{key}");
        let start = rows.len();
        for setting in matches.iter().copied().filter(|s| s.group == key) {
            if state.scope_filter.is_some_and(|scope| {
                setting.editing_scope() != Some(scope)
                    && !(setting.path == "menu/page_size" && scope == Scope::Global)
            }) {
                continue;
            }
            rows.push(setting_row(state, setting));
        }
        if rows.len() > start {
            let mut header = row(&group_id, title, key, "group", "", "", false);
            header.depth = 0;
            rows.insert(start, header);
        }
    }
    rows
}

fn setting_row(state: &Workbench, setting: &SettingMetadata) -> SettingRowData {
    let writable = writable_scope(setting);
    let guided = matches!(
        setting.id.as_str(),
        "engine-004"
            | "engine-042"
            | "engine-097"
            | "engine-121"
            | "squirrel.style/candidate_list_layout"
            | "squirrel.style/text_orientation"
            | "squirrel.preset_color_schemes/{theme}/back_color"
    );
    let editable = state.sample_mode() && (writable.is_some() || (guided && !state.busy));
    let kind = if guided && editable {
        "list"
    } else if !editable {
        "readonly"
    } else if !Catalog::bundled().options(&setting.id).is_empty() {
        "enum"
    } else {
        match setting.value_type.as_str() {
            "integer" => "number",
            "boolean" => "bool",
            _ => "text",
        }
    };
    let reason = if guided && editable {
        ""
    } else {
        match setting.write_access(FRONTEND) {
            WriteAccess::ReadOnly(reason) => reason,
            WriteAccess::Scalar(_) if !editable => "样本未验证此组件的写入资格",
            _ => "",
        }
    };
    let mut entry = row(
        &setting.id,
        &setting.label,
        &setting.path,
        kind,
        if guided && editable {
            "打开表单"
        } else if editable {
            ""
        } else {
            "未确认"
        },
        if editable { "未设置" } else { "只读" },
        editable,
    );
    entry.description = if reason.is_empty() {
        setting.description.clone()
    } else {
        format!("{} · {}", setting.description, reason)
    }
    .into();
    entry.options = options(setting);
    if kind == "number" && setting.path != "menu/page_size" {
        entry.minimum = i32::MIN;
        entry.maximum = i32::MAX;
    }
    entry
}

pub(super) fn inspector_details(setting: &SettingMetadata) -> String {
    let mut details = format!(
        "{}\n{} · {}\n{}",
        setting.path, setting.scope, setting.value_type, setting.description
    );
    if !setting.condition.is_empty() {
        details.push_str(&format!("\n{}", setting.condition));
    }
    for option in Catalog::bundled().options(&setting.id) {
        details.push_str(&format!(
            "\n{}（{}） · {}",
            option.label, option.raw, option.meaning
        ));
    }
    details
}
