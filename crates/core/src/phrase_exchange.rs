//! 自定义短语文本交换。列含义由方案声明，反斜线按原文保留。

use std::fmt;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_LINE_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThirdColumn {
    Order,
    Weight,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColumnMapping {
    pub text: usize,
    pub code: usize,
    pub third: Option<(usize, ThirdColumn)>,
}

impl ColumnMapping {
    fn validate(self) -> Result<(), Error> {
        let third = self.third.map(|(index, _)| index);
        if self.text == self.code
            || third.is_some_and(|index| index == self.text || index == self.code)
            || self.text >= 128
            || self.code >= 128
            || third.is_some_and(|index| index >= 128)
        {
            return Err(Error::Mapping);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Phrase {
    pub text: String,
    pub code: String,
    /// 保留第三列的原始数值拼写。语义由 ColumnMapping 明确指定。
    pub third: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub line: usize,
    pub phrase: Phrase,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Issue {
    pub line: usize,
    pub reason: String,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Utf8,
    Mapping,
    Limit,
    InvalidRows,
    InvalidEdit,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Utf8 => "短语文件需要 UTF-8 编码，请明确转换原始编码后导入",
            Self::Mapping => "词条、编码和第三列应分别映射到有效且不同的列",
            Self::Limit => "短语文件超过大小、行数或单行长度限制",
            Self::InvalidRows => "请先处理短语预览中的无效行",
            Self::InvalidEdit => "短语编辑值无效或对应行已失效",
        })
    }
}
impl std::error::Error for Error {}

#[derive(Debug)]
struct SourceLine {
    text: String,
    ending: &'static str,
}

#[derive(Debug)]
pub struct Preview {
    mapping: ColumnMapping,
    bom: bool,
    lines: Vec<SourceLine>,
    rows: Vec<Row>,
    issues: Vec<Issue>,
}

impl Preview {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }
    pub fn can_apply(&self) -> bool {
        self.issues.is_empty()
    }

    /// 在原有行内替换已映射成员，保留额外列与行尾。失败不改变预览。
    pub fn replace_row(&mut self, index: usize, phrase: Phrase) -> Result<(), Error> {
        let row = self.rows.get(index).ok_or(Error::InvalidEdit)?;
        validate_phrase(&phrase, self.mapping).map_err(|_| Error::InvalidEdit)?;
        let source = &self.lines[row.line - 1];
        let mut columns: Vec<_> = source.text.split('\t').map(str::to_owned).collect();
        columns[self.mapping.text] = phrase.text.clone();
        columns[self.mapping.code] = phrase.code.clone();
        if let Some((column, _)) = self.mapping.third {
            columns[column] = phrase.third.clone().ok_or(Error::InvalidEdit)?;
        }
        let text = columns.join("\t");
        if text.len() > MAX_LINE_BYTES {
            return Err(Error::Limit);
        }
        let current_size: usize = self
            .lines
            .iter()
            .map(|line| line.text.len() + line.ending.len())
            .sum();
        if current_size - source.text.len() + text.len() + usize::from(self.bom) * 3 > MAX_BYTES {
            return Err(Error::Limit);
        }
        self.lines[row.line - 1].text = text;
        self.rows[index].phrase = phrase;
        Ok(())
    }

    /// 无效行必须明确处理，不能通过导出静默丢掉。
    pub fn export(&self) -> Result<Vec<u8>, Error> {
        if !self.can_apply() {
            return Err(Error::InvalidRows);
        }
        let mut output = Vec::new();
        if self.bom {
            output.extend_from_slice(b"\xef\xbb\xbf");
        }
        for line in &self.lines {
            output.extend_from_slice(line.text.as_bytes());
            output.extend_from_slice(line.ending.as_bytes());
        }
        Ok(output)
    }
}

/// 使用显式列映射解析制表符文本。空行和行首 # 注释保留原文。
/// 本接口不解析用户词典提交次数，也不自动猜测缺失编码。
pub fn parse(bytes: &[u8], mapping: ColumnMapping) -> Result<Preview, Error> {
    mapping.validate()?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Limit);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Utf8)?;
    let bom = text.starts_with('\u{feff}');
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut preview = Preview {
        mapping,
        bom,
        lines: Vec::new(),
        rows: Vec::new(),
        issues: Vec::new(),
    };
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        if index >= MAX_ROWS || raw.len() > MAX_LINE_BYTES {
            return Err(Error::Limit);
        }
        let (content, ending) = if let Some(content) = raw.strip_suffix("\r\n") {
            (content, "\r\n")
        } else if let Some(content) = raw.strip_suffix('\n') {
            (content, "\n")
        } else {
            (raw, "")
        };
        preview.lines.push(SourceLine {
            text: content.into(),
            ending,
        });
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let columns: Vec<_> = content.split('\t').collect();
        let result = read_phrase(&columns, mapping).and_then(|phrase| {
            validate_phrase(&phrase, mapping)?;
            if columns
                .iter()
                .any(|column| column.chars().any(|c| c.is_control()))
            {
                return Err("数据列包含不支持的控制字符");
            }
            Ok(phrase)
        });
        match result {
            Ok(phrase) => preview.rows.push(Row {
                line: index + 1,
                phrase,
            }),
            Err(reason) => preview.issues.push(Issue {
                line: index + 1,
                reason: reason.into(),
            }),
        }
    }
    Ok(preview)
}

fn read_phrase(columns: &[&str], mapping: ColumnMapping) -> Result<Phrase, &'static str> {
    Ok(Phrase {
        text: columns.get(mapping.text).ok_or("缺少词条列")?.to_string(),
        code: columns.get(mapping.code).ok_or("缺少编码列")?.to_string(),
        third: mapping
            .third
            .map(|(index, _)| {
                columns
                    .get(index)
                    .map(|value| (*value).to_owned())
                    .ok_or("缺少第三列")
            })
            .transpose()?,
    })
}

fn validate_phrase(phrase: &Phrase, mapping: ColumnMapping) -> Result<(), &'static str> {
    if phrase.text.is_empty() || phrase.code.is_empty() {
        return Err("词条和编码都需要填写");
    }
    if phrase
        .text
        .chars()
        .chain(phrase.code.chars())
        .any(|c| c.is_control())
        || phrase
            .third
            .as_ref()
            .is_some_and(|value| value.chars().any(|c| c.is_control()))
        || phrase.text.starts_with('#') && mapping.text == 0
        || phrase.code.starts_with('#') && mapping.code == 0
    {
        return Err("内容包含控制字符或会被解释为注释");
    }
    match (mapping.third, phrase.third.as_deref()) {
        (None, None) => Ok(()),
        (Some((_, ThirdColumn::Order)), Some(value))
            if value.parse::<u64>().is_ok() && value.bytes().all(|c| c.is_ascii_digit()) =>
        {
            Ok(())
        }
        (Some((_, ThirdColumn::Weight)), Some(value)) if valid_weight(value) => Ok(()),
        _ => Err("第三列应符合明确选择的顺序或权重格式"),
    }
}

fn valid_weight(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
        && value
            .parse::<f64>()
            .is_ok_and(|number| number.is_finite() && number >= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mapping() -> ColumnMapping {
        ColumnMapping {
            text: 1,
            code: 0,
            third: Some((2, ThirdColumn::Order)),
        }
    }

    #[test]
    fn chinese_mapping_and_literal_backslashes_roundtrip_without_normalizing_source() {
        let bytes =
            "\u{feff}# 中文注释\r\n\r\nni hao\t你好\\n\t002\t未知列\r\nni hao\t你好\t3".as_bytes();
        let mut preview = parse(bytes, mapping()).unwrap();
        assert!(preview.can_apply());
        assert_eq!(preview.rows()[0].phrase.text, "你好\\n");
        assert_eq!(preview.rows()[0].phrase.third.as_deref(), Some("002"));
        assert_eq!(preview.export().unwrap(), bytes);
        preview
            .replace_row(
                0,
                Phrase {
                    text: "您好".into(),
                    code: "nin hao".into(),
                    third: Some("004".into()),
                },
            )
            .unwrap();
        let output = String::from_utf8(preview.export().unwrap()).unwrap();
        assert!(output.contains("nin hao\t您好\t004\t未知列\r\n"));
        assert!(output.ends_with("ni hao\t你好\t3"));
    }

    #[test]
    fn invalid_rows_are_numbered_and_block_export_and_invalid_edits_are_atomic() {
        let bytes = b"# comment\nno-code\na\t\t3\na\tword\t1.5\nb\tgood\t4\n";
        let mut preview = parse(bytes, mapping()).unwrap();
        assert_eq!(
            preview
                .issues()
                .iter()
                .map(|issue| issue.line)
                .collect::<Vec<_>>(),
            [2, 3, 4]
        );
        assert_eq!(preview.export(), Err(Error::InvalidRows));
        let original = preview.rows()[0].clone();
        assert_eq!(
            preview.replace_row(
                0,
                Phrase {
                    text: "broken\nrow".into(),
                    code: "a".into(),
                    third: Some("4".into())
                }
            ),
            Err(Error::InvalidEdit)
        );
        assert_eq!(preview.rows()[0], original);
        assert_eq!(
            preview.replace_row(
                0,
                Phrase {
                    text: "词".into(),
                    code: "#code".into(),
                    third: Some("4".into())
                }
            ),
            Err(Error::InvalidEdit)
        );
        assert_eq!(parse(&[0xff], mapping()).unwrap_err(), Error::Utf8);
        assert_eq!(
            parse(
                b"",
                ColumnMapping {
                    text: 0,
                    code: 0,
                    third: None
                }
            )
            .unwrap_err(),
            Error::Mapping
        );
    }

    #[test]
    fn weight_and_order_have_explicit_distinct_semantics_and_limits() {
        let weight = ColumnMapping {
            text: 0,
            code: 1,
            third: Some((2, ThirdColumn::Weight)),
        };
        let preview = parse("词\tci\t0.25\n".as_bytes(), weight).unwrap();
        assert!(preview.can_apply());
        assert_eq!(preview.rows()[0].phrase.third.as_deref(), Some("0.25"));
        assert!(
            !parse("词\tci\tNaN\n".as_bytes(), weight)
                .unwrap()
                .can_apply()
        );
        assert_eq!(
            parse(&vec![b'x'; MAX_BYTES + 1], weight).unwrap_err(),
            Error::Limit
        );
        assert_eq!(
            parse(&vec![b'x'; MAX_LINE_BYTES + 1], weight).unwrap_err(),
            Error::Limit
        );
    }
}
