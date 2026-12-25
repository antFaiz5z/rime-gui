//! 按键列表的局部编辑会话，完成前不改变工作台草稿。
use rime_gui_core::{
    config_yaml::{ConfigValue, ValueEditor},
    key_conflicts::{self, Analysis, Binding},
};

const CONDITIONS: [&str; 5] = ["always", "composing", "has_menu", "paging", "predicting"];
const ACTIONS: [&str; 6] = [
    "send",
    "send_sequence",
    "toggle",
    "set_option",
    "unset_option",
    "select",
];

#[derive(Clone)]
pub(super) struct Session {
    editor: ValueEditor,
    ids: Vec<String>,
    next_id: usize,
}

pub(super) struct Row {
    pub id: String,
    pub key: String,
    pub condition: String,
    pub action: String,
    pub argument: String,
    pub editable: bool,
}

fn text<'a>(fields: &'a [(String, ConfigValue)], name: &str) -> Option<&'a str> {
    fields.iter().find_map(|(key, value)| match value {
        ConfigValue::String(value) if key == name => Some(value.as_str()),
        _ => None,
    })
}

impl Session {
    pub fn new(value: ConfigValue) -> Result<Self, String> {
        let count = match &value {
            ConfigValue::List(items) => items.len(),
            ConfigValue::EmptyList => 0,
            _ => return Err("当前绑定原值不是列表，请保留原值".into()),
        };
        Ok(Self {
            editor: ValueEditor::new(value),
            ids: (0..count).map(|index| format!("binding-{index}")).collect(),
            next_id: count,
        })
    }
    pub fn rows(&self) -> Vec<Row> {
        let ConfigValue::List(items) = self.editor.value() else {
            return Vec::new();
        };
        items
            .iter()
            .zip(&self.ids)
            .map(|(value, id)| {
                let ConfigValue::Map(fields) = value else {
                    return Row {
                        id: id.clone(),
                        key: String::new(),
                        condition: String::new(),
                        action: String::new(),
                        argument: format!("{value:?}"),
                        editable: false,
                    };
                };
                let actions: Vec<_> = fields
                    .iter()
                    .filter(|(key, _)| ACTIONS.contains(&key.as_str()))
                    .collect();
                let action = actions.first().map_or("", |(key, _)| key.as_str());
                let key = text(fields, "accept").unwrap_or_default();
                let condition = text(fields, "when").unwrap_or_default();
                let argument = text(fields, action).unwrap_or_default();
                Row {
                    id: id.clone(),
                    key: key.into(),
                    condition: condition.into(),
                    action: action.into(),
                    argument: argument.into(),
                    editable: fields.iter().filter(|(name, _)| name == "accept").count() == 1
                        && fields.iter().filter(|(name, _)| name == "when").count() == 1
                        && actions.len() == 1
                        && text(fields, action).is_some()
                        && CONDITIONS.contains(&condition)
                        && text(fields, "accept").is_some(),
                }
            })
            .collect()
    }
    pub fn edit(
        &mut self,
        index: usize,
        key: &str,
        condition: &str,
        action: &str,
        argument: &str,
    ) -> Result<(), String> {
        if !self.rows().get(index).is_some_and(|row| row.editable) {
            return Err("此行含自定义结构，保留原值".into());
        }
        if key_conflicts::normalize_key(key).is_none()
            || !CONDITIONS.contains(&condition)
            || !ACTIONS.contains(&action)
            || argument.is_empty()
        {
            return Err("请选择有效的触发键、条件和动作参数".into());
        }
        let ConfigValue::List(mut items) = self.editor.value().clone() else {
            return Err("列表原值已失效".into());
        };
        let ConfigValue::Map(fields) = &mut items[index] else {
            return Err("绑定原值不是映射".into());
        };
        for (name, value) in fields {
            if name == "accept" {
                *value = ConfigValue::String(key.into());
            } else if name == "when" {
                *value = ConfigValue::String(condition.into());
            } else if ACTIONS.contains(&name.as_str()) {
                *name = action.into();
                *value = ConfigValue::String(argument.into());
            }
        }
        self.editor
            .replace(ConfigValue::List(items))
            .map_err(|error| error.to_string())
    }
    pub fn move_row(&mut self, from: usize, to: usize) -> Result<(), String> {
        self.editor
            .move_item(from, to)
            .map_err(|error| error.to_string())?;
        let id = self.ids.remove(from);
        self.ids.insert(to, id);
        Ok(())
    }
    pub fn add(&mut self) -> Result<(), String> {
        let mut items = match self.editor.value().clone() {
            ConfigValue::List(items) => items,
            ConfigValue::EmptyList => Vec::new(),
            _ => return Err("当前原值不是列表".into()),
        };
        items.push(ConfigValue::Map(vec![
            ("when".into(), ConfigValue::String("has_menu".into())),
            ("accept".into(), ConfigValue::String("Page_Down".into())),
            ("send".into(), ConfigValue::String("Page_Down".into())),
        ]));
        self.editor
            .replace(ConfigValue::List(items))
            .map_err(|error| error.to_string())?;
        self.ids.push(format!("binding-{}", self.next_id));
        self.next_id += 1;
        Ok(())
    }
    pub fn remove(&mut self, index: usize) -> Result<(), String> {
        let ConfigValue::List(mut items) = self.editor.value().clone() else {
            return Err("当前原值不是列表".into());
        };
        if index >= items.len() {
            return Err("绑定行已失效".into());
        }
        items.remove(index);
        self.editor
            .replace(ConfigValue::List(items))
            .map_err(|error| error.to_string())?;
        self.ids.remove(index);
        Ok(())
    }
    pub fn bindings(&self, processor_order: Option<usize>) -> Vec<Binding> {
        self.rows()
            .into_iter()
            .enumerate()
            .map(|(rule_order, row)| Binding {
                row_id: row.id,
                source: "key_binder/bindings".into(),
                processor: "key_binder".into(),
                processor_order,
                rule_order,
                key: row.key,
                condition: Some(row.condition),
            })
            .collect::<Vec<_>>()
    }
    pub fn analysis(&self, processor_order: Option<usize>) -> Analysis {
        key_conflicts::analyze(&self.bindings(processor_order))
    }
    pub fn locate(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|candidate| candidate == id)
    }
    pub fn finish(self) -> Result<ConfigValue, String> {
        self.editor.finish().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_union_is_retained_and_invalid_operations_leave_session_unchanged() {
        let value = ConfigValue::List(vec![ConfigValue::Map(vec![
            ("accept".into(), ConfigValue::String("Tab".into())),
            ("when".into(), ConfigValue::String("future".into())),
            ("send".into(), ConfigValue::String("Tab".into())),
            ("custom".into(), ConfigValue::Bool(false)),
        ])]);
        let mut session = Session::new(value.clone()).unwrap();
        assert!(!session.rows()[0].editable);
        assert!(session.edit(0, "Tab", "always", "send", "Tab").is_err());
        assert!(session.move_row(0, 3).is_err());
        assert!(session.remove(3).is_err());
        assert_eq!(session.locate("binding-0"), Some(0));
        assert_eq!(session.finish().unwrap(), value);
    }

    #[test]
    fn local_changes_preserve_unknown_members_and_stable_row_ids() {
        let mut session = Session::new(ConfigValue::EmptyList).unwrap();
        session.add().unwrap();
        session.add().unwrap();
        let mut value = session.finish().unwrap();
        let ConfigValue::List(items) = &mut value else {
            unreachable!()
        };
        let ConfigValue::Map(fields) = &mut items[0] else {
            unreachable!()
        };
        fields.push(("custom".into(), ConfigValue::Integer(9)));
        let original = value.clone();
        let mut session = Session::new(value).unwrap();
        assert_eq!(session.analysis(Some(1)).conflicts.len(), 1);
        session
            .edit(0, "Tab", "composing", "toggle", "ascii_mode")
            .unwrap();
        session.move_row(0, 1).unwrap();
        assert_eq!(session.rows()[1].id, "binding-0");
        let result = session.finish().unwrap();
        let ConfigValue::List(items) = result else {
            unreachable!()
        };
        let ConfigValue::Map(fields) = &items[1] else {
            unreachable!()
        };
        assert!(fields.contains(&("custom".into(), ConfigValue::Integer(9))));
        let cancelled = Session::new(original.clone()).unwrap();
        drop(cancelled);
        assert_ne!(original, ConfigValue::EmptyList);
    }
}
