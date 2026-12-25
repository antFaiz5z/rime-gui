//! 静态词典源文件检查。元数据用于挂载预览，原文交给资源事务保存。

use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use crate::{
    config_store::Change,
    config_yaml::{ConfigValue, compiled_value},
    dictionary_settings::Dictionary,
};

const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StaticDictionary {
    pub metadata: Dictionary,
    pub version: String,
    pub columns: Vec<String>,
    pub source: Vec<u8>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && !id.ends_with('.')
        && !id.contains("..")
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn strings(value: Option<ConfigValue>, name: &str) -> Result<Option<Vec<String>>, String> {
    match value {
        None => Ok(None),
        Some(ConfigValue::EmptyList) => Ok(Some(Vec::new())),
        Some(ConfigValue::List(values)) => values
            .into_iter()
            .map(|value| match value {
                ConfigValue::String(value) if !value.is_empty() => Ok(value),
                _ => Err(format!("{name} 需要是非空文本列表")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        _ => Err(format!("{name} 需要是列表")),
    }
}

impl StaticDictionary {
    pub fn filename(&self) -> String {
        format!("{}.dict.yaml", self.metadata.id)
    }
}

pub(crate) fn header_text(text: &str) -> Result<&str, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut offset = 0;
    let mut header_end = None;
    for line in text.split_inclusive('\n') {
        let marker = line.trim_end_matches(['\r', '\n']);
        if marker == "..." {
            header_end = Some(offset);
            break;
        }
        offset += line.len();
        if offset > MAX_HEADER_BYTES {
            return Err("静态词典头部超过 1 MiB 限制".into());
        }
    }
    Ok(&text[..header_end.ok_or("静态词典缺少 YAML 头部结束标记 ...")?])
}

/// 只解析 YAML 头部，词条、注释、BOM、换行和未知头部字段保留原字节。
pub fn inspect(bytes: &[u8]) -> Result<StaticDictionary, String> {
    if bytes.len() > MAX_BYTES {
        return Err("静态词典超过 128 MiB 限制".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "静态词典需要 UTF-8 编码")?;
    if text.contains('\0') {
        return Err("词典不能含有 NUL 字符".into());
    }
    let header = header_text(text)?;
    let value = |key: &str| compiled_value(header, key).map_err(|error| error.to_string());
    let id = match value("name")? {
        Some(ConfigValue::String(id)) if valid_id(&id) => id,
        _ => return Err("词典 name 需要是有效的资源标识".into()),
    };
    let version = match value("version")? {
        Some(ConfigValue::String(version)) if !version.is_empty() => version,
        Some(ConfigValue::Integer(version)) => version.to_string(),
        None => String::new(),
        _ => return Err("词典 version 格式需要明确的文本或整数".into()),
    };
    let import_tables = strings(value("import_tables")?, "import_tables")?.unwrap_or_default();
    let mut seen = BTreeSet::new();
    for dependency in &import_tables {
        if !valid_id(dependency) || dependency == &id || !seen.insert(dependency) {
            return Err("import_tables 包含无效、重复或自身引用".into());
        }
    }
    let columns = strings(value("columns")?, "columns")?
        .unwrap_or_else(|| vec!["text".into(), "code".into(), "weight".into()]);
    let mut seen = BTreeSet::new();
    if !columns.iter().any(|column| column == "text")
        || columns.iter().any(|column| !seen.insert(column))
    {
        return Err("词典 columns 需要包含 text，且各列不得重复".into());
    }
    Ok(StaticDictionary {
        metadata: Dictionary { id, import_tables },
        version,
        columns,
        source: bytes.to_vec(),
    })
}

/// 目标内容由 Store 读取，确认时事务再次复核基线。同名不同内容需要另行处理冲突。
pub fn prepare_import(
    bytes: &[u8],
    existing: Option<&[u8]>,
    available: &BTreeSet<String>,
) -> Result<Change, String> {
    let dictionary = inspect(bytes)?;
    if existing.is_some_and(|current| current != bytes) {
        return Err("同名词典已经存在且内容不同，请先处理文件冲突".into());
    }
    for dependency in &dictionary.metadata.import_tables {
        if !available.contains(dependency) {
            return Err(format!("缺少引用词典 {dependency}，请先导入依赖"));
        }
    }
    Ok(Change {
        file: dictionary.filename(),
        before: existing.map(<[u8]>::to_vec),
        after: Some(dictionary.source),
    })
}

/// 导出源码时使用新文件名；失败后清理本次创建的文件。
pub fn export_source(dictionary: &StaticDictionary, path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("请填写导出词典的完整路径".into());
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "无法创建词典文件，请选择尚不存在的文件名")?;
    if file
        .write_all(&dictionary.source)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err("词典导出中断，请核对存储空间".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_roundtrip_preserves_chinese_bom_comments_unknown_header_and_columns() {
        let bytes = "\u{feff}# 个人注释\r\n---\r\nname: custom.words\r\nversion: '2026.12'\r\ncolumns: [code, text, weight]\r\nimport_tables: [base]\r\nfuture_flag: true\r\n...\r\nni hao\t你好\t100\r\n".as_bytes();
        let dictionary = inspect(bytes).unwrap();
        assert_eq!(dictionary.metadata.id, "custom.words");
        assert_eq!(dictionary.metadata.import_tables, ["base"]);
        assert_eq!(dictionary.columns, ["code", "text", "weight"]);
        assert_eq!(dictionary.source, bytes);
        let available = BTreeSet::from(["base".into()]);
        let change = prepare_import(bytes, None, &available).unwrap();
        assert_eq!(change.file, "custom.words.dict.yaml");
        assert!(change.before.is_none());
        assert_eq!(change.after.unwrap(), bytes);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("source.dict.yaml");
        export_source(&dictionary, &output).unwrap();
        assert_eq!(fs::read(&output).unwrap(), bytes);
        assert!(export_source(&dictionary, &output).is_err());
    }

    #[test]
    fn import_blocks_collisions_and_missing_references_without_rewriting_source() {
        let bytes = b"---\nname: custom\nimport_tables: [base]\n...\n";
        assert!(prepare_import(bytes, None, &BTreeSet::new()).is_err());
        assert!(
            prepare_import(bytes, Some(b"original"), &BTreeSet::from(["base".into()])).is_err()
        );
        assert_eq!(
            prepare_import(bytes, Some(bytes), &BTreeSet::from(["base".into()]))
                .unwrap()
                .before
                .unwrap(),
            bytes
        );
    }

    #[test]
    fn malformed_headers_and_ambiguous_dependency_lists_are_rejected() {
        for bytes in [
            "---\nname: ../escape\n...\n",
            "---\nname: good\nname: other\n...\n",
            "---\nname: good\nimport_tables: [same, same]\n...\n",
            "---\nname: good\nimport_tables: [good]\n...\n",
            "---\nname: good\ncolumns: [text, text]\n...\n",
            "---\nname: good\ncolumns: [code]\n...\n",
            "---\nname: good\n",
        ] {
            assert!(inspect(bytes.as_bytes()).is_err(), "{bytes}");
        }
        assert!(inspect(&[0xff]).is_err());
    }
}
