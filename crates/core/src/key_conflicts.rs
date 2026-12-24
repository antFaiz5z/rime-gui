//! 按已知按键、条件和处理器顺序解释绑定冲突，保留来源以便界面定位。

use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Binding {
    /// 当前列表重排后仍保持稳定的记录标识。
    pub row_id: String,
    pub source: String,
    pub processor: String,
    /// 仅在实际处理器清单已知时填写。数值越小，处理越早。
    pub processor_order: Option<usize>,
    pub rule_order: usize,
    pub key: String,
    /// 保留配置中的原始条件。缺少条件时由调用方传入 None。
    pub condition: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictKind {
    /// 同一处理器、同一条件下重复绑定同一个键。
    Duplicate,
    /// 条件可能重叠，或前级处理器可能提前消费事件。
    PossibleInterception,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Conflict {
    pub kind: ConflictKind,
    pub normalized_key: String,
    pub earlier_row: String,
    pub later_row: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Analysis {
    pub conflicts: Vec<Conflict>,
    /// 无法确认按键语法、条件或顺序的行。界面应保留原值并说明未分析。
    pub unassessed_rows: Vec<String>,
}

/// 只规范化已识别修饰键的排列，不改写字母大小写或未知 X11 键名。
pub fn normalize_key(raw: &str) -> Option<String> {
    let mut parts = raw.split('+');
    let mut tokens: Vec<_> = parts.by_ref().collect();
    let key = tokens.pop()?;
    if !known_key(key) {
        return None;
    }
    let modifiers = ["Shift", "Control", "Alt", "Super", "Meta", "Release"];
    let mut seen = BTreeSet::new();
    for token in tokens {
        if !modifiers.contains(&token) || !seen.insert(token) {
            return None;
        }
    }
    let mut normalized: Vec<_> = modifiers.into_iter().filter(|m| seen.contains(m)).collect();
    normalized.push(key);
    Some(normalized.join("+"))
}

fn known_key(key: &str) -> bool {
    if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() {
        return true;
    }
    if let Some(number) = key.strip_prefix('F') {
        return number.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n))
            && !number.starts_with('0');
    }
    matches!(
        key,
        "space"
            | "Tab"
            | "ISO_Left_Tab"
            | "Return"
            | "Escape"
            | "BackSpace"
            | "Delete"
            | "Insert"
            | "Home"
            | "End"
            | "Page_Up"
            | "Page_Down"
            | "Left"
            | "Right"
            | "Up"
            | "Down"
            | "grave"
            | "minus"
            | "equal"
            | "comma"
            | "period"
            | "slash"
            | "backslash"
            | "semicolon"
            | "apostrophe"
            | "bracketleft"
            | "bracketright"
            | "Caps_Lock"
            | "Shift_L"
            | "Shift_R"
            | "Control_L"
            | "Control_R"
            | "Alt_L"
            | "Alt_R"
            | "Super_L"
            | "Super_R"
    )
}

fn known_condition(binding: &Binding) -> Option<&str> {
    match binding.condition.as_deref()? {
        when @ ("always" | "composing" | "has_menu" | "paging" | "predicting") => Some(when),
        _ => None,
    }
}

/// 调用方需传入当前方案实际生效的绑定，避免把被覆盖的全局规则重复计算。
/// 此处仅分析冲突风险，不模拟运行时状态，也不据此认定实际输入已被截获。
pub fn analyze(bindings: &[Binding]) -> Analysis {
    let mut analysis = Analysis::default();
    let mut known = Vec::new();
    let mut ids = BTreeSet::new();
    for binding in bindings {
        let parsed = (
            normalize_key(&binding.key),
            known_condition(binding),
            binding.processor_order,
        );
        let (Some(key), Some(condition), Some(_)) = parsed else {
            analysis.unassessed_rows.push(binding.row_id.clone());
            continue;
        };
        if binding.row_id.is_empty()
            || !ids.insert(binding.row_id.as_str())
            || binding.processor.is_empty()
        {
            analysis.unassessed_rows.push(binding.row_id.clone());
            continue;
        }
        known.push((binding, key, condition));
    }
    known.sort_by_key(|(b, _, _)| (b.processor_order, b.rule_order));
    for (index, (later, key, condition)) in known.iter().enumerate() {
        for (earlier, earlier_key, earlier_condition) in &known[..index] {
            if key != earlier_key {
                continue;
            }
            let kind = if earlier.processor == later.processor
                && earlier.processor_order == later.processor_order
                && earlier_condition == condition
            {
                ConflictKind::Duplicate
            } else {
                ConflictKind::PossibleInterception
            };
            analysis.conflicts.push(Conflict {
                kind,
                normalized_key: key.clone(),
                earlier_row: earlier.row_id.clone(),
                later_row: later.row_id.clone(),
            });
        }
    }
    analysis
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(id: &str, order: usize, key: &str, condition: &str) -> Binding {
        Binding {
            row_id: id.into(),
            source: "sample.schema.yaml".into(),
            processor: "key_binder".into(),
            processor_order: Some(2),
            rule_order: order,
            key: key.into(),
            condition: Some(condition.into()),
        }
    }

    #[test]
    fn normalization_preserves_case_and_rejects_unknown_syntax() {
        assert_eq!(
            normalize_key("Control+Shift+a").as_deref(),
            Some("Shift+Control+a")
        );
        assert_ne!(normalize_key("a"), normalize_key("A"));
        for raw in [
            "Ctrl+a",
            "Control+Control+a",
            "Control+",
            " a",
            "future_key",
            "F01",
        ] {
            assert_eq!(normalize_key(raw), None, "{raw}");
        }
    }

    #[test]
    fn distinguishes_duplicate_conditions_from_possible_overlap_and_source_order() {
        let mut previous = binding("source-rule", 0, "Control+Shift+a", "composing");
        previous.source = "default.yaml".into();
        let duplicate = binding("schema-rule", 1, "Shift+Control+a", "composing");
        let other_condition = binding("menu-rule", 2, "Shift+Control+a", "has_menu");
        let report = analyze(&[other_condition, duplicate, previous]);
        assert_eq!(report.conflicts.len(), 3);
        assert_eq!(report.conflicts[0].kind, ConflictKind::Duplicate);
        assert_eq!(report.conflicts[0].earlier_row, "source-rule");
        assert_eq!(report.conflicts[0].later_row, "schema-rule");
        assert!(
            report.conflicts[1..]
                .iter()
                .all(|c| c.kind == ConflictKind::PossibleInterception)
        );
    }

    #[test]
    fn earlier_processor_is_only_a_possible_interception() {
        let later = binding("key-rule", 0, "Tab", "always");
        let mut earlier = binding("ascii-rule", 0, "Tab", "always");
        earlier.processor = "ascii_composer".into();
        earlier.processor_order = Some(0);
        let report = analyze(&[later, earlier]);
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].kind, ConflictKind::PossibleInterception);
        assert_eq!(report.conflicts[0].earlier_row, "ascii-rule");
    }

    #[test]
    fn unknown_condition_key_and_order_are_explicitly_unassessed() {
        let known = binding("known", 0, "Tab", "always");
        let unknown_condition = binding("condition", 1, "Tab", "future");
        let unknown_key = binding("key", 2, "future_key", "always");
        let mut unknown_order = binding("order", 3, "Tab", "always");
        unknown_order.processor_order = None;
        let report = analyze(&[known, unknown_condition, unknown_key, unknown_order]);
        assert!(report.conflicts.is_empty());
        assert_eq!(report.unassessed_rows, ["condition", "key", "order"]);
    }
}
