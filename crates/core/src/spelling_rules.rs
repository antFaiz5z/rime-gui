//! 拼写运算的局部编辑。正则结果由引擎验证，简单字面规则提供注明范围的样例。
use crate::config_yaml::ConfigValue;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SchemeKind {
    FullPinyin,
    DoublePinyin,
    Wubi,
    Unknown,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Preset {
    Nl,
    Zh,
    En,
}
impl Preset {
    pub fn rules(self) -> [&'static str; 2] {
        match self {
            Self::Nl => ["derive/^n/l/", "derive/^l/n/"],
            Self::Zh => ["derive/^zh/z/", "derive/^z([^h])/zh$1/"],
            Self::En => ["derive/en$/eng/", "derive/eng$/en/"],
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Validation {
    Invalid(String),
    EngineRequired,
    LiteralPreview,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SamplePreview {
    pub values: Vec<String>,
    pub matched: bool,
    pub explanation: &'static str,
}

fn parts(rule: &str) -> Option<(&str, Vec<&str>)> {
    let end = rule.find(|c: char| !c.is_ascii_alphabetic())?;
    let op = &rule[..end];
    let delimiter = rule[end..].chars().next()?;
    if delimiter.is_ascii_alphanumeric() || delimiter.is_whitespace() {
        return None;
    }
    let mut sections = Vec::new();
    let body = &rule[end + delimiter.len_utf8()..];
    let mut start = 0;
    let mut escaped = false;
    for (index, c) in body.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == delimiter {
            sections.push(&body[start..index]);
            start = index + c.len_utf8();
        }
    }
    if escaped || start != body.len() {
        return None;
    }
    Some((op, sections))
}

/// 仅拒绝能明确识别的格式错误，其他规则交给兼容引擎判断。
pub fn validate(rule: &str) -> Validation {
    let operation = rule
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    if !matches!(
        operation,
        "erase" | "xform" | "derive" | "abbrev" | "fuzz" | "xlit"
    ) {
        return Validation::EngineRequired;
    }
    let Some((op, fields)) = parts(rule) else {
        return Validation::Invalid("规则分隔符未闭合或缺少运算名称".into());
    };
    let count = match op {
        "erase" => 1,
        "xform" | "derive" | "abbrev" | "fuzz" | "xlit" => 2,
        _ => return Validation::EngineRequired,
    };
    if fields.len() != count || fields[0].is_empty() {
        return Validation::Invalid("规则参数数量不符或匹配内容为空".into());
    }
    if op == "xlit" {
        return if fields[0].chars().count() != fields[1].chars().count() {
            Validation::Invalid("转写字符的数量不一致".into())
        } else {
            Validation::EngineRequired
        };
    }
    if !balanced_pattern(fields[0]) {
        return Validation::Invalid("匹配表达式的括号或转义未闭合".into());
    }
    if literal(fields[0]).is_some_and(|(_, prefix, suffix)| prefix || suffix)
        && fields
            .get(1)
            .is_none_or(|value| !value.contains(['$', '\\']))
    {
        Validation::LiteralPreview
    } else {
        Validation::EngineRequired
    }
}

fn balanced_pattern(pattern: &str) -> bool {
    let mut escaped = false;
    let mut group = 0usize;
    let mut class = false;
    for c in pattern.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if class {
            if c == ']' {
                class = false;
            }
            continue;
        }
        match c {
            '[' => class = true,
            '(' => group += 1,
            ')' if group == 0 => return false,
            ')' => group -= 1,
            _ => {}
        }
    }
    !escaped && !class && group == 0
}
fn literal(pattern: &str) -> Option<(&str, bool, bool)> {
    let beginning = pattern.starts_with('^');
    let ending = pattern.ends_with('$');
    let text = pattern.trim_start_matches('^').trim_end_matches('$');
    (!text.is_empty()
        && !text.contains([
            '^', '$', '.', '*', '+', '?', '[', ']', '(', ')', '{', '}', '|', '\\',
        ]))
    .then_some((text, beginning, ending))
}

pub fn preview(rule: &str, input: &str) -> Result<SamplePreview, String> {
    if validate(rule) != Validation::LiteralPreview {
        return Err("该规则需要兼容引擎校验，当前样例不能模拟其结果".into());
    }
    let (op, fields) = parts(rule).ok_or("规则格式无法识别")?;
    let (text, beginning, ending) = literal(fields[0]).ok_or("需要引擎正则匹配")?;
    let offset = if beginning {
        input.starts_with(text).then_some(0)
    } else {
        input
            .ends_with(text)
            .then_some(input.len().saturating_sub(text.len()))
    }
    .filter(|index| !ending || *index + text.len() == input.len());
    let mut values = vec![input.to_owned()];
    if let Some(offset) = offset {
        if op == "erase" {
            values.clear();
        } else {
            let mut next = input.to_owned();
            next.replace_range(offset..offset + text.len(), fields[1]);
            if matches!(op, "derive" | "abbrev" | "fuzz") {
                if next != input {
                    values.push(next);
                }
            } else {
                values = vec![next];
            }
        }
    }
    Ok(SamplePreview {
        values,
        matched: offset.is_some(),
        explanation: "单条字面规则样例，实际拼写结果由引擎确认",
    })
}

#[derive(Clone)]
pub struct Session {
    values: Vec<ConfigValue>,
}
impl Session {
    pub fn new(value: ConfigValue) -> Result<Self, String> {
        let values = match value {
            ConfigValue::EmptyList => Vec::new(),
            ConfigValue::List(values) => values,
            _ => return Err("拼写规则应为有序列表".into()),
        };
        Ok(Self { values })
    }
    pub fn rules(&self) -> &[ConfigValue] {
        &self.values
    }
    pub fn replace(&mut self, index: usize, rule: String) -> Result<(), String> {
        let value = self.values.get_mut(index).ok_or("规则位置不存在")?;
        if !matches!(value, ConfigValue::String(_)) {
            return Err("未知规则类型应保留原值".into());
        }
        if let Validation::Invalid(reason) = validate(&rule) {
            return Err(reason);
        }
        *value = ConfigValue::String(rule);
        Ok(())
    }
    pub fn add(&mut self, rule: String) -> Result<(), String> {
        if let Validation::Invalid(reason) = validate(&rule) {
            return Err(reason);
        }
        self.values.push(ConfigValue::String(rule));
        Ok(())
    }
    pub fn remove(&mut self, index: usize) -> Result<(), String> {
        if index >= self.values.len() {
            return Err("规则位置不存在".into());
        }
        self.values.remove(index);
        Ok(())
    }
    pub fn move_rule(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.values.len() || to >= self.values.len() {
            return Err("规则位置不存在".into());
        }
        let rule = self.values.remove(from);
        self.values.insert(to, rule);
        Ok(())
    }
    pub fn add_preset(&mut self, kind: SchemeKind, preset: Preset) -> Result<(), String> {
        if kind != SchemeKind::FullPinyin {
            return Err("此预设仅适用于已识别的全拼方案".into());
        }
        let rules = preset.rules();
        if self.values.iter().any(
            |value| matches!(value, ConfigValue::String(rule) if rules.contains(&rule.as_str())),
        ) {
            return Err("预设中已有规则，需逐条检查".into());
        }
        self.values
            .extend(rules.map(|rule| ConfigValue::String(rule.into())));
        Ok(())
    }
    pub fn finish(self) -> ConfigValue {
        if self.values.is_empty() {
            ConfigValue::EmptyList
        } else {
            ConfigValue::List(self.values)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_unknown_rules_and_orders_without_mutating_original() {
        let original = ConfigValue::List(vec![
            ConfigValue::String("custom/operation/".into()),
            ConfigValue::Bool(false),
        ]);
        let mut session = Session::new(original.clone()).unwrap();
        assert!(session.replace(1, "derive/^n/l/".into()).is_err());
        session.move_rule(1, 0).unwrap();
        assert_eq!(
            session.finish(),
            ConfigValue::List(vec![
                ConfigValue::Bool(false),
                ConfigValue::String("custom/operation/".into())
            ])
        );
        let _cancelled = Session::new(original.clone()).unwrap();
        assert_eq!(
            original,
            ConfigValue::List(vec![
                ConfigValue::String("custom/operation/".into()),
                ConfigValue::Bool(false)
            ])
        );
    }
    #[test]
    fn presets_are_full_pinyin_only_and_duplicate_check_is_atomic() {
        let mut session = Session::new(ConfigValue::EmptyList).unwrap();
        for kind in [
            SchemeKind::DoublePinyin,
            SchemeKind::Wubi,
            SchemeKind::Unknown,
        ] {
            assert!(session.add_preset(kind, Preset::Nl).is_err());
        }
        session
            .add_preset(SchemeKind::FullPinyin, Preset::Zh)
            .unwrap();
        assert!(
            session
                .add_preset(SchemeKind::FullPinyin, Preset::Zh)
                .is_err()
        );
        assert_eq!(session.rules().len(), 2);
    }
    #[test]
    fn invalid_rules_and_engine_only_regex_are_distinguished() {
        for rule in [
            "derive/^n/l",
            "derive/(abc/x/",
            "xform/[abc/x/",
            "xlit/ab/c/",
        ] {
            assert!(matches!(validate(rule), Validation::Invalid(_)), "{rule}");
        }
        assert_eq!(
            validate("derive/^z([^h])/zh$1/"),
            Validation::EngineRequired
        );
        assert_eq!(validate("custom/operation/"), Validation::EngineRequired);
        let result = preview("derive/^n/l/", "ni").unwrap();
        assert_eq!(result.values, ["ni", "li"]);
        assert!(result.matched);
        assert_eq!(
            preview("derive/en$/eng/", "fen").unwrap().values,
            ["fen", "feng"]
        );
        assert!(preview("derive/^z([^h])/zh$1/", "zan").is_err());
    }
}
