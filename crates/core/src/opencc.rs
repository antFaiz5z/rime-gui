//! OpenCC 引导表单只修改选定实例，资源可用性来自只读目录证据。

use crate::config_yaml::ConfigValue;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    SimplifiedToTraditional,
    TraditionalToSimplified,
    SimplifiedToTaiwan,
    SimplifiedToHongKong,
}

impl Direction {
    pub fn resource(self) -> &'static str {
        match self {
            Self::SimplifiedToTraditional => "s2t.json",
            Self::TraditionalToSimplified => "t2s.json",
            Self::SimplifiedToTaiwan => "s2tw.json",
            Self::SimplifiedToHongKong => "s2hk.json",
        }
    }
}

pub struct Resource {
    pub configuration: String,
    pub configuration_present: bool,
    pub dependencies_verified: bool,
}

pub struct Request {
    pub instance: String,
    pub direction: Direction,
    pub option: String,
    pub enabled: bool,
}

pub struct GuidedPlan {
    pub changes: Vec<(String, ConfigValue)>,
    pub missing_resources: Vec<String>,
}

impl GuidedPlan {
    pub fn can_apply(&self) -> bool {
        self.missing_resources.is_empty()
    }
}

fn members(value: &ConfigValue) -> Result<Vec<(String, ConfigValue)>, String> {
    match value {
        ConfigValue::Map(items) => {
            let mut keys = std::collections::BTreeSet::new();
            if items.iter().any(|(key, _)| !keys.insert(key)) {
                return Err("映射包含重复成员，请先核对原配置".into());
            }
            Ok(items.clone())
        }
        ConfigValue::EmptyMap => Ok(Vec::new()),
        _ => Err("当前结构无法安全通过转换表单编辑".into()),
    }
}

fn get<'a>(items: &'a [(String, ConfigValue)], key: &str) -> Option<&'a ConfigValue> {
    items
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn set(items: &mut Vec<(String, ConfigValue)>, key: &str, value: ConfigValue) {
    if let Some((_, old)) = items.iter_mut().find(|(name, _)| name == key) {
        *old = value;
    } else {
        items.push((key.into(), value));
    }
}

fn list(value: Option<&ConfigValue>) -> Result<Vec<ConfigValue>, String> {
    match value {
        Some(ConfigValue::List(items)) => Ok(items.clone()),
        Some(ConfigValue::EmptyList) | None => Ok(Vec::new()),
        _ => Err("过滤器或开关清单类型不符，原值需保留".into()),
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !value.starts_with("__")
}

/// schema 应是引擎已解析的有效配置，changes 交给同一个补丁事务试编译。
/// 资源配置文件存在仍需确认字典链，缺少证据时允许预览但禁止应用。
pub fn prepare(
    schema: &ConfigValue,
    request: &Request,
    resources: &[Resource],
) -> Result<GuidedPlan, String> {
    if !identifier(&request.instance) || !identifier(&request.option) {
        return Err("实例与开关名称应使用字母、数字或下划线".into());
    }
    if matches!(
        request.instance.as_str(),
        "engine" | "switches" | "schema" | "menu"
    ) {
        return Err("转换实例名称与现有配置分区冲突".into());
    }
    let root = members(schema)?;
    let namespace = get(&root, &request.instance)
        .cloned()
        .unwrap_or(ConfigValue::EmptyMap);
    let mut instance = members(&namespace)?;
    let resource = request.direction.resource();
    set(
        &mut instance,
        "opencc_config",
        ConfigValue::String(resource.into()),
    );
    set(
        &mut instance,
        "option_name",
        ConfigValue::String(request.option.clone()),
    );

    let engine = get(&root, "engine")
        .cloned()
        .unwrap_or(ConfigValue::EmptyMap);
    let engine = members(&engine)?;
    let mut filters = list(get(&engine, "filters"))?;
    let filter = if request.instance == "simplifier" {
        "simplifier".to_owned()
    } else {
        format!("simplifier@{}", request.instance)
    };
    let occurrences = filters
        .iter()
        .filter(|value| **value == ConfigValue::String(filter.clone()))
        .count();
    if occurrences > 1 {
        return Err("选定转换实例在过滤器列表中重复，请先定位原行".into());
    }
    if occurrences == 0 {
        if let Some(previous) = get(&root, &request.instance)
            && get(&members(previous)?, "opencc_config").is_none()
        {
            return Err("已有同名配置分区缺少 OpenCC 实例证据".into());
        }
        // 新转换放在去重前，保留其他过滤器的相对顺序。
        let position = filters
            .iter()
            .position(|item| *item == ConfigValue::String("uniquifier".into()))
            .unwrap_or(filters.len());
        filters.insert(position, ConfigValue::String(filter));
    }

    let mut switches = list(get(&root, "switches"))?;
    let mut matched = None;
    for (index, entry) in switches.iter().enumerate() {
        let fields = members(entry)?;
        if let Some(ConfigValue::List(options)) = get(&fields, "options")
            && options.contains(&ConfigValue::String(request.option.clone()))
        {
            return Err("该开关属于互斥选项组，请使用原开关编辑器".into());
        }
        if get(&fields, "name") == Some(&ConfigValue::String(request.option.clone()))
            && matched.replace(index).is_some()
        {
            return Err("转换开关重复，请先核对开关清单".into());
        }
    }
    let index = matched.unwrap_or_else(|| {
        switches.push(ConfigValue::Map(vec![(
            "name".into(),
            ConfigValue::String(request.option.clone()),
        )]));
        switches.len() - 1
    });
    let mut switch = members(&switches[index])?;
    set(
        &mut switch,
        "reset",
        ConfigValue::Integer(i64::from(request.enabled)),
    );
    switches[index] = ConfigValue::Map(switch);

    let candidates = [
        (request.instance.clone(), ConfigValue::Map(instance)),
        ("engine/filters".into(), ConfigValue::List(filters)),
        ("switches".into(), ConfigValue::List(switches)),
    ];
    let changes = candidates
        .into_iter()
        .filter(|(path, value)| {
            let original = if path == "engine/filters" {
                get(&engine, "filters")
            } else {
                get(&root, path)
            };
            original != Some(value)
        })
        .collect();
    let available = resources.iter().any(|item| {
        item.configuration == resource && item.configuration_present && item.dependencies_verified
    });
    Ok(GuidedPlan {
        changes,
        missing_resources: if available {
            Vec::new()
        } else {
            vec![resource.into()]
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            instance: "regional".into(),
            direction: Direction::SimplifiedToTaiwan,
            option: "regional_enabled".into(),
            enabled: true,
        }
    }

    #[test]
    fn absent_resource_is_previewable_and_never_claimed_available() {
        let plan = prepare(&ConfigValue::EmptyMap, &request(), &[]).unwrap();
        assert!(!plan.can_apply());
        assert_eq!(plan.missing_resources, ["s2tw.json"]);
        assert_eq!(plan.changes.len(), 3);
        let resource = Resource {
            configuration: "s2tw.json".into(),
            configuration_present: true,
            dependencies_verified: false,
        };
        assert!(
            !prepare(&ConfigValue::EmptyMap, &request(), &[resource])
                .unwrap()
                .can_apply()
        );
    }

    #[test]
    fn editing_one_instance_preserves_unknown_members_and_filter_order() {
        let other = ConfigValue::Map(vec![("private".into(), ConfigValue::Integer(42))]);
        let existing = ConfigValue::Map(vec![
            ("custom".into(), ConfigValue::Bool(false)),
            (
                "opencc_config".into(),
                ConfigValue::String("s2t.json".into()),
            ),
        ]);
        let schema = ConfigValue::Map(vec![
            ("other".into(), other),
            ("regional".into(), existing),
            (
                "engine".into(),
                ConfigValue::Map(vec![(
                    "filters".into(),
                    ConfigValue::List(
                        ["simplifier@other", "future@opaque", "uniquifier"]
                            .map(|s| ConfigValue::String(s.into()))
                            .into(),
                    ),
                )]),
            ),
        ]);
        let original = schema.clone();
        let resource = Resource {
            configuration: "s2tw.json".into(),
            configuration_present: true,
            dependencies_verified: true,
        };
        let plan = prepare(&schema, &request(), &[resource]).unwrap();
        assert!(plan.can_apply());
        assert_eq!(schema, original);
        assert!(plan.changes.iter().all(|(path, _)| path != "other"));
        let ConfigValue::Map(instance) = &plan.changes[0].1 else {
            panic!()
        };
        assert_eq!(instance[0], ("custom".into(), ConfigValue::Bool(false)));
        let ConfigValue::List(filters) = &plan.changes[1].1 else {
            panic!()
        };
        assert_eq!(
            filters[2],
            ConfigValue::String("simplifier@regional".into())
        );
        assert_eq!(filters[3], ConfigValue::String("uniquifier".into()));
    }

    #[test]
    fn duplicate_instances_and_radio_switches_require_explicit_resolution() {
        let schema = ConfigValue::Map(vec![(
            "switches".into(),
            ConfigValue::List(vec![ConfigValue::Map(vec![(
                "options".into(),
                ConfigValue::List(vec![ConfigValue::String("regional_enabled".into())]),
            )])]),
        )]);
        assert!(prepare(&schema, &request(), &[]).is_err());
        let mut invalid = request();
        invalid.instance = "../other".into();
        assert!(prepare(&ConfigValue::EmptyMap, &invalid, &[]).is_err());
        let unrelated = ConfigValue::Map(vec![("regional".into(), ConfigValue::EmptyMap)]);
        assert!(prepare(&unrelated, &request(), &[]).is_err());
    }
}
