//! 候选位置、颜色通道和小狼毫布局的只读解释，不修改用户原始字段。

use std::collections::BTreeSet;

pub const WEASEL_BASELINE: &str = "e019e31f8b38b10c9a32f79285e07ea8eea6b7e5";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slot {
    pub position: usize,
    pub key: Option<char>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MenuIssue {
    InvalidPageSize,
    MissingKey(usize),
    MissingLabel(usize),
    DuplicateKey(char),
    ExtraKeys(usize),
    ExtraLabels(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuPreview {
    pub slots: Vec<Slot>,
    pub issues: Vec<MenuIssue>,
}

/// 输入必须是引擎解析后的同一菜单作用域。None 表示使用默认数字键与数字标签。
/// 多出的值报告出来并保留在调用方原字段中，预览不截断写回。
pub fn menu_slots(page_size: i64, keys: Option<&str>, labels: Option<&[String]>) -> MenuPreview {
    let mut preview = MenuPreview {
        slots: Vec::new(),
        issues: Vec::new(),
    };
    if !(1..=10).contains(&page_size) {
        preview.issues.push(MenuIssue::InvalidPageSize);
        return preview;
    }
    let size = page_size as usize;
    let custom_keys = keys.is_some();
    let keys: Vec<char> = keys.unwrap_or("1234567890").chars().collect();
    let mut seen = BTreeSet::new();
    for key in &keys {
        if !seen.insert(*key) && !preview.issues.contains(&MenuIssue::DuplicateKey(*key)) {
            preview.issues.push(MenuIssue::DuplicateKey(*key));
        }
    }
    if custom_keys && keys.len() > size {
        preview.issues.push(MenuIssue::ExtraKeys(keys.len() - size));
    }
    if let Some(labels) = labels
        && labels.len() > size
    {
        preview
            .issues
            .push(MenuIssue::ExtraLabels(labels.len() - size));
    }
    for index in 0..size {
        let key = keys.get(index).copied();
        let label = match labels {
            Some(labels) => labels.get(index).cloned(),
            None => Some(((index + 1) % 10).to_string()),
        };
        if key.is_none() {
            preview.issues.push(MenuIssue::MissingKey(index + 1));
        }
        if label.is_none() {
            preview.issues.push(MenuIssue::MissingLabel(index + 1));
        }
        preview.slots.push(Slot {
            position: index + 1,
            key,
            label,
        });
    }
    preview
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColorFormat {
    Abgr,
    Argb,
    Rgba,
}

impl ColorFormat {
    /// 格式必须来自已核实的目标主题，未知原值保持只读。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "abgr" => Some(Self::Abgr),
            "argb" => Some(Self::Argb),
            "rgba" => Some(Self::Rgba),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rgba {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

/// 复现固定 Weasel 提交的颜色语法及透明度规则，未知输入由调用方保留。
/// 读取依据为 e019e31 的 include/WeaselStyleColor.h 第 22–105 行。
/// https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L22-L105
pub fn decode_color(raw: &str, format: ColorFormat) -> Option<Rgba> {
    let channels = color_integer(raw, format)?.to_be_bytes();
    let (red, green, blue, alpha) = match format {
        ColorFormat::Abgr => (channels[3], channels[2], channels[1], channels[0]),
        ColorFormat::Argb => (channels[1], channels[2], channels[3], channels[0]),
        ColorFormat::Rgba => (channels[0], channels[1], channels[2], channels[3]),
    };
    Some(Rgba {
        red,
        green,
        blue,
        alpha,
    })
}

fn color_integer(raw: &str, format: ColorFormat) -> Option<u32> {
    let hexadecimal = raw
        .strip_prefix('#')
        .or_else(|| raw.strip_prefix("0x"))
        .or_else(|| raw.strip_prefix("0X"));
    let (value, opaque) = if let Some(digits) = hexadecimal {
        if !matches!(digits.len(), 3 | 4 | 6 | 8)
            || !digits.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
        let value = u32::from_str_radix(digits, 16).ok()?;
        let expanded = if digits.len() <= 4 {
            // 每个十六进制短通道复制为完整字节。
            digits.bytes().fold(0u32, |value, digit| {
                let nibble = char::from(digit).to_digit(16).unwrap_or_default();
                (value << 8) | (nibble * 17)
            })
        } else {
            value
        };
        (expanded, matches!(digits.len(), 3 | 6))
    } else {
        if raw.is_empty() || raw.len() > 10 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        // 超出 32 位的原值保持未知，避免 unsigned long 的宿主位宽造成截断差异。
        let value = raw.parse::<u32>().ok()?;
        (value, value <= 0x00ff_ffff)
    };
    Some(if opaque {
        match format {
            ColorFormat::Rgba => (value << 8) | 0xff,
            _ => value | 0xff00_0000,
        }
    } else {
        value
    })
}

pub fn encode_color(color: Rgba, format: ColorFormat) -> String {
    let Rgba {
        red,
        green,
        blue,
        alpha,
    } = color;
    let channels = match format {
        ColorFormat::Abgr => [alpha, blue, green, red],
        ColorFormat::Argb => [alpha, red, green, blue],
        ColorFormat::Rgba => [red, green, blue, alpha],
    };
    format!("0x{:08x}", u32::from_be_bytes(channels))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arrangement {
    Vertical,
    Horizontal,
    VerticalText,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub arrangement: Arrangement,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LegacyLayout {
    pub horizontal: Option<bool>,
    pub vertical_text: Option<bool>,
    pub fullscreen: Option<bool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LayoutPreview {
    pub layout: Layout,
    pub source: &'static str,
    pub unknown_type: Option<String>,
    pub legacy_present: bool,
}

/// 仅复现本目录固定 Weasel 提交的读取顺序。其他目标需独立版本证据。
/// initial 为适配器提供的已知初始样式，不能用假定默认值替代它。
pub fn weasel_layout(
    verified_commit: &str,
    initial: Layout,
    legacy: LegacyLayout,
    text_orientation: Option<&str>,
    layout_type: Option<&str>,
) -> Option<LayoutPreview> {
    if verified_commit != WEASEL_BASELINE {
        return None;
    }
    let mut layout = initial;
    let mut source = "宿主初始样式";
    if let Some(horizontal) = legacy.horizontal {
        layout.arrangement = if horizontal {
            Arrangement::Horizontal
        } else {
            Arrangement::Vertical
        };
        source = "style/horizontal";
    }
    let fullscreen = legacy.fullscreen.unwrap_or(false);
    let vertical = legacy.vertical_text.unwrap_or(false) || text_orientation == Some("vertical");
    if vertical {
        layout.arrangement = Arrangement::VerticalText;
        layout.fullscreen = fullscreen;
        source = if text_orientation == Some("vertical") {
            "style/text_orientation"
        } else {
            "style/vertical_text"
        };
    } else if fullscreen {
        layout.fullscreen = true;
        source = "style/fullscreen";
    }
    let mut unknown_type = None;
    if let Some(raw) = layout_type {
        let parsed = parse_layout(raw);
        match parsed {
            Some(next) => {
                layout = next;
                source = "style/layout/type";
            }
            None => unknown_type = Some(raw.into()),
        }
    }
    // 上游最后强制保留旧字段声明的全屏竖排，此组合优先于 layout/type。
    if fullscreen && vertical {
        layout = Layout {
            arrangement: Arrangement::VerticalText,
            fullscreen: true,
        };
        source = "全屏竖排兼容规则";
    }
    Some(LayoutPreview {
        layout,
        source,
        unknown_type,
        legacy_present: legacy.horizontal.is_some()
            || legacy.vertical_text.is_some()
            || legacy.fullscreen.is_some(),
    })
}

fn parse_layout(raw: &str) -> Option<Layout> {
    let (arrangement, fullscreen) = raw
        .strip_suffix("+fullscreen")
        .map_or((raw, false), |raw| (raw, true));
    let arrangement = match arrangement {
        "vertical" => Arrangement::Vertical,
        "horizontal" => Arrangement::Horizontal,
        "vertical_text" => Arrangement::VerticalText,
        _ => return None,
    };
    Some(Layout {
        arrangement,
        fullscreen,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_report_missing_duplicates_and_keep_labels_separate() {
        let labels = vec!["甲".into()];
        let preview = menu_slots(3, Some("aa"), Some(&labels));
        assert!(preview.issues.contains(&MenuIssue::DuplicateKey('a')));
        assert!(preview.issues.contains(&MenuIssue::MissingKey(3)));
        assert!(preview.issues.contains(&MenuIssue::MissingLabel(2)));
        assert_eq!(preview.slots[0].label.as_deref(), Some("甲"));
        assert_eq!(labels, ["甲"]);
        assert_eq!(menu_slots(10, None, None).slots[9].key, Some('0'));
        assert_eq!(
            menu_slots(0, None, None).issues,
            [MenuIssue::InvalidPageSize]
        );
        assert!(
            menu_slots(2, Some("abc"), None)
                .issues
                .contains(&MenuIssue::ExtraKeys(1))
        );
    }

    #[test]
    fn all_color_channels_and_alpha_round_trip() {
        let color = Rgba {
            red: 0x12,
            green: 0x34,
            blue: 0x56,
            alpha: 0x78,
        };
        for (format, raw) in [
            (ColorFormat::Abgr, "0x78563412"),
            (ColorFormat::Argb, "0x78123456"),
            (ColorFormat::Rgba, "0x12345678"),
        ] {
            assert_eq!(decode_color(raw, format), Some(color));
            assert_eq!(encode_color(color, format), raw);
        }
        assert_eq!(ColorFormat::parse("future"), None);
    }

    #[test]
    fn short_hex_and_decimal_preserve_explicit_or_implicit_alpha() {
        for (raw, format, canonical) in [
            ("#123", ColorFormat::Abgr, "0xff112233"),
            ("#123", ColorFormat::Argb, "0xff112233"),
            ("#123", ColorFormat::Rgba, "0x112233ff"),
            ("#8123", ColorFormat::Abgr, "0x88112233"),
            ("#8123", ColorFormat::Rgba, "0x88112233"),
            ("#123456", ColorFormat::Argb, "0xff123456"),
            ("0X123456", ColorFormat::Rgba, "0x123456ff"),
            ("0x00123456", ColorFormat::Abgr, "0x00123456"),
            ("0x00123456", ColorFormat::Rgba, "0x00123456"),
            ("0", ColorFormat::Abgr, "0xff000000"),
            ("0", ColorFormat::Rgba, "0x000000ff"),
            ("1193046", ColorFormat::Abgr, "0xff123456"),
            ("2014458966", ColorFormat::Argb, "0x78123456"),
        ] {
            let color = decode_color(raw, format).unwrap();
            assert_eq!(encode_color(color, format), canonical, "{raw}");
        }
        for raw in [
            "",
            "#",
            "0x",
            " 0",
            "+1",
            "-1",
            "#12",
            "0x12345",
            "#1234567",
            "#xyz",
            "4294967296",
            "12345678901",
        ] {
            assert_eq!(decode_color(raw, ColorFormat::Abgr), None, "{raw}");
        }
    }

    #[test]
    fn newer_layout_wins_except_pinned_fullscreen_vertical_compatibility() {
        let initial = Layout {
            arrangement: Arrangement::Vertical,
            fullscreen: false,
        };
        let legacy = LegacyLayout {
            horizontal: Some(false),
            ..LegacyLayout::default()
        };
        let preview =
            weasel_layout(WEASEL_BASELINE, initial, legacy, None, Some("horizontal")).unwrap();
        assert_eq!(preview.layout.arrangement, Arrangement::Horizontal);
        let legacy = LegacyLayout {
            vertical_text: Some(true),
            fullscreen: Some(true),
            ..legacy
        };
        let preview =
            weasel_layout(WEASEL_BASELINE, initial, legacy, None, Some("horizontal")).unwrap();
        assert_eq!(
            preview.layout,
            Layout {
                arrangement: Arrangement::VerticalText,
                fullscreen: true
            }
        );
        assert!(weasel_layout("unknown", initial, legacy, None, None).is_none());
        let preview = weasel_layout(
            WEASEL_BASELINE,
            initial,
            LegacyLayout::default(),
            None,
            Some("custom"),
        )
        .unwrap();
        assert_eq!(preview.unknown_type.as_deref(), Some("custom"));
        assert_eq!(preview.layout, initial);
    }
}
