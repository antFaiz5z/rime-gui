//! 有序集合的保守解析和局部编辑会话。
use super::{ConfigValue, YamlError, delimiter, error, scalar, unquote};
use std::collections::HashSet;

const MAX_DEPTH: usize = 32;

pub fn parse(text: &str) -> Result<ConfigValue, YamlError> {
    if text.len() > 256 * 1024 {
        return Err(error("结构化值超出大小限制"));
    }
    if text.trim_start().starts_with(['[', '{']) {
        return flow(text.trim(), 0);
    }
    let mut lines = Vec::new();
    for line in text.lines() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        let content = &line[indent..];
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if content.contains('\t') {
            return Err(error("结构化值含制表符"));
        }
        let end = delimiter(content, '#')?.unwrap_or(content.len());
        lines.push((indent, content[..end].trim_end().to_owned()));
    }
    let mut cursor = 0;
    let value = block(&lines, &mut cursor, 0)?;
    if cursor != lines.len() {
        return Err(error("集合缩进不明确"));
    }
    Ok(value)
}

fn split(text: &str, separator: char) -> Result<Vec<&str>, YamlError> {
    let mut quote = None;
    let mut escaped = false;
    let mut stack = Vec::new();
    let mut result = Vec::new();
    let mut start = 0;
    for (offset, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && c == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if c == active {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '[' | '{' => stack.push(c),
            ']' | '}' => {
                if stack.pop() != Some(if c == ']' { '[' } else { '{' }) {
                    return Err(error("集合括号不匹配"));
                }
            }
            x if x == separator && stack.is_empty() => {
                result.push(text[start..offset].trim());
                start = offset + c.len_utf8();
            }
            _ => {}
        }
    }
    if quote.is_some() || !stack.is_empty() {
        return Err(error("集合未闭合"));
    }
    result.push(text[start..].trim());
    Ok(result)
}

fn flow(text: &str, depth: usize) -> Result<ConfigValue, YamlError> {
    if depth > MAX_DEPTH {
        return Err(error("集合嵌套过深"));
    }
    let text = text.trim();
    if text == "[]" {
        return Ok(ConfigValue::EmptyList);
    }
    if text == "{}" {
        return Ok(ConfigValue::EmptyMap);
    }
    if text.starts_with('[') && text.ends_with(']') {
        let values = split(&text[1..text.len() - 1], ',')?
            .into_iter()
            .map(|item| flow(item, depth + 1))
            .collect::<Result<_, _>>()?;
        return Ok(ConfigValue::List(values));
    }
    if text.starts_with('{') && text.ends_with('}') {
        let mut members = Vec::new();
        for item in split(&text[1..text.len() - 1], ',')? {
            let colon = delimiter(item, ':')?.ok_or_else(|| error("映射成员缺少冒号"))?;
            let key = checked_key(&item[..colon], &members)?;
            members.push((key, flow(item[colon + 1..].trim(), depth + 1)?));
        }
        return Ok(ConfigValue::Map(members));
    }
    if text.starts_with(['[', '{']) {
        return Err(error("集合未闭合"));
    }
    scalar(text)
}

fn checked_key(text: &str, members: &[(String, ConfigValue)]) -> Result<String, YamlError> {
    let key = unquote(text.trim())?;
    if key.is_empty() || key == "<<" || members.iter().any(|(existing, _)| existing == &key) {
        return Err(error("映射含重复键或不支持的合并键"));
    }
    Ok(key)
}

fn block(
    lines: &[(usize, String)],
    cursor: &mut usize,
    depth: usize,
) -> Result<ConfigValue, YamlError> {
    if depth > MAX_DEPTH {
        return Err(error("集合嵌套过深"));
    }
    let (indent, first) = lines
        .get(*cursor)
        .ok_or_else(|| error("空节点需要明确类型"))?;
    let indent = *indent;
    let list = first.starts_with("- ") || first == "-";
    let mut values = Vec::new();
    let mut members = Vec::new();
    while let Some((level, text)) = lines.get(*cursor) {
        if *level < indent {
            break;
        }
        if *level != indent {
            return Err(error("集合缩进不明确"));
        }
        let text = text.clone();
        *cursor += 1;
        if list {
            let content = text
                .strip_prefix('-')
                .filter(|_| text == "-" || text.starts_with("- "))
                .ok_or_else(|| error("列表与映射不能混排"))?
                .trim_start();
            if content.is_empty() {
                if lines.get(*cursor).is_none_or(|(next, _)| *next <= indent) {
                    return Err(error("空列表项需要明确类型"));
                }
                values.push(block(lines, cursor, depth + 1)?);
            } else if !content.starts_with(['\'', '"', '[', '{'])
                && delimiter(content, ':')?.is_some()
            {
                // 将首成员与后续同缩进成员作为一个映射解析。
                let mut row = vec![(indent + 2, content.to_owned())];
                while let Some((level, text)) = lines.get(*cursor) {
                    if *level <= indent {
                        break;
                    }
                    row.push((*level, text.clone()));
                    *cursor += 1;
                }
                let mut inner = 0;
                let value = block(&row, &mut inner, depth + 1)?;
                if inner != row.len() {
                    return Err(error("列表映射缩进不明确"));
                }
                values.push(value);
            } else {
                values.push(flow(content, depth + 1)?);
            }
        } else {
            let colon = delimiter(&text, ':')?.ok_or_else(|| error("映射成员缺少冒号"))?;
            let key = checked_key(&text[..colon], &members)?;
            let content = text[colon + 1..].trim_start();
            let value = if content.is_empty() {
                if lines.get(*cursor).is_none_or(|(next, _)| *next <= indent) {
                    return Err(error("空映射成员需要明确类型"));
                }
                block(lines, cursor, depth + 1)?
            } else {
                flow(content, depth + 1)?
            };
            members.push((key, value));
        }
    }
    Ok(if list {
        ConfigValue::List(values)
    } else {
        ConfigValue::Map(members)
    })
}

pub fn render(value: &ConfigValue) -> Result<String, YamlError> {
    fn inner(value: &ConfigValue, depth: usize) -> Result<String, YamlError> {
        if depth > MAX_DEPTH {
            return Err(error("集合嵌套过深"));
        }
        match value {
            ConfigValue::List(values) => Ok(format!(
                "[{}]",
                values
                    .iter()
                    .map(|value| inner(value, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(", ")
            )),
            ConfigValue::Map(members) => {
                let mut seen = HashSet::new();
                let mut output = Vec::new();
                for (key, value) in members {
                    if key.is_empty() || key == "<<" || !seen.insert(key) {
                        return Err(error("映射含重复键或不支持的合并键"));
                    }
                    output.push(format!(
                        "{}: {}",
                        super::render(&ConfigValue::String(key.clone()))?,
                        inner(value, depth + 1)?
                    ));
                }
                Ok(format!("{{{}}}", output.join(", ")))
            }
            _ => super::render(value),
        }
    }
    inner(value, 0)
}

/// 局部操作只有 finish 返回后才交由调用方建立一条草稿。丢弃会话即取消。
#[derive(Clone)]
pub struct ValueEditor {
    value: ConfigValue,
}
impl ValueEditor {
    pub fn new(value: ConfigValue) -> Self {
        Self { value }
    }
    pub fn value(&self) -> &ConfigValue {
        &self.value
    }
    pub fn replace(&mut self, value: ConfigValue) -> Result<(), YamlError> {
        render(&value)?;
        self.value = value;
        Ok(())
    }
    pub fn move_item(&mut self, from: usize, to: usize) -> Result<(), YamlError> {
        match &mut self.value {
            ConfigValue::List(items) if from < items.len() && to < items.len() => {
                let value = items.remove(from);
                items.insert(to, value);
            }
            ConfigValue::Map(items) if from < items.len() && to < items.len() => {
                let value = items.remove(from);
                items.insert(to, value);
            }
            _ => return Err(error("重排位置无效")),
        }
        Ok(())
    }
    pub fn set_member(&mut self, key: &str, value: ConfigValue) -> Result<(), YamlError> {
        let ConfigValue::Map(members) = &self.value else {
            return Err(error("当前值不是映射"));
        };
        let mut members = members.clone();
        if let Some((_, member)) = members.iter_mut().find(|(name, _)| name == key) {
            *member = value;
        } else {
            members.push((key.to_owned(), value));
        }
        self.replace(ConfigValue::Map(members))
    }
    pub fn finish(self) -> Result<ConfigValue, YamlError> {
        render(&self.value)?;
        Ok(self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_yaml::{PatchEdit, edit_patch, patch_value};
    #[test]
    fn ordered_mapping_rows_preserve_unknown_members_and_other_source_bytes() {
        let source = "# header\r\npatch:\r\n  rules:\r\n    - when: composing\r\n      accept: Tab\r\n      unknown: [false, 0, 'keep']\r\n    - when: always\r\n      accept: Return\r\n  other: 'unchanged' # comment\r\n";
        let original = patch_value(source, "rules").unwrap().unwrap();
        let mut editor = ValueEditor::new(original.clone());
        editor.move_item(0, 1).unwrap();
        let edited = editor.finish().unwrap();
        let next = edit_patch(Some(source), "rules", &PatchEdit::Set(edited.clone()))
            .unwrap()
            .unwrap();
        assert!(next.starts_with("# header\r\npatch:\r\n"));
        assert!(next.ends_with("  other: 'unchanged' # comment\r\n"));
        assert_eq!(patch_value(&next, "rules").unwrap(), Some(edited));
        assert_eq!(
            edit_patch(Some(source), "rules", &PatchEdit::Set(original))
                .unwrap()
                .unwrap(),
            source
        );
    }
    #[test]
    fn compiled_collections_and_commented_blocks_remain_safe() {
        let yaml = "switcher:\n  hotkeys:\n    - Control+grave\n    - F4\nascii_composer:\n  switch_key:\n    Shift_L: commit_code\n    Control_L: noop\n";
        assert!(
            matches!(crate::config_yaml::compiled_value(yaml, "switcher/hotkeys").unwrap(), Some(ConfigValue::List(values)) if values.len() == 2)
        );
        assert!(
            matches!(crate::config_yaml::compiled_value(yaml, "ascii_composer/switch_key").unwrap(), Some(ConfigValue::Map(values)) if values.len() == 2)
        );
        let source = "patch:\n  items:\n    - one # custom note\n    - two\n";
        let original = patch_value(source, "items").unwrap().unwrap();
        assert_eq!(
            edit_patch(Some(source), "items", &PatchEdit::Set(original))
                .unwrap()
                .unwrap(),
            source
        );
        assert!(
            edit_patch(
                Some(source),
                "items",
                &PatchEdit::Set(ConfigValue::EmptyList)
            )
            .is_err()
        );
        assert!(edit_patch(Some(source), "items", &PatchEdit::Inherit).is_err());
    }
    #[test]
    fn union_member_updates_preserve_order_and_cancel_is_local() {
        let value = parse("{enabled: false, custom: [0, 'a'], mode: 'old'}").unwrap();
        let mut editor = ValueEditor::new(value.clone());
        editor.set_member("mode", ConfigValue::Bool(true)).unwrap();
        assert_eq!(
            value,
            parse("{enabled: false, custom: [0, 'a'], mode: 'old'}").unwrap()
        );
        let ConfigValue::Map(members) = editor.finish().unwrap() else {
            panic!()
        };
        assert_eq!(
            members
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["enabled", "custom", "mode"]
        );
    }
    #[test]
    fn rejects_alias_duplicate_and_bad_indentation_without_mutation() {
        for text in [
            "[a, *alias]",
            "{a: 1, a: 2}",
            "[a,",
            "\n  a: 1\n   b: 2",
            "\n  - x\n  a: 2",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        let mut editor = ValueEditor::new(ConfigValue::List(vec![ConfigValue::Integer(0)]));
        assert!(editor.move_item(0, 2).is_err());
        assert_eq!(
            editor.value(),
            &ConfigValue::List(vec![ConfigValue::Integer(0)])
        );
    }
}
