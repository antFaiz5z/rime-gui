//! 方案清单的局部业务操作。保留条目的未知成员和条件，运行态由前端确认。

use std::collections::BTreeSet;

use crate::config_yaml::ConfigValue;

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn schema_id(value: &ConfigValue) -> Result<Option<&str>, String> {
    let ConfigValue::Map(members) = value else {
        return Ok(None);
    };
    let schema: Vec<_> = members.iter().filter(|(key, _)| key == "schema").collect();
    match schema.as_slice() {
        [] => Ok(None),
        [(_, ConfigValue::String(id))] if valid_id(id) => Ok(Some(id)),
        [_] => Ok(None),
        _ => Err("方案条目包含重复 schema 成员，请先核对原配置".into()),
    }
}

fn entries(current: &ConfigValue) -> Result<&[ConfigValue], String> {
    let rows = match current {
        ConfigValue::EmptyList => &[][..],
        ConfigValue::List(rows) => rows.as_slice(),
        _ => return Err("schema_list 需要是列表，当前结构保留供高级编辑".into()),
    };
    let mut seen = BTreeSet::new();
    for row in rows {
        if let Some(id) = schema_id(row)?
            && !seen.insert(id)
        {
            return Err(format!("方案 {id} 在清单中重复，请先核对原配置"));
        }
    }
    Ok(rows)
}

/// 返回清单中的可识别方案标识，不代表系统当前使用这些方案。
pub fn configured_ids(current: &ConfigValue) -> Result<Vec<String>, String> {
    entries(current)?
        .iter()
        .filter_map(|row| schema_id(row).transpose())
        .map(|result| result.map(str::to_owned))
        .collect()
}

/// 调用方须先确认方案已经安装。已存在的条目保留其所有成员与位置。
pub fn enable(current: Option<&ConfigValue>, id: &str) -> Result<ConfigValue, String> {
    if !valid_id(id) {
        return Err("方案标识格式无效".into());
    }
    let rows = current.map(entries).transpose()?.unwrap_or_default();
    if rows
        .iter()
        .any(|row| schema_id(row).ok().flatten() == Some(id))
    {
        return Ok(current.expect("已有条目必定存在原清单").clone());
    }
    let mut updated = rows.to_vec();
    updated.push(ConfigValue::Map(vec![(
        "schema".into(),
        ConfigValue::String(id.into()),
    )]));
    Ok(ConfigValue::List(updated))
}

/// 停用只解除该条目引用，不操作方案源文件、依赖或学习库。
pub fn disable(current: &ConfigValue, id: &str) -> Result<ConfigValue, String> {
    if !valid_id(id) {
        return Err("方案标识格式无效".into());
    }
    let rows = entries(current)?;
    if !rows
        .iter()
        .any(|row| schema_id(row).ok().flatten() == Some(id))
    {
        return Ok(current.clone());
    }
    let updated = rows
        .iter()
        .filter(|row| schema_id(row).ok().flatten() != Some(id))
        .cloned()
        .collect();
    Ok(ConfigValue::List(updated))
}

/// offset 只接受上移或下移一项。未知条目随原顺序保留，移到边界时保持原值。
pub fn move_by(current: &ConfigValue, id: &str, offset: isize) -> Result<ConfigValue, String> {
    if !valid_id(id) || !matches!(offset, -1 | 1) {
        return Err("请选择有效方案和上移或下移操作".into());
    }
    let rows = entries(current)?;
    let index = rows
        .iter()
        .position(|row| schema_id(row).ok().flatten() == Some(id))
        .ok_or("方案尚未加入清单")?;
    let Some(destination) = index
        .checked_add_signed(offset)
        .filter(|index| *index < rows.len())
    else {
        return Ok(current.clone());
    };
    let mut updated = rows.to_vec();
    updated.swap(index, destination);
    Ok(ConfigValue::List(updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheme(id: &str) -> ConfigValue {
        ConfigValue::Map(vec![("schema".into(), ConfigValue::String(id.into()))])
    }

    #[test]
    fn enable_disable_and_reorder_preserve_unknown_entries_members_and_conditions() {
        let conditional = ConfigValue::Map(vec![
            ("schema".into(), ConfigValue::String("luna_pinyin".into())),
            (
                "when".into(),
                ConfigValue::String("custom_condition".into()),
            ),
            ("future_flag".into(), ConfigValue::Bool(false)),
        ]);
        let unknown = ConfigValue::String("future_variant".into());
        let original = ConfigValue::List(vec![
            conditional.clone(),
            unknown.clone(),
            scheme("double_pinyin"),
        ]);
        assert_eq!(enable(Some(&original), "luna_pinyin").unwrap(), original);
        let moved = move_by(&original, "double_pinyin", -1).unwrap();
        assert_eq!(
            moved,
            ConfigValue::List(vec![
                conditional.clone(),
                scheme("double_pinyin"),
                unknown.clone()
            ])
        );
        let disabled = disable(&moved, "double_pinyin").unwrap();
        assert_eq!(disabled, ConfigValue::List(vec![conditional, unknown]));
        assert_eq!(configured_ids(&disabled).unwrap(), ["luna_pinyin"]);
        assert_eq!(
            configured_ids(&original).unwrap(),
            ["luna_pinyin", "double_pinyin"]
        );
    }

    #[test]
    fn empty_missing_boundary_and_absent_removal_have_explicit_behavior() {
        assert_eq!(
            enable(None, "wubi86").unwrap(),
            ConfigValue::List(vec![scheme("wubi86")])
        );
        assert_eq!(
            disable(&ConfigValue::EmptyList, "wubi86").unwrap(),
            ConfigValue::EmptyList
        );
        let original = ConfigValue::List(vec![scheme("wubi86")]);
        assert_eq!(move_by(&original, "wubi86", -1).unwrap(), original);
        assert_eq!(move_by(&original, "wubi86", 1).unwrap(), original);
        assert!(move_by(&original, "missing", 1).is_err());
        assert!(move_by(&original, "wubi86", 2).is_err());
        assert_eq!(
            disable(&original, "wubi86").unwrap(),
            ConfigValue::List(vec![])
        );
    }

    #[test]
    fn duplicate_ids_members_and_wrong_roots_block_ambiguous_writes() {
        let duplicate = ConfigValue::List(vec![scheme("same"), scheme("same")]);
        assert!(enable(Some(&duplicate), "other").is_err());
        assert!(disable(&duplicate, "same").is_err());
        let members = ConfigValue::List(vec![ConfigValue::Map(vec![
            ("schema".into(), ConfigValue::String("one".into())),
            ("schema".into(), ConfigValue::String("two".into())),
        ])]);
        assert!(configured_ids(&members).is_err());
        assert!(enable(Some(&ConfigValue::EmptyMap), "valid").is_err());
        assert!(enable(None, "../unsafe").is_err());
        assert!(enable(None, "").is_err());
    }
}
