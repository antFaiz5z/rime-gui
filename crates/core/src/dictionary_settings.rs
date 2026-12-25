//! 词典加载的只读资源契约与配置预览。学习库内容由资源层独立管理。

use std::collections::BTreeSet;

use crate::config_yaml::ConfigValue;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dictionary {
    pub id: String,
    /// 直接引用，顺序沿用词典中的 import_tables。
    pub import_tables: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LearningDatabase {
    pub id: String,
    pub exists: bool,
}

/// M4 提供安装清单。实现只返回元数据，不打开或修改用户学习数据库。
pub trait ResourceCatalog {
    fn dictionary(&self, id: &str) -> Option<&Dictionary>;
    fn learning(&self, id: &str) -> Option<&LearningDatabase>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Selection {
    pub dictionary: String,
    /// 空字符串沿用引擎按方案/词典确定学习库名称的行为。
    pub user_dict: String,
    pub enable_user_dict: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    pub value: ConfigValue,
    pub changed_paths: Vec<String>,
    pub rebuild_index: bool,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    /// 展示原始直接引用顺序，避免将依赖图误当作展开后的词条顺序。
    pub import_tables: Vec<String>,
}

impl Preview {
    pub fn can_apply(&self) -> bool {
        self.errors.is_empty()
    }
}

/// 修改一个翻译器实例的三个已知字段，其他成员及顺序逐项保留。
pub fn plan(
    catalog: &impl ResourceCatalog,
    instance: &str,
    original: &ConfigValue,
    selection: &Selection,
) -> Preview {
    let mut preview = Preview {
        value: original.clone(),
        changed_paths: Vec::new(),
        rebuild_index: false,
        warnings: Vec::new(),
        errors: Vec::new(),
        import_tables: Vec::new(),
    };
    if instance.is_empty() || instance.contains('/') {
        preview.errors.push("翻译器实例路径无法确认".into());
        return preview;
    }
    let members = match original {
        ConfigValue::Map(members) => members.clone(),
        ConfigValue::EmptyMap => Vec::new(),
        _ => {
            preview
                .errors
                .push("原实例不是可编辑的映射，保留原值".into());
            return preview;
        }
    };
    let mut keys = BTreeSet::new();
    if members.iter().any(|(key, _)| !keys.insert(key)) {
        preview.errors.push("实例含重复成员，保留原值".into());
        return preview;
    }
    if selection.dictionary.is_empty() {
        preview.errors.push("请选择静态词典".into());
    } else {
        if let Some(dictionary) = catalog.dictionary(&selection.dictionary) {
            preview.import_tables = dictionary.import_tables.clone();
        }
        dependencies(
            catalog,
            &selection.dictionary,
            &mut Vec::new(),
            &mut BTreeSet::new(),
            &mut preview.errors,
        );
    }
    if selection.enable_user_dict && !selection.user_dict.is_empty() {
        match catalog.learning(&selection.user_dict) {
            Some(database) if database.id == selection.user_dict && database.exists => {}
            _ => preview
                .warnings
                .push("所选学习库尚不存在或未被资源目录确认，首次写入可能创建新库".into()),
        }
    }
    let mut updated = members.clone();
    for (key, value) in [
        (
            "dictionary",
            ConfigValue::String(selection.dictionary.clone()),
        ),
        (
            "user_dict",
            ConfigValue::String(selection.user_dict.clone()),
        ),
        (
            "enable_user_dict",
            ConfigValue::Bool(selection.enable_user_dict),
        ),
    ] {
        let previous = members
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value);
        if previous == Some(&value) {
            continue;
        }
        if let Some((_, existing)) = updated.iter_mut().find(|(name, _)| name == key) {
            *existing = value;
        } else {
            updated.push((key.into(), value));
        }
        preview.changed_paths.push(format!("{instance}/{key}"));
        if key == "dictionary" {
            preview.rebuild_index = true;
        }
        if key == "user_dict" {
            preview
                .warnings
                .push("切换学习库引用后，原学习数据继续保留，配置修改不会迁移数据".into());
        }
    }
    if preview.rebuild_index {
        preview
            .warnings
            .push("静态词典引用发生变化，部署时可能重建词典和拼写索引".into());
    }
    preview.value = ConfigValue::Map(updated);
    preview
}

fn dependencies(
    catalog: &impl ResourceCatalog,
    id: &str,
    active: &mut Vec<String>,
    visited: &mut BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    if active.iter().any(|ancestor| ancestor == id) {
        let mut cycle = active.clone();
        cycle.push(id.into());
        errors.push(format!("词典引用形成循环 · {}", cycle.join(" → ")));
        return;
    }
    if !visited.insert(id.into()) {
        return;
    }
    let Some(dictionary) = catalog
        .dictionary(id)
        .filter(|dictionary| dictionary.id == id)
    else {
        errors.push(format!("静态词典资源缺失或无法确认 · {id}"));
        return;
    };
    active.push(id.into());
    for dependency in &dictionary.import_tables {
        dependencies(catalog, dependency, active, visited, errors);
    }
    active.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Catalog {
        dictionaries: Vec<Dictionary>,
        learning: LearningDatabase,
    }
    impl ResourceCatalog for Catalog {
        fn dictionary(&self, id: &str) -> Option<&Dictionary> {
            self.dictionaries
                .iter()
                .find(|dictionary| dictionary.id == id)
        }
        fn learning(&self, id: &str) -> Option<&LearningDatabase> {
            (self.learning.id == id).then_some(&self.learning)
        }
    }
    fn catalog() -> Catalog {
        Catalog {
            dictionaries: vec![
                Dictionary {
                    id: "main".into(),
                    import_tables: vec!["phrases".into(), "base".into()],
                },
                Dictionary {
                    id: "phrases".into(),
                    import_tables: vec!["base".into()],
                },
                Dictionary {
                    id: "base".into(),
                    import_tables: vec![],
                },
            ],
            learning: LearningDatabase {
                id: "personal".into(),
                exists: true,
            },
        }
    }
    fn selection() -> Selection {
        Selection {
            dictionary: "main".into(),
            user_dict: "personal".into(),
            enable_user_dict: true,
        }
    }

    #[test]
    fn preview_preserves_unknown_members_order_and_learning_metadata() {
        let catalog = catalog();
        let original = ConfigValue::Map(vec![
            (
                "custom".into(),
                ConfigValue::List(vec![ConfigValue::Bool(false)]),
            ),
            ("dictionary".into(), ConfigValue::String("base".into())),
            ("quality".into(), ConfigValue::Integer(0)),
        ]);
        let preview = plan(&catalog, "translator@main", &original, &selection());
        assert!(preview.can_apply() && preview.rebuild_index);
        let ConfigValue::Map(members) = preview.value else {
            panic!()
        };
        let ConfigValue::Map(before) = &original else {
            panic!()
        };
        assert_eq!(members[0], before[0]);
        assert_eq!(members[2], before[2]);
        assert_eq!(preview.import_tables, ["phrases", "base"]);
        assert_eq!(
            catalog.learning,
            LearningDatabase {
                id: "personal".into(),
                exists: true
            }
        );
    }

    #[test]
    fn cycle_and_missing_transitive_resource_block_application() {
        let mut catalog = catalog();
        catalog.dictionaries[2].import_tables.push("main".into());
        let preview = plan(&catalog, "translator", &ConfigValue::EmptyMap, &selection());
        assert!(!preview.can_apply());
        assert!(preview.errors.iter().any(|error| error.contains("循环")));
        catalog.dictionaries[2].import_tables = vec!["missing".into()];
        let preview = plan(&catalog, "translator", &ConfigValue::EmptyMap, &selection());
        assert!(!preview.can_apply());
        assert!(preview.errors.iter().any(|error| error.contains("missing")));
    }

    #[test]
    fn disabling_learning_keeps_reference_and_leaves_static_index_unchanged() {
        let catalog = catalog();
        let enabled = plan(&catalog, "translator", &ConfigValue::EmptyMap, &selection()).value;
        let mut disabled = selection();
        disabled.enable_user_dict = false;
        let preview = plan(&catalog, "translator", &enabled, &disabled);
        assert!(preview.can_apply());
        assert!(!preview.rebuild_index);
        assert_eq!(preview.changed_paths, ["translator/enable_user_dict"]);
        assert_eq!(catalog.learning.id, "personal");
    }
}
