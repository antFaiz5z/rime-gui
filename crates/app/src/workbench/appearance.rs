//! 隔离鼠须管主题的已核实字段。实际安装的版本证据仍由平台适配器提供。

use rime_gui_core::{
    candidate_settings::{ColorFormat, Rgba, decode_color},
    config_yaml::ConfigValue,
};

pub(super) const SOURCE: &str = r#"style:
  color_scheme: graphite
  color_scheme_dark: graphite_dark
  candidate_list_layout: stacked
  text_orientation: horizontal
  private_style: keep
preset_color_schemes:
  graphite:
    back_color: 0xffffff
    color_space: srgb
  graphite_dark:
    back_color: 0x312c2a
    color_space: srgb
"#;

pub(super) const THEMES: [&str; 2] = ["graphite", "graphite_dark"];
pub(super) const LAYOUTS: [&str; 2] = ["stacked", "linear"];
pub(super) const ORIENTATIONS: [&str; 2] = ["horizontal", "vertical"];

pub(super) const VERIFIED_FIELDS: &[&str] = &[
    "preset_color_schemes/graphite/candidate_list_layout",
    "preset_color_schemes/graphite/text_orientation",
    "preset_color_schemes/graphite/back_color",
    "preset_color_schemes/graphite_dark/candidate_list_layout",
    "preset_color_schemes/graphite_dark/text_orientation",
    "preset_color_schemes/graphite_dark/back_color",
];

pub(super) fn color(raw: &str) -> Option<Rgba> {
    // SquirrelConfig.swift 只接受 0xBBGGRR 或 0xAABBGGRR，不承接小狼毫的简写。
    let digits = raw.strip_prefix("0x")?;
    matches!(digits.len(), 6 | 8)
        .then(|| decode_color(raw, ColorFormat::Abgr))
        .flatten()
}

pub(super) fn overrides(
    theme: &str,
    layout: &str,
    orientation: &str,
    background: &str,
) -> Vec<(String, ConfigValue)> {
    [
        ("candidate_list_layout", layout),
        ("text_orientation", orientation),
        ("back_color", background),
    ]
    .into_iter()
    .map(|(field, value)| {
        (
            format!("preset_color_schemes/{theme}/{field}"),
            ConfigValue::String(value.into()),
        )
    })
    .collect()
}
