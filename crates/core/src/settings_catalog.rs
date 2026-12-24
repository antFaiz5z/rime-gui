//! 共享字段说明、带类型选项与保守的编辑资格。目录可见不代表目标已通过写入验证。

use std::{collections::BTreeMap, sync::OnceLock};

use serde::Deserialize;

use crate::{
    config::{Frontend, Scope},
    config_yaml::ConfigValue,
};

#[derive(Clone, Debug, Deserialize)]
pub struct SettingMetadata {
    pub id: String,
    pub path: String,
    pub label: String,
    pub scope: String,
    pub category: String,
    #[serde(rename = "type")]
    pub value_type: String,
    pub control: String,
    pub status: String,
    #[serde(rename = "note")]
    pub description: String,
    pub condition: String,
    pub group: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumOption {
    pub raw: String,
    pub label: String,
    pub meaning: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WriteAccess {
    Scalar(Scope),
    ReadOnly(&'static str),
}

impl SettingMetadata {
    /// 专用前端字段通过稳定 ID 识别，含“当前方案”的前端字段也适用此限制。
    pub fn supports_frontend(&self, frontend: Frontend) -> bool {
        let required = if self.id.starts_with("squirrel.") {
            Some(Frontend::Squirrel)
        } else if self.id.starts_with("weasel.") {
            Some(Frontend::Weasel)
        } else if self.id.starts_with("fcitx5.") || self.scope == "Fcitx5" {
            Some(Frontend::Fcitx5)
        } else if self.id.starts_with("ibus.") || self.scope == "IBus" {
            Some(Frontend::IBus)
        } else {
            None
        };
        required.is_none_or(|required| frontend == required)
    }

    pub fn editing_scope(&self) -> Option<Scope> {
        match self.scope.as_str() {
            "Squirrel" | "Weasel" | "Fcitx5" | "IBus" => Some(Scope::Frontend),
            "全局 default" => Some(Scope::Global),
            value if value.contains("方案") => Some(Scope::Schema),
            _ => None,
        }
    }

    /// 此资格描述现有标量补丁编辑器的上限，实际保存还需目标、基线及引擎验证。
    pub fn write_access(&self, frontend: Frontend) -> WriteAccess {
        if !self.supports_frontend(frontend) {
            return WriteAccess::ReadOnly("该字段属于其他平台前端");
        }
        if !matches!(
            self.status.as_str(),
            "verified" | "source-confirmed" | "known-field"
        ) {
            return WriteAccess::ReadOnly("字段或实例的写入语义尚未验证");
        }
        let Some(scope) = self.editing_scope() else {
            return WriteAccess::ReadOnly("该配置源需要专用存储适配器");
        };
        if scope == Scope::Frontend {
            return WriteAccess::ReadOnly("平台前端存储与部署校验尚未接入");
        }
        if self.path.contains(['<', '>', '{', '}', '*']) {
            return WriteAccess::ReadOnly("需先选择实际组件实例");
        }
        if !matches!(
            self.value_type.as_str(),
            "string" | "integer" | "boolean" | "enum" | "string enum"
        ) {
            return WriteAccess::ReadOnly("此类型需要结构化编辑器");
        }
        WriteAccess::Scalar(scope)
    }
}

impl EnumOption {
    /// 依据字段原始类型解释选项。字符串的 "false" 和 "0" 不会变成其他类型。
    pub fn typed_value(&self, field: &SettingMetadata) -> Option<ConfigValue> {
        match field.value_type.as_str() {
            "boolean" => match self.raw.as_str() {
                "true" => Some(ConfigValue::Bool(true)),
                "false" => Some(ConfigValue::Bool(false)),
                _ => None,
            },
            "integer" => self.raw.parse().ok().map(ConfigValue::Integer),
            "list" | "list<string>" if self.raw == "[]" => Some(ConfigValue::EmptyList),
            "map" | "object" if self.raw == "{}" => Some(ConfigValue::EmptyMap),
            "string" | "enum" | "string enum" => Some(ConfigValue::String(self.raw.clone())),
            value if value.starts_with("enum<") || value.starts_with("enum:") => {
                Some(ConfigValue::String(self.raw.clone()))
            }
            _ => None,
        }
    }
}

pub struct Catalog {
    fields: Vec<SettingMetadata>,
    options: BTreeMap<String, Vec<EnumOption>>,
}

impl Catalog {
    pub fn bundled() -> &'static Self {
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        CATALOG.get_or_init(|| {
            let fields = serde_json::from_str(include_str!(concat!(
                env!("OUT_DIR"),
                "/settings-catalog.json"
            )))
            .expect("内置字段目录格式不正确");
            let raw: BTreeMap<String, Vec<[String; 3]>> = serde_json::from_str(include_str!(
                concat!(env!("OUT_DIR"), "/settings-options.json")
            ))
            .expect("内置选项目录格式不正确");
            let options = raw
                .into_iter()
                .map(|(id, values)| {
                    let options = values
                        .into_iter()
                        .map(|[raw, label, meaning]| EnumOption {
                            raw,
                            label,
                            meaning,
                        })
                        .collect();
                    (id, options)
                })
                .collect();
            Catalog { fields, options }
        })
    }

    pub fn fields(&self) -> &[SettingMetadata] {
        &self.fields
    }

    pub fn find(&self, id: &str) -> Option<&SettingMetadata> {
        self.fields.iter().find(|field| field.id == id)
    }

    pub fn options(&self, id: &str) -> &[EnumOption] {
        self.options.get(id).map_or(&[], Vec::as_slice)
    }

    /// 未设置或未知选项不选中首项，由调用方显式展示原值。
    pub fn selected_option(&self, field: &SettingMetadata, current: &ConfigValue) -> Option<usize> {
        self.options(&field.id)
            .iter()
            .position(|option| option.typed_value(field).as_ref() == Some(current))
    }

    pub fn search(&self, frontend: Frontend, query: &str) -> Vec<&SettingMetadata> {
        let query = query.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        self.fields
            .iter()
            .filter(|field| field.supports_frontend(frontend))
            .filter(|field| {
                let text = format!(
                    "{} {} {} {} {}",
                    field.id, field.path, field.label, field.description, field.condition
                )
                .to_lowercase();
                terms.iter().all(|term| text.contains(term))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_has_unique_ids_and_frontend_titles() {
        let catalog = Catalog::bundled();
        assert_eq!(catalog.fields().len(), 357);
        let ids: std::collections::BTreeSet<_> = catalog.fields().iter().map(|f| &f.id).collect();
        assert_eq!(ids.len(), catalog.fields().len());
        for (scope, count) in [("Squirrel", 55), ("Weasel", 81), ("Fcitx5", 9), ("IBus", 5)] {
            let fields: Vec<_> = catalog
                .fields()
                .iter()
                .filter(|f| f.scope == scope)
                .collect();
            assert_eq!(fields.len(), count, "{scope}");
            assert!(fields.iter().all(|f| {
                f.label
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
            }));
        }
    }

    #[test]
    fn search_filters_platform_and_matches_chinese_path_and_description() {
        let catalog = Catalog::bundled();
        assert!(!catalog.search(Frontend::Squirrel, "候选").is_empty());
        assert!(
            !catalog
                .search(Frontend::Squirrel, "menu/page_size")
                .is_empty()
        );
        let results = catalog.search(Frontend::Weasel, "");
        assert!(results.iter().all(|f| !f.id.starts_with("squirrel.")));
        let field = catalog.find("engine-002").unwrap();
        assert!(
            catalog
                .search(Frontend::Squirrel, &field.description)
                .iter()
                .any(|f| f.id == field.id)
        );
    }

    #[test]
    fn typed_options_preserve_false_zero_and_empty_collection() {
        let mut field = Catalog::bundled().find("engine-002").unwrap().clone();
        let mut option = EnumOption {
            raw: "false".into(),
            label: "关闭".into(),
            meaning: "关闭设置".into(),
        };
        field.value_type = "boolean".into();
        assert_eq!(option.typed_value(&field), Some(ConfigValue::Bool(false)));
        field.value_type = "string".into();
        assert_eq!(
            option.typed_value(&field),
            Some(ConfigValue::String("false".into()))
        );
        field.value_type = "integer".into();
        option.raw = "0".into();
        assert_eq!(option.typed_value(&field), Some(ConfigValue::Integer(0)));
        field.value_type = "list<string>".into();
        option.raw = "[]".into();
        assert_eq!(option.typed_value(&field), Some(ConfigValue::EmptyList));
    }

    #[test]
    fn unknown_enum_and_unverified_fields_remain_unselected_or_read_only() {
        let catalog = Catalog::bundled();
        let field = catalog.find("engine-041").unwrap();
        assert_eq!(
            catalog.selected_option(field, &ConfigValue::String("future-mode".into())),
            None
        );
        for field in catalog
            .fields()
            .iter()
            .filter(|f| f.status == "needs-review")
        {
            assert!(matches!(
                field.write_access(Frontend::Squirrel),
                WriteAccess::ReadOnly(_)
            ));
        }
        assert_eq!(
            catalog.find("engine-002").unwrap().editing_scope(),
            Some(Scope::Schema)
        );
    }
}
