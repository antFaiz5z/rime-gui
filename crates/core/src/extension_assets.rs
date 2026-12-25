//! 扩展资源安装与声明式接入。能力证据和资源审阅由目标适配器提供。

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    config_store::{Change, ResourceUpdate, Store},
    config_yaml::ConfigValue,
    extension_status::{Capability, ExtensionStatus, NativeModule, Reference, Resources},
    resource_manifest::{Manifest, OwnedFile, Resource, ResourceKind},
    resource_plan::digest,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Approval {
    Reviewed,
    Unreviewed,
}

pub struct Asset {
    pub module: NativeModule,
    pub entry: String,
    pub source_url: String,
    pub revision: String,
    pub license: String,
    pub path: String,
    pub bytes: Vec<u8>,
    pub expected_digest: String,
    pub approval: Approval,
}

impl Asset {
    pub fn id(&self) -> String {
        format!("extension.{}.{}", self.module.id(), self.entry)
    }

    fn validate(&self) -> Result<(), String> {
        if self.entry.is_empty()
            || !self
                .entry
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
            || self.bytes.is_empty()
            || self.bytes.len() > 8 * 1024 * 1024
            || self.approval != Approval::Reviewed
            || digest(&self.bytes) != self.expected_digest
        {
            return Err("扩展资源尚未审阅或内容摘要不符".into());
        }
        let expected = match self.module {
            NativeModule::Lua => format!("lua/{}.lua", self.entry),
            NativeModule::Octagram => format!("{}.gram", self.entry),
            NativeModule::Predict => "predict.db".into(),
        };
        if self.path != expected {
            return Err("扩展资源路径与组件入口不一致".into());
        }
        if self.module == NativeModule::Lua && std::str::from_utf8(&self.bytes).is_err() {
            return Err("Lua 资源需要 UTF-8 编码".into());
        }
        Ok(())
    }
}

fn capable(status: ExtensionStatus, asset: &Asset) -> Result<(), String> {
    asset.validate()?;
    if status.module != asset.module || status.capability != Capability::Compatible {
        return Err("目标模块缺失、不兼容或尚未取得可加载证据".into());
    }
    Ok(())
}

pub fn prepare_install(
    store: &Store,
    target: &str,
    status: ExtensionStatus,
    asset: &Asset,
) -> Result<ResourceUpdate, String> {
    capable(status, asset)?;
    let before = store
        .resource_manifest()
        .map_err(|error| error.to_string())?;
    let mut after = before.clone().unwrap_or_else(|| Manifest {
        version: 1,
        target: target.into(),
        resources: BTreeMap::new(),
        files: BTreeMap::new(),
        patches: Vec::new(),
    });
    if after.target != target {
        return Err("扩展计划属于其他配置目标".into());
    }
    let observed = store
        .read_resource(&asset.path)
        .map_err(|error| error.to_string())?;
    if observed.as_ref().is_some_and(|bytes| bytes != &asset.bytes) {
        return Err("同名扩展资源内容不同，原文件保留".into());
    }
    let id = asset.id();
    if after
        .resources
        .get(&id)
        .is_some_and(|resource| resource.digest != asset.expected_digest)
    {
        return Err("扩展版本变化，需要先核对升级计划".into());
    }
    after.resources.insert(
        id.clone(),
        Resource {
            kind: if asset.module == NativeModule::Lua {
                ResourceKind::Script
            } else {
                ResourceKind::Model
            },
            source_url: asset.source_url.clone(),
            revision: asset.revision.clone(),
            digest: asset.expected_digest.clone(),
            license: asset.license.clone(),
            provides: BTreeSet::from([asset.entry.clone()]),
            dependencies: BTreeSet::new(),
            related_schemes: BTreeSet::new(),
            transaction: format!("extension-{}", &asset.expected_digest[7..31]),
        },
    );
    let file = after
        .files
        .entry(asset.path.clone())
        .or_insert_with(|| OwnedFile {
            owners: BTreeSet::new(),
            original_digest: observed.as_deref().map(digest),
            installed_digest: None,
            created_by_tool: observed.is_none(),
            externally_managed: observed.is_some(),
            backup: None,
        });
    if file
        .installed_digest
        .as_ref()
        .is_some_and(|previous| observed.as_deref().map(digest).as_ref() != Some(previous))
    {
        return Err("扩展文件已被手动修改".into());
    }
    file.owners.insert(id);
    file.installed_digest = Some(asset.expected_digest.clone());
    after.validate()?;
    Ok(ResourceUpdate {
        files: vec![Change {
            file: asset.path.clone(),
            before: observed,
            after: Some(asset.bytes.clone()),
        }],
        before,
        after,
    })
}

fn list(current: &BTreeMap<String, ConfigValue>, key: &str) -> Result<Vec<ConfigValue>, String> {
    match current.get(key) {
        None | Some(ConfigValue::EmptyList) => Ok(Vec::new()),
        Some(ConfigValue::List(items)) => Ok(items.clone()),
        _ => Err(format!("{key} 不是可核对的有序列表")),
    }
}

fn append(items: &mut Vec<ConfigValue>, value: &str) -> Result<(), String> {
    let found = items
        .iter()
        .filter(|item| **item == ConfigValue::String(value.into()))
        .count();
    if found > 1 {
        return Err(format!("组件 {value} 重复，请先核对原有顺序"));
    }
    if found == 0 {
        items.push(ConfigValue::String(value.into()));
    }
    Ok(())
}

/// 输入必须是引擎解析后的有效值。返回精确配置路径及值，调用方生成补丁并校验。
pub fn enable_changes(
    status: ExtensionStatus,
    asset: &Asset,
    current: &BTreeMap<String, ConfigValue>,
) -> Result<Vec<(String, ConfigValue)>, String> {
    capable(status, asset)?;
    if status.resources != Resources::Available {
        return Err("请先安装并核对扩展资源".into());
    }
    match asset.module {
        NativeModule::Octagram => {
            let value = ConfigValue::String(asset.entry.clone());
            if current
                .get("grammar/language")
                .is_some_and(|prior| prior != &value)
            {
                return Err("当前方案已有其他语言模型，请先选择替换范围".into());
            }
            Ok(vec![
                ("grammar/language".into(), value),
                (
                    "translator/contextual_suggestions".into(),
                    ConfigValue::Bool(true),
                ),
            ])
        }
        NativeModule::Lua => {
            let mut translators = list(current, "engine/translators")?;
            append(
                &mut translators,
                &format!("lua_translator@*{}", asset.entry),
            )?;
            Ok(vec![(
                "engine/translators".into(),
                ConfigValue::List(translators),
            )])
        }
        NativeModule::Predict => {
            let mut processors = list(current, "engine/processors")?;
            append(&mut processors, "predictor")?;
            let predictor = processors
                .iter()
                .position(|item| *item == ConfigValue::String("predictor".into()))
                .ok_or("未找到预测组件")?;
            if let Some(key_binder) = processors
                .iter()
                .position(|item| *item == ConfigValue::String("key_binder".into()))
                && predictor > key_binder
            {
                let item = processors.remove(predictor);
                processors.insert(key_binder, item);
            }
            let mut translators = list(current, "engine/translators")?;
            append(&mut translators, "predict_translator")?;
            let mut switches = list(current, "switches")?;
            let count = switches
                .iter()
                .filter(|item| prediction_switch(item))
                .count();
            if count > 1 {
                return Err("预测开关存在多个定义，请先处理冲突".into());
            }
            if count == 0 {
                switches.push(ConfigValue::Map(vec![
                    ("name".into(), ConfigValue::String("prediction".into())),
                    (
                        "states".into(),
                        ConfigValue::List(vec![
                            ConfigValue::String("关闭预测".into()),
                            ConfigValue::String("开启预测".into()),
                        ]),
                    ),
                    ("reset".into(), ConfigValue::Integer(1)),
                ]));
            }
            let database = ConfigValue::String("predict.db".into());
            if current
                .get("predictor/db")
                .is_some_and(|value| value != &database)
            {
                return Err("当前方案已有其他预测数据库，请先核对引用".into());
            }
            Ok(vec![
                ("engine/processors".into(), ConfigValue::List(processors)),
                ("engine/translators".into(), ConfigValue::List(translators)),
                ("switches".into(), ConfigValue::List(switches)),
                ("predictor/db".into(), database),
            ])
        }
    }
}

fn prediction_switch(value: &ConfigValue) -> bool {
    matches!(value, ConfigValue::Map(fields) if fields.iter().any(|(key, value)| {
        key == "name" && value == &ConfigValue::String("prediction".into())
    }))
}

fn contains(current: &BTreeMap<String, ConfigValue>, path: &str, component: &str) -> bool {
    matches!(current.get(path), Some(ConfigValue::List(items)) if items.contains(&ConfigValue::String(component.into())))
}

/// 确认状态只能来自同一目标的部署证据。已保存引用不表示模块运行成功。
pub fn reference(
    asset: &Asset,
    current: &BTreeMap<String, ConfigValue>,
    confirmed: bool,
) -> Reference {
    let expected = match asset.module {
        NativeModule::Lua => contains(
            current,
            "engine/translators",
            &format!("lua_translator@*{}", asset.entry),
        ),
        NativeModule::Octagram => {
            current.get("grammar/language") == Some(&ConfigValue::String(asset.entry.clone()))
                && current.get("translator/contextual_suggestions")
                    == Some(&ConfigValue::Bool(true))
        }
        NativeModule::Predict => {
            let processors = list(current, "engine/processors").ok();
            let order = processors.as_ref().is_some_and(|items| {
                let predictor = items
                    .iter()
                    .position(|value| *value == ConfigValue::String("predictor".into()));
                let binder = items
                    .iter()
                    .position(|value| *value == ConfigValue::String("key_binder".into()));
                predictor.is_some_and(|position| binder.is_none_or(|binder| position < binder))
            });
            order
                && contains(current, "engine/translators", "predict_translator")
                && matches!(current.get("switches"), Some(ConfigValue::List(items)) if items.iter().any(prediction_switch))
                && current
                    .get("predictor/db")
                    .is_none_or(|value| value == &ConfigValue::String("predict.db".into()))
        }
    };
    if expected {
        if confirmed {
            Reference::Confirmed
        } else {
            Reference::Saved
        }
    } else {
        Reference::Absent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(module: NativeModule) -> Asset {
        let bytes = b"fixture resource".to_vec();
        Asset {
            module,
            entry: "sample".into(),
            source_url: "https://example.org/fixture".into(),
            revision: "fixture-v1".into(),
            license: "MIT".into(),
            path: match module {
                NativeModule::Lua => "lua/sample.lua",
                NativeModule::Octagram => "sample.gram",
                NativeModule::Predict => "predict.db",
            }
            .into(),
            expected_digest: digest(&bytes),
            bytes,
            approval: Approval::Reviewed,
        }
    }
    fn status(module: NativeModule) -> ExtensionStatus {
        ExtensionStatus {
            module,
            capability: Capability::Compatible,
            resources: Resources::Available,
            reference: Reference::Absent,
        }
    }

    #[test]
    fn capability_and_approval_gate_all_modules_and_preview_does_not_write() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        std::fs::create_dir(&user).unwrap();
        let store = Store::open(&user, root.path().join("state")).unwrap();
        for module in [
            NativeModule::Lua,
            NativeModule::Octagram,
            NativeModule::Predict,
        ] {
            let mut resource = asset(module);
            let mut evidence = status(module);
            for capability in [
                Capability::Unknown,
                Capability::Missing,
                Capability::Incompatible,
            ] {
                evidence.capability = capability;
                assert!(prepare_install(&store, "fixture", evidence, &resource).is_err());
                assert!(enable_changes(evidence, &resource, &BTreeMap::new()).is_err());
            }
            evidence.capability = Capability::Compatible;
            let preview = prepare_install(&store, "fixture", evidence, &resource).unwrap();
            assert_eq!(preview.files.len(), 1);
            assert!(!user.join(&resource.path).exists());
            resource.approval = Approval::Unreviewed;
            assert!(prepare_install(&store, "fixture", evidence, &resource).is_err());
        }
    }

    #[test]
    fn predict_insertion_preserves_unknown_components_and_switch_members() {
        let resource = asset(NativeModule::Predict);
        let original_switch = ConfigValue::Map(vec![
            ("name".into(), ConfigValue::String("prediction".into())),
            ("custom".into(), ConfigValue::Bool(false)),
        ]);
        let current = BTreeMap::from([
            (
                "engine/processors".into(),
                ConfigValue::List(vec![
                    ConfigValue::String("custom_processor".into()),
                    ConfigValue::String("key_binder".into()),
                ]),
            ),
            (
                "switches".into(),
                ConfigValue::List(vec![original_switch.clone()]),
            ),
        ]);
        let changes = enable_changes(status(resource.module), &resource, &current).unwrap();
        let next = changes.into_iter().collect::<BTreeMap<_, _>>();
        assert_eq!(
            next["engine/processors"],
            ConfigValue::List(vec![
                ConfigValue::String("custom_processor".into()),
                ConfigValue::String("predictor".into()),
                ConfigValue::String("key_binder".into())
            ])
        );
        assert_eq!(next["switches"], ConfigValue::List(vec![original_switch]));
        assert_eq!(reference(&resource, &next, false), Reference::Saved);
        assert_eq!(reference(&resource, &next, true), Reference::Confirmed);
        assert_eq!(current.len(), 2);
    }

    #[test]
    fn unknown_model_and_resource_digest_cannot_replace_existing_data() {
        let mut resource = asset(NativeModule::Octagram);
        let current = BTreeMap::from([(
            "grammar/language".into(),
            ConfigValue::String("personal".into()),
        )]);
        assert!(enable_changes(status(resource.module), &resource, &current).is_err());
        resource.bytes.push(1);
        assert!(enable_changes(status(resource.module), &resource, &BTreeMap::new()).is_err());
        let resource = asset(NativeModule::Lua);
        let mut evidence = status(resource.module);
        evidence.resources = Resources::Missing;
        assert!(enable_changes(evidence, &resource, &BTreeMap::new()).is_err());
    }
}
