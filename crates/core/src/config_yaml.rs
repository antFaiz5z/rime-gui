//! 配置源的保守局部编辑。未知结构保持原文，并限制无法安全定位的写入。

use std::{collections::HashSet, fmt, ops::Range};

mod structured;
pub use structured::ValueEditor;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfigValue {
    Bool(bool),
    Integer(i64),
    String(String),
    EmptyList,
    EmptyMap,
    List(Vec<ConfigValue>),
    Map(Vec<(String, ConfigValue)>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PatchEdit {
    Set(ConfigValue),
    Inherit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct YamlError(pub String);
impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for YamlError {}
fn error(message: &str) -> YamlError {
    YamlError(message.into())
}

struct Entry {
    key: String,
    indent: usize,
    line: Range<usize>,
    value: Range<usize>,
}

// 引号内的冒号与井号均是内容。只把引号外、分隔位置的字符视作语法。
fn delimiter(text: &str, target: char) -> Result<Option<usize>, YamlError> {
    let mut quote = None;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && c == '\\' {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else if c == target
            && (target != '#' || i == 0 || text[..i].ends_with(char::is_whitespace))
        {
            return Ok(Some(i));
        }
    }
    if quote.is_some() {
        return Err(error("引号未闭合，无法安全编辑"));
    }
    Ok(None)
}

fn unquote(text: &str) -> Result<String, YamlError> {
    if text.starts_with('\'') && text.ends_with('\'') && text.len() >= 2 {
        let body = &text[1..text.len() - 1];
        if body.replace("''", "").contains('\'') {
            return Err(error("无法识别单引号内容"));
        }
        return Ok(body.replace("''", "'"));
    }
    if text.starts_with('"') && text.ends_with('"') && text.len() >= 2 {
        let mut output = String::new();
        let mut chars = text[1..text.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c == '"' {
                return Err(error("无法识别双引号内容"));
            }
            if c != '\\' {
                output.push(c);
                continue;
            }
            output.push(match chars.next() {
                Some('"') => '"',
                Some('\\') => '\\',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                _ => return Err(error("尚不支持此 YAML 转义")),
            });
        }
        return Ok(output);
    }
    if text.contains(['\'', '"', '\t'])
        || text.starts_with(['&', '*', '!', '[', '{', '|', '>', '?', '-', '%'])
    {
        return Err(error("配置包含尚不支持的 YAML 结构"));
    }
    Ok(text.into())
}

fn entries(source: &str) -> Result<Vec<Entry>, YamlError> {
    let mut result: Vec<Entry> = Vec::new();
    let mut offset = 0;
    let mut patch_indent = None;
    let mut child_indent = None;
    let mut nested_owner: Option<usize> = None;
    for raw in source.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        let indent = line.len() - line.trim_start_matches(' ').len();
        let text = &line[indent..];
        if text.is_empty() || text.starts_with('#') {
            offset += raw.len();
            continue;
        }
        if text == "---" || text == "..." || text.starts_with('%') || text.contains('\t') {
            return Err(error("多文档或制表符配置需要手动检查"));
        }
        if let Some(owner) = nested_owner {
            if indent > result[owner].indent {
                result[owner].line.end = offset + raw.len();
                result[owner].value.end = offset + line.len();
                offset += raw.len();
                continue;
            }
            nested_owner = None;
        }
        if indent == 0 {
            patch_indent = None;
            child_indent = None;
        } else if patch_indent.is_none() {
            // 无关根节点的内容保持原文。
            offset += raw.len();
            continue;
        } else if indent != *child_indent.get_or_insert(indent) {
            return Err(error("patch 子节点缩进不明确"));
        }
        let colon = delimiter(text, ':')?.ok_or_else(|| error("配置不是可定位的映射"))?;
        if !text[colon + 1..].is_empty() && !text[colon + 1..].starts_with(char::is_whitespace) {
            return Err(error("映射冒号后缺少空格"));
        }
        let key = unquote(text[..colon].trim())?;
        if key.is_empty() || key == "<<" {
            return Err(error("无法安全解释映射键"));
        }
        let after = &text[colon + 1..];
        let leading = after.len() - after.trim_start().len();
        let value_start = offset + indent + colon + 1 + leading;
        let rest = &source[value_start..offset + line.len()];
        let end = delimiter(rest, '#')?.unwrap_or(rest.len());
        let end = rest[..end].trim_end().len();
        let is_patch = indent == 0 && key == "patch";
        result.push(Entry {
            key,
            indent,
            line: offset..offset + raw.len(),
            value: value_start..value_start + end,
        });
        if is_patch {
            patch_indent = Some(indent);
        } else if indent > 0 && end == 0 {
            if rest.contains('#') {
                return Err(error("块节点行内注释需要保真结构化编辑"));
            }
            nested_owner = Some(result.len() - 1);
        }
        offset += raw.len();
    }
    Ok(result)
}

fn scalar(text: &str) -> Result<ConfigValue, YamlError> {
    if text.contains('\n') || text.trim_start().starts_with(['[', '{']) {
        return structured::parse(text);
    }
    match text {
        "true" => Ok(ConfigValue::Bool(true)),
        "false" => Ok(ConfigValue::Bool(false)),
        "[]" => Ok(ConfigValue::EmptyList),
        "{}" => Ok(ConfigValue::EmptyMap),
        "" | "null" | "Null" | "NULL" | "~" => Err(error("空节点或 null 需要结构化编辑")),
        "True" | "TRUE" | "False" | "FALSE" | "yes" | "Yes" | "YES" | "no" | "No" | "NO" | "on"
        | "On" | "ON" | "off" | "Off" | "OFF" => Err(error("此 YAML 隐式类型需要引擎核对")),
        x if x.starts_with(['\'', '"']) => unquote(x).map(ConfigValue::String),
        x => {
            if let Ok(n) = x.parse::<i64>() {
                return Ok(ConfigValue::Integer(n));
            }
            if x.contains(['[', ']', '{', '}', ':'])
                || x.parse::<f64>().is_ok()
                || ["0x", "0o", "0b", ".inf", ".nan"]
                    .iter()
                    .any(|prefix| x.starts_with(prefix))
            {
                return Err(error("尚不支持此值的类型"));
            }
            unquote(x).map(ConfigValue::String)
        }
    }
}

fn scalar_at(path: &str, text: &str) -> Result<ConfigValue, YamlError> {
    // 前端用字符串接口读取色值；保留十六进制拼写和显式透明度。
    if path.ends_with("_color")
        && let Some(digits) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))
        && matches!(digits.len(), 3 | 4 | 6 | 8)
        && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    {
        return Ok(ConfigValue::String(text.into()));
    }
    scalar(text)
}

fn quoted(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}
fn render(value: &ConfigValue) -> Result<String, YamlError> {
    Ok(match value {
        ConfigValue::List(_) | ConfigValue::Map(_) => structured::render(value)?,
        ConfigValue::Bool(v) => v.to_string(),
        ConfigValue::Integer(v) => v.to_string(),
        ConfigValue::EmptyList => "[]".into(),
        ConfigValue::EmptyMap => "{}".into(),
        ConfigValue::String(s) => {
            if s.chars()
                .any(|c| c.is_control() && !['\n', '\r', '\t'].contains(&c))
            {
                return Err(error("字符串包含不可写入的控制字符"));
            }
            quoted(s)
        }
    })
}

fn patch_entries<'a>(
    source: &str,
    entries: &'a [Entry],
    key: &str,
) -> Result<(Option<&'a Entry>, Vec<&'a Entry>), YamlError> {
    validate_path(key)?;
    let roots: Vec<_> = entries
        .iter()
        .filter(|e| e.indent == 0 && e.key == "patch")
        .collect();
    if roots.len() > 1 {
        return Err(error("patch 节点重复"));
    }
    let Some(root) = roots.first().copied() else {
        return Ok((None, Vec::new()));
    };
    if !source[root.value.clone()].is_empty() && &source[root.value.clone()] != "{}" {
        return Err(error("patch 必须是块映射"));
    }
    let mut children = Vec::new();
    for entry in entries.iter().filter(|e| e.line.start > root.line.start) {
        if entry.indent == 0 {
            break;
        }
        children.push(entry);
    }
    let mut seen = HashSet::new();
    let expected_indent = children.first().map(|e| e.indent);
    for child in &children {
        if ["__include", "__patch", "__append", "__merge"].contains(&child.key.as_str()) {
            return Err(error("patch 含动态指令，需要引擎定位覆盖来源"));
        }
        if !seen.insert(&child.key) {
            return Err(error("patch 存在重复键"));
        }
        if Some(child.indent) != expected_indent {
            return Err(error("嵌套 patch 需要结构化编辑"));
        }
        if child.key != key
            && (key.starts_with(&(child.key.clone() + "/"))
                || child.key.starts_with(&(key.to_owned() + "/")))
        {
            return Err(error("父子覆盖存在语义冲突"));
        }
    }
    Ok((Some(root), children))
}

pub fn patch_value(source: &str, key: &str) -> Result<Option<ConfigValue>, YamlError> {
    let parsed = entries(source)?;
    let (_, children) = patch_entries(source, &parsed, key)?;
    children
        .iter()
        .find(|e| e.key == key)
        .map(|e| scalar_at(key, &source[e.value.clone()]))
        .transpose()
}

pub fn edit_patch(
    source: Option<&str>,
    key: &str,
    action: &PatchEdit,
) -> Result<Option<String>, YamlError> {
    let text = source.unwrap_or("");
    let parsed = entries(text)?;
    let (root, children) = patch_entries(text, &parsed, key)?;
    let existing = children.iter().find(|e| e.key == key);
    let mut output = text.to_owned();
    if let Some(entry) = existing {
        let original = scalar_at(key, &text[entry.value.clone()])?;
        let unchanged = matches!(action, PatchEdit::Set(value) if value == &original);
        if !unchanged && text[entry.value.clone()].contains('\n') {
            for line in text[entry.value.clone()].lines() {
                if delimiter(line, '#')?.is_some() {
                    return Err(error("集合包含注释，当前编辑器无法保真修改，请保留原值"));
                }
            }
        }
        match action {
            PatchEdit::Set(value) if value == &original => {}
            PatchEdit::Set(value) => {
                let next = render(value)?;
                let prefix = if text[entry.value.clone()].starts_with(['\r', '\n']) {
                    " "
                } else {
                    ""
                };
                output.replace_range(entry.value.clone(), &format!("{prefix}{next}"));
            }
            PatchEdit::Inherit => {
                let tail = &text[entry.value.end..entry.line.end];
                if let Some(comment) = tail.find('#') {
                    let indent = " ".repeat(entry.indent);
                    output.replace_range(
                        entry.line.clone(),
                        &format!("{indent}{}", &tail[comment..]),
                    );
                } else {
                    output.replace_range(entry.line.clone(), "");
                }
            }
        }
    } else if let PatchEdit::Set(value) = action {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let line = format!(
            "{}{}: {}{}",
            " ".repeat(children.first().map_or(2, |e| e.indent)),
            quoted(key),
            render(value)?,
            newline
        );
        if let Some(root) = root {
            let mut offset = children.last().map_or(root.line.end, |e| e.line.end);
            if &text[root.value.clone()] == "{}" {
                output.replace_range(root.value.clone(), "");
                offset -= root.value.len();
            }
            let prefix = if offset > 0 && !output[..offset].ends_with('\n') {
                newline
            } else {
                ""
            };
            output.insert_str(offset, &format!("{prefix}{line}"));
        } else {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push_str(newline);
            }
            output.push_str(&format!("patch:{newline}{line}"));
        }
    }
    Ok(if source.is_none() && output.is_empty() {
        None
    } else {
        Some(output)
    })
}

/// 只解析选中路径的祖先映射，跳过其他子树的列表、块文本等内容。
pub fn compiled_value(source: &str, key: &str) -> Result<Option<ConfigValue>, YamlError> {
    validate_path(key)?;
    let mut lines = Vec::new();
    let mut offset = 0;
    for raw in source.split_inclusive('\n') {
        let content = raw.trim_end_matches(['\r', '\n']);
        let indent = content.len() - content.trim_start_matches(' ').len();
        if !content[indent..].is_empty() && !content[indent..].starts_with('#') {
            lines.push((offset, indent, content));
        }
        offset += raw.len();
    }
    let mut region = 0..lines.len();
    let parts: Vec<_> = key.split('/').collect();
    for (depth, name) in parts.iter().enumerate() {
        let mut seen = HashSet::new();
        let mut selected = None;
        let mut expected_indent = None;
        let mut index = region.start;
        while index < region.end {
            let (_, indent, content) = lines[index];
            let text = &content[indent..];
            if text == "---" && depth == 0 && index == 0 {
                index += 1;
                continue;
            }
            let expected = *expected_indent.get_or_insert(indent);
            if indent != expected {
                return Err(error("选中路径的映射缩进不明确"));
            }
            let colon = delimiter(text, ':')?.ok_or_else(|| error("选中路径的父级不是映射"))?;
            let field = unquote(text[..colon].trim())?;
            if field.is_empty() || !seen.insert(field.clone()) {
                return Err(error("选中路径的映射存在空键或重复键"));
            }
            if ["<<", "__include", "__patch"].contains(&field.as_str()) {
                return Err(error("选中路径仍包含待解释指令"));
            }
            let next = (index + 1..region.end)
                .find(|&i| lines[i].1 <= indent)
                .unwrap_or(region.end);
            if field == *name {
                selected = Some((index, next, colon));
            }
            index = next;
        }
        let Some((index, next, colon)) = selected else {
            return Ok(None);
        };
        let (_, indent, content) = lines[index];
        let text = &content[indent..];
        let tail = &text[colon + 1..];
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return Err(error("映射冒号后缺少空格"));
        }
        let value = tail.trim_start();
        let end = delimiter(value, '#')?.unwrap_or(value.len());
        let value = value[..end].trim_end();
        if depth + 1 == parts.len() {
            if value.is_empty() && next > index + 1 {
                let start = lines[index + 1].0;
                let end = lines.get(next).map_or(source.len(), |line| line.0);
                return structured::parse(&source[start..end]).map(Some);
            }
            return scalar_at(key, value).map(Some);
        }
        if !value.is_empty() {
            return Err(error("目标父节点不是可定位的块映射"));
        }
        region = index + 1..next;
        if region.is_empty() {
            return Err(error("目标父节点是空值"));
        }
    }
    Ok(None)
}

fn validate_path(key: &str) -> Result<(), YamlError> {
    if key.is_empty()
        || key
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || key.chars().any(char::is_control)
    {
        return Err(error("配置路径无效"));
    }
    Ok(())
}

/// 只导出能够明确解释的覆盖项。任何不支持的结构都会使整个提取失败。
pub fn patch_fields(source: &str) -> Result<Vec<(String, ConfigValue)>, YamlError> {
    let parsed = entries(source)?;
    let (_, children) = patch_entries(source, &parsed, "__extract_probe__")?;
    children
        .into_iter()
        .map(|e| Ok((e.key.clone(), scalar_at(&e.key, &source[e.value.clone()])?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifies_only_scalar_bytes_and_retains_comments_and_crlf() {
        let source =
            "# 中文\r\npatch:\r\n  'menu/page_size': 5  # 页数\r\n  private/key: '自有值'\r\n";
        let next = edit_patch(
            Some(source),
            "menu/page_size",
            &PatchEdit::Set(ConfigValue::Integer(7)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(next, source.replace(": 5  #", ": 7  #"));
        assert_eq!(
            patch_value(&next, "menu/page_size").unwrap(),
            Some(ConfigValue::Integer(7))
        );
        assert_eq!(
            edit_patch(
                Some(&next),
                "menu/page_size",
                &PatchEdit::Set(ConfigValue::Integer(7))
            )
            .unwrap(),
            Some(next)
        );
    }
    #[test]
    fn explicit_values_are_distinct_from_missing() {
        for value in [
            ConfigValue::Bool(false),
            ConfigValue::Integer(0),
            ConfigValue::String(String::new()),
            ConfigValue::EmptyList,
            ConfigValue::EmptyMap,
            ConfigValue::String("中文 # ' \" \\ \n".into()),
        ] {
            let source = edit_patch(None, "menu/value", &PatchEdit::Set(value.clone()))
                .unwrap()
                .unwrap();
            assert_eq!(patch_value(&source, "menu/value").unwrap(), Some(value));
            assert_eq!(
                edit_patch(Some(&source), "menu/value", &PatchEdit::Inherit).unwrap(),
                Some("patch:\n".into())
            );
        }
        assert_eq!(
            edit_patch(None, "menu/value", &PatchEdit::Inherit).unwrap(),
            None
        );
    }
    #[test]
    fn insertion_preserves_root_nodes_and_missing_newline() {
        let source = "unknown: custom\npatch:\n  foo: bar\nother: value";
        let result = edit_patch(
            Some(source),
            "menu/page_size",
            &PatchEdit::Set(ConfigValue::Integer(7)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            result,
            "unknown: custom\npatch:\n  foo: bar\n  \"menu/page_size\": 7\nother: value"
        );
        assert_eq!(
            compiled_value("menu:\n  page_size: 7\n", "menu/page_size").unwrap(),
            Some(ConfigValue::Integer(7))
        );
    }
    #[test]
    fn rejects_ambiguous_structures() {
        for source in [
            "patch:\n  menu: {}\n",
            "patch:\n  menu/page_size: 5\n  menu/page_size: 7\n",
            "patch:\n  menu/page_size: &alias 5\n",
            "patch:\n  menu:\n    page_size: 5\n",
            "patch:\n  menu/page_size: |\n    text\n",
        ] {
            assert!(
                edit_patch(
                    Some(source),
                    "menu/page_size",
                    &PatchEdit::Set(ConfigValue::Integer(7))
                )
                .is_err(),
                "{source}"
            );
        }
        assert!(compiled_value("menu:\n  __include: default\n", "menu/page_size").is_err());
    }
    #[test]
    fn reads_flat_patch_fields_and_nested_compiled_values() {
        let source = "patch:\n  menu/page_size: 7\n  'menu/flag': false\n";
        assert_eq!(patch_fields(source).unwrap().len(), 2);
        assert_eq!(
            compiled_value(
                "menu:\n  page_size: 7\n  flag: false\nprivate:\n  count: 3\n",
                "menu/flag"
            )
            .unwrap(),
            Some(ConfigValue::Bool(false))
        );
        assert!(compiled_value("a: 1\na: 2\n", "a").is_err());
    }
}

#[cfg(test)]
mod reset_tests {
    use super::*;
    #[test]
    fn reset_preserves_comment() {
        let s = "patch:\r\n  menu/page_size: 7 # 中文说明\r\n";
        assert_eq!(
            edit_patch(Some(s), "menu/page_size", &PatchEdit::Inherit).unwrap(),
            Some("patch:\r\n  # 中文说明\r\n".into())
        );
        assert!(compiled_value("menu: *alias\n", "menu/page_size").is_err());
        assert!(patch_fields("patch:\n  __include: other\n").is_err());
    }
}

#[cfg(test)]
mod compiled_subtree_tests {
    use super::*;

    const REALISTIC: &str = "__build_info:\n  rime_version: 1.14.0\n  timestamps:\n    default: 1700000000\nengine:\n  filters:\n    - simplifier\n    - uniquifier\n  translators:\n    - script_translator\nmenu:\n  alternative_select_labels:\n    - 一\n    - 二\n  page_size: 7\nspeller:\n  algebra:\n    - derive/^([nl])ue$/$1ve/\nswitches:\n  - name: ascii_mode\n    reset: 0\n";

    #[test]
    fn unrelated_lists_do_not_hide_requested_scalar() {
        assert_eq!(
            compiled_value(REALISTIC, "menu/page_size").unwrap(),
            Some(ConfigValue::Integer(7))
        );
        assert_eq!(compiled_value(REALISTIC, "menu/unknown").unwrap(), None);
        assert!(compiled_value(REALISTIC, "engine/filters/0").is_err());
    }

    #[test]
    fn selected_ancestry_is_checked_even_if_other_shapes_are_skipped() {
        for source in [
            "menu:\n  page_size: 5\n  page_size: 7\n",
            "menu: {page_size: 7}\n",
            "menu:\n  <<: *base\n  page_size: 7\n",
            "menu:\n  page_size: null\n",
            "menu:\n  page_size: 7\nmenu:\n  page_size: 8\n",
        ] {
            assert!(
                compiled_value(source, "menu/page_size").is_err(),
                "{source}"
            );
        }
        assert!(compiled_value(REALISTIC, "menu//page_size").is_err());
    }
}

#[cfg(test)]
mod empty_patch_tests {
    use super::*;
    #[test]
    fn empty_map_is_exported_and_can_receive_a_new_override() {
        assert!(patch_fields("patch: {}\n").unwrap().is_empty());
        let next = edit_patch(
            Some("patch: {} # 配置\n"),
            "menu/page_size",
            &PatchEdit::Set(ConfigValue::Integer(7)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            patch_value(&next, "menu/page_size").unwrap(),
            Some(ConfigValue::Integer(7))
        );
        assert!(next.contains("# 配置"));
    }
}
