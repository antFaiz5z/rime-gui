//! 结构化编辑器只在已知的隔离方案建立本地会话，完成后交给工作台草稿。

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use rime_gui_core::{
    candidate_settings::{MenuIssue, menu_slots},
    config::{Scope, ValueSource},
    config_yaml::{ConfigValue, PatchEdit, compiled_value},
    dictionary_settings::{self, Dictionary, LearningDatabase, ResourceCatalog, Selection},
    key_conflicts::{self, Binding, ConflictKind},
    opencc::{self, Direction, Request, Resource},
    spelling_rules::{self, Preset, SchemeKind},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{Sample, Workbench, appearance, bindings, field, refresh_and_schedule, resources};
use crate::{BindingRowData, WorkbenchWindow};

const SAMPLE_SCHEMA: &str = r#"schema:
  schema_id: synthetic
  name: Workbench
menu:
  page_size: 5
engine:
  processors:
    - ascii_composer
    - key_binder
    - speller
  filters:
    - simplifier@traditional
    - uniquifier
traditional:
  opencc_config: s2t.json
  option_name: traditional
  custom_member: keep
switches:
  - name: traditional
    reset: 0
ascii_composer:
  switch_key:
    Shift_L: commit_code
key_binder:
  bindings:
    - when: composing
      accept: Shift_L
      send: Left
      custom_member: keep
    - when: composing
      accept: Shift_L
      send: Right
    - when: has_menu
      accept: Shift_L
      send: Page_Down
speller:
  algebra:
    - derive/^n/l/
translator:
  dictionary: sample
  user_dict: learning
  enable_user_dict: true
  custom_member: keep
"#;

const BINDINGS: &str = "key_binder/bindings";
const SPELLING: &str = "speller/algebra";
const CONDITIONS: [&str; 5] = ["always", "composing", "has_menu", "paging", "predicting"];
const ACTIONS: [&str; 6] = [
    "send",
    "send_sequence",
    "toggle",
    "set_option",
    "unset_option",
    "select",
];
const DICTIONARIES: [&str; 4] = ["sample", "shared", "extended", "cyclic"];

pub(super) fn sample_sources() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("synthetic.schema.yaml".into(), SAMPLE_SCHEMA.into()),
        ("squirrel.yaml".into(), appearance::SOURCE.into()),
        ("sample.dict.yaml".into(), "---\nname: sample\nversion: '1'\nsort: original\nimport_tables:\n  - shared\n...\n样\tyang\n".into()),
        ("extended.dict.yaml".into(), "---\nname: extended\nversion: '1'\nsort: original\nimport_tables:\n  - shared\n...\n扩\tkuo\n".into()),
        ("shared.dict.yaml".into(), "---\nname: shared\nversion: '1'\nsort: original\n...\n例\tli\n".into()),
    ])
}

#[derive(Default)]
pub(super) struct Editors {
    mode: i32,
    binding: Option<bindings::Session>,
    spelling: Option<spelling_rules::Session>,
    selected: Option<usize>,
    pending: Option<Vec<(String, ConfigValue)>>,
    status: String,
    spelling_result: String,
}

struct SampleResources {
    dictionaries: BTreeMap<String, Dictionary>,
    learning: LearningDatabase,
}

impl Default for SampleResources {
    fn default() -> Self {
        Self {
            dictionaries: [
                ("sample", &["shared"][..]),
                ("shared", &[][..]),
                ("extended", &["shared"][..]),
                ("cyclic", &["cyclic"][..]),
            ]
            .into_iter()
            .map(|(id, imports)| {
                (
                    id.into(),
                    Dictionary {
                        id: id.into(),
                        import_tables: imports.iter().map(|id| (*id).into()).collect(),
                    },
                )
            })
            .collect(),
            learning: LearningDatabase {
                id: "learning".into(),
                exists: true,
            },
        }
    }
}

impl ResourceCatalog for SampleResources {
    fn dictionary(&self, id: &str) -> Option<&Dictionary> {
        self.dictionaries.get(id)
    }
    fn learning(&self, id: &str) -> Option<&LearningDatabase> {
        (self.learning.id == id).then_some(&self.learning)
    }
}

fn dictionary_choices(sample: &Sample) -> Vec<&str> {
    DICTIONARIES
        .into_iter()
        .chain(resources::dictionary_ids(sample).filter(|id| !DICTIONARIES.contains(id)))
        .collect()
}

fn dictionary_catalog(sample: &Sample) -> SampleResources {
    let mut catalog = SampleResources::default();
    for (file, source) in &sample.sources {
        if file.ends_with(".dict.yaml")
            && let Ok(dictionary) = rime_gui_core::static_dictionary::inspect(source.as_bytes())
        {
            catalog
                .dictionaries
                .insert(dictionary.metadata.id.clone(), dictionary.metadata);
        }
    }
    catalog
}

fn current(sample: &Sample, path: &str) -> Result<Option<ConfigValue>, String> {
    current_in(sample, Scope::Schema, path)
}

fn current_in(sample: &Sample, scope: Scope, path: &str) -> Result<Option<ConfigValue>, String> {
    let plan = sample.draft.plan.as_ref().ok_or("需要重新读取配置")?;
    match plan.inspect(scope, &field(path), None).source {
        ValueSource::Explicit { value, .. } | ValueSource::Inherited { value, .. } => {
            Ok(Some(value))
        }
        ValueSource::ReadOnly(reason) => Err(reason),
        ValueSource::Unset => compiled_value(
            sample
                .sources
                .get(if scope == Scope::Frontend {
                    "squirrel.yaml"
                } else {
                    "synthetic.schema.yaml"
                })
                .ok_or("方案来源未确认")?,
            path,
        )
        .map_err(|error| error.to_string()),
    }
}

fn choice<T: Copy>(options: &[T], index: i32) -> Result<T, String> {
    usize::try_from(index)
        .ok()
        .and_then(|index| options.get(index))
        .copied()
        .ok_or_else(|| "请选择有效的选项".into())
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items)).into()
}

fn text_values(list: ConfigValue) -> Option<Vec<String>> {
    match list {
        ConfigValue::EmptyList => Some(Vec::new()),
        ConfigValue::List(items) => items
            .into_iter()
            .map(|value| match value {
                ConfigValue::String(value) => Some(value),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn map_string<'a>(value: &'a ConfigValue, name: &str) -> Option<&'a str> {
    let ConfigValue::Map(entries) = value else {
        return None;
    };
    entries.iter().find_map(|(key, value)| match value {
        ConfigValue::String(value) if key == name => Some(value.as_str()),
        _ => None,
    })
}

fn opencc_review(sample: &Sample, request: &Request) -> Result<opencc::GuidedPlan, String> {
    let filters = current(sample, "engine/filters")?.unwrap_or(ConfigValue::EmptyList);
    let switches = current(sample, "switches")?.unwrap_or(ConfigValue::EmptyList);
    let mut values = vec![
        (
            "engine".into(),
            ConfigValue::Map(vec![("filters".into(), filters)]),
        ),
        ("switches".into(), switches),
    ];
    if let Some(value) = current(sample, &request.instance)? {
        values.push((request.instance.clone(), value));
    }
    let resources = ["s2t.json", "t2s.json"].map(|configuration| Resource {
        configuration: configuration.into(),
        configuration_present: true,
        dependencies_verified: true,
    });
    opencc::prepare(&ConfigValue::Map(values), request, &resources)
}

fn apply_changes(
    state: &mut Workbench,
    scope: Scope,
    changes: Vec<(String, ConfigValue)>,
) -> Result<(), String> {
    if state.busy || state.sample.is_none() {
        return Err("请等待当前目标操作结束".into());
    }
    let sample = state.sample.as_ref().ok_or("当前目标无法编辑")?;
    let mut edits = Vec::new();
    for (path, value) in changes {
        if current_in(sample, scope, &path)?.as_ref() != Some(&value) {
            edits.push((scope, field(&path), PatchEdit::Set(value)));
        }
    }
    state.install_edits(edits)
}

fn patch_summary(file: &str, changes: &[(String, ConfigValue)]) -> String {
    let mut lines = vec![format!("{file} · patch")];
    for (path, value) in changes {
        lines.push(format!("{path}\n  {value:?}"));
    }
    lines.join("\n")
}

fn draw_binding(window: &WorkbenchWindow, state: &Workbench) {
    let Some(session) = &state.guided.binding else {
        return;
    };
    let rows = session.rows();
    let row = state.guided.selected.and_then(|index| rows.get(index));
    window.set_binding_selected(state.guided.selected.map_or(-1, |index| index as i32));
    window.set_binding_editable(row.is_some_and(|row| row.editable));
    window.set_binding_key(row.map_or("", |row| &row.key).into());
    window.set_binding_condition(
        row.and_then(|row| CONDITIONS.iter().position(|value| *value == row.condition))
            .map_or(-1, |index| index as i32),
    );
    window.set_binding_action(
        row.and_then(|row| ACTIONS.iter().position(|value| *value == row.action))
            .map_or(-1, |index| index as i32),
    );
    window.set_binding_argument(row.map_or("", |row| &row.argument).into());
    window.set_binding_rows(model(
        rows.into_iter()
            .map(|row| BindingRowData {
                id: row.id.into(),
                key: row.key.into(),
                condition: row.condition.into(),
                action: row.action.into(),
                argument: row.argument.into(),
                editable: row.editable,
            })
            .collect(),
    ));
    let mut prefix = Vec::new();
    let sample = state.sample.as_ref();
    let processors = sample
        .and_then(|sample| current(sample, "engine/processors").ok().flatten())
        .and_then(text_values)
        .unwrap_or_default();
    let order = processors
        .iter()
        .position(|processor| processor == "key_binder");
    if let Some(sample) = sample
        && let Ok(Some(ConfigValue::Map(keys))) = current(sample, "ascii_composer/switch_key")
    {
        prefix.extend(
            keys.into_iter()
                .enumerate()
                .filter_map(|(rule_order, (key, action))| {
                    let ConfigValue::String(action) = action else {
                        return None;
                    };
                    (action != "noop").then(|| Binding {
                        row_id: format!("ascii-{rule_order}"),
                        source: "ascii_composer/switch_key".into(),
                        processor: "ascii_composer".into(),
                        processor_order: processors
                            .iter()
                            .position(|processor| processor == "ascii_composer"),
                        rule_order,
                        key,
                        condition: Some("always".into()),
                    })
                }),
        );
    }
    let report = if prefix.is_empty() {
        session.analysis(order)
    } else {
        prefix.extend(session.bindings(order));
        key_conflicts::analyze(&prefix)
    };
    window.set_binding_findings(model(
        report
            .conflicts
            .into_iter()
            .map(|conflict| {
                let address = |id: &str| {
                    session.locate(id).map_or_else(
                        || "中西文切换".to_string(),
                        |index| format!("第 {} 行", index + 1),
                    )
                };
                let label = match conflict.kind {
                    ConflictKind::Duplicate => "确定重复",
                    ConflictKind::PossibleInterception => "条件重叠或可能前级截获",
                };
                crate::BindingFindingData {
                    title: format!(
                        "{} · {label} · {} → {}",
                        conflict.normalized_key,
                        address(&conflict.earlier_row),
                        address(&conflict.later_row)
                    )
                    .into(),
                    row_id: conflict.later_row.into(),
                }
            })
            .collect(),
    ));
    window.set_guided_status(
        if state.guided.status.is_empty() && !report.unassessed_rows.is_empty() {
            format!(
                "{} 行的条件、键或顺序待核对，保留原值",
                report.unassessed_rows.len()
            )
            .into()
        } else {
            state.guided.status.as_str().into()
        },
    );
}

fn draw_spelling(window: &WorkbenchWindow, editors: &Editors) {
    let Some(session) = &editors.spelling else {
        return;
    };
    let row = editors
        .selected
        .and_then(|index| session.rules().get(index));
    let rule = row.and_then(|row| match row {
        ConfigValue::String(text) => Some(text.as_str()),
        _ => None,
    });
    window.set_spelling_selected(editors.selected.map_or(-1, |index| index as i32));
    window.set_spelling_editable(rule.is_some());
    window.set_spelling_rule(rule.unwrap_or_default().into());
    window.set_spelling_rows(model(
        session
            .rules()
            .iter()
            .map(|rule| match rule {
                ConfigValue::String(text) => text.as_str().into(),
                other => format!("保留原值 · {other:?}").into(),
            })
            .collect(),
    ));
    window.set_spelling_result(editors.spelling_result.as_str().into());
    window.set_guided_status(editors.status.as_str().into());
}

fn index(raw: i32) -> Result<usize, String> {
    usize::try_from(raw).map_err(|_| "请选择一行".into())
}

pub(super) fn bind(window: &WorkbenchWindow, state: &Rc<RefCell<Workbench>>) {
    let weak = window.as_weak();
    let shared = state.clone();
    window.on_guided_open(move |id| {
        let Some(window) = weak.upgrade() else {
            return -1;
        };
        let mode = match id.as_str() {
            "engine-121" => 6,
            "guide/opencc" | "engine-097" => 7,
            "guide/dictionary" => 8,
            "engine-042" => 9,
            "guide/menu" | "engine-004" => 10,
            "guide/appearance"
            | "squirrel.style/candidate_list_layout"
            | "squirrel.style/text_orientation"
            | "squirrel.preset_color_schemes/{theme}/back_color" => 11,
            _ => return 0,
        };
        let mut state = shared.borrow_mut();
        state.guided = Editors::default();
        let Some(sample) = state
            .sample
            .as_ref()
            .filter(|sample| !sample.recovery_blocked)
        else {
            return -1;
        };
        let mut editors = Editors {
            mode,
            ..Editors::default()
        };
        let result = match mode {
            6 => current(sample, BINDINGS)
                .and_then(|value| bindings::Session::new(value.unwrap_or(ConfigValue::EmptyList)))
                .map(|session| {
                    editors.selected = (!session.rows().is_empty()).then_some(0);
                    editors.binding = Some(session);
                }),
            9 => current(sample, SPELLING)
                .and_then(|value| {
                    spelling_rules::Session::new(value.unwrap_or(ConfigValue::EmptyList))
                })
                .map(|session| {
                    editors.selected = (!session.rules().is_empty()).then_some(0);
                    editors.spelling = Some(session);
                    window.set_spelling_full_pinyin(true);
                }),
            8 => current(sample, "translator").map(|value| {
                let value = value.unwrap_or(ConfigValue::EmptyMap);
                let dictionaries = dictionary_choices(sample);
                window.set_dictionary_items(model(
                    dictionaries
                        .iter()
                        .map(|id| SharedString::from(*id))
                        .collect(),
                ));
                window.set_dictionary_index(
                    map_string(&value, "dictionary")
                        .and_then(|id| dictionaries.iter().position(|item| *item == id))
                        .map_or(-1, |index| index as i32),
                );
                window.set_dictionary_user(
                    map_string(&value, "user_dict").unwrap_or_default().into(),
                );
                let enabled = matches!(
                    current(sample, "translator/enable_user_dict"),
                    Ok(Some(ConfigValue::Bool(true)))
                );
                window.set_dictionary_learning(enabled);
            }),
            10 => open_menu(&window, sample),
            11 => fill_appearance(&window, sample, 0),
            _ => Ok(()),
        };
        if let Err(error) = result {
            window.set_guided_can_apply(false);
            window.set_binding_rows(ModelRc::default());
            window.set_spelling_rows(ModelRc::default());
            window.set_guided_status(error.into());
            return mode;
        }
        state.guided = editors;
        window.set_guided_status("".into());
        window.set_guided_preview("".into());
        window.set_guided_can_apply(false);
        draw_binding(&window, &state);
        draw_spelling(&window, &state.guided);
        mode
    });

    window.on_guided_close({
        let shared = state.clone();
        move || {
            shared.borrow_mut().guided = Editors::default();
        }
    });

    window.on_guided_commit({
        let shared = state.clone();
        let weak = window.as_weak();
        move |mode| {
            let result = {
                let mut state = shared.borrow_mut();
                if state.guided.mode != mode {
                    return false;
                }
                let changes = match mode {
                    6 => state
                        .guided
                        .binding
                        .clone()
                        .ok_or("没有按键编辑会话".into())
                        .and_then(bindings::Session::finish)
                        .map(|value| vec![(BINDINGS.into(), value)]),
                    9 => state
                        .guided
                        .spelling
                        .clone()
                        .ok_or("没有拼写编辑会话".into())
                        .map(|session| vec![(SPELLING.into(), session.finish())]),
                    _ => state
                        .guided
                        .pending
                        .clone()
                        .ok_or("请先生成可应用的配置预览".into()),
                };
                let scope = if mode == 11 {
                    Scope::Frontend
                } else {
                    Scope::Schema
                };
                changes.and_then(|changes| apply_changes(&mut state, scope, changes))
            };
            match result {
                Ok(()) => {
                    refresh_and_schedule(&weak, &shared);
                    true
                }
                Err(error) => {
                    if let Some(window) = weak.upgrade() {
                        window.set_guided_status(error.into());
                    }
                    false
                }
            }
        }
    });

    window.on_guided_invalidate({
        let shared = state.clone();
        let weak = window.as_weak();
        move || {
            shared.borrow_mut().guided.pending = None;
            if let Some(window) = weak.upgrade() {
                window.set_guided_can_apply(false);
            }
        }
    });

    window.on_opencc_preview({
        let shared = state.clone();
        let weak = window.as_weak();
        move |instance, option, direction, enabled| {
            let mut state = shared.borrow_mut();
            let plan = (|| {
                let sample = state.sample.as_ref().ok_or("没有可验证的目标")?;
                let direction = choice(
                    &[
                        Direction::SimplifiedToTraditional,
                        Direction::TraditionalToSimplified,
                        Direction::SimplifiedToTaiwan,
                        Direction::SimplifiedToHongKong,
                    ],
                    direction,
                )?;
                opencc_review(
                    sample,
                    &Request {
                        instance: instance.to_string(),
                        option: option.to_string(),
                        direction,
                        enabled,
                    },
                )
            })();
            if let Some(window) = weak.upgrade() {
                match plan {
                    Ok(plan) => {
                        let allowed = plan.can_apply();
                        let message = if allowed {
                            "合成资源清单已核对配置和字典链".into()
                        } else {
                            format!("缺少或尚未核实资源 · {}", plan.missing_resources.join("、"))
                        };
                        show_preview(&window, &mut state.guided, plan.changes, message, allowed);
                    }
                    Err(error) => {
                        show_preview(&window, &mut state.guided, Vec::new(), error, false)
                    }
                }
            }
        }
    });

    window.on_dictionary_preview({
        let shared = state.clone();
        let weak = window.as_weak();
        move |instance, selected, user_dict, enabled| {
            let mut state = shared.borrow_mut();
            let preview = (|| {
                let sample = state.sample.as_ref().ok_or("没有可验证的目标")?;
                if instance != "translator" {
                    return Err("此合成目标只确认了 translator 实例".into());
                }
                let original = current(sample, &instance)?.unwrap_or(ConfigValue::EmptyMap);
                let selection = Selection {
                    dictionary: choice(&dictionary_choices(sample), selected)?.into(),
                    user_dict: user_dict.to_string(),
                    enable_user_dict: enabled,
                };
                Ok(dictionary_settings::plan(
                    &dictionary_catalog(sample),
                    &instance,
                    &original,
                    &selection,
                ))
            })();
            if let Some(window) = weak.upgrade() {
                match preview {
                    Ok(preview) => {
                        let allowed = preview.can_apply() && !preview.changed_paths.is_empty();
                        let mut report = preview.errors;
                        report.extend(preview.warnings);
                        if !preview.import_tables.is_empty() {
                            report
                                .push(format!("直接引用 · {}", preview.import_tables.join(" → ")));
                        }
                        show_preview(
                            &window,
                            &mut state.guided,
                            vec![(instance.to_string(), preview.value)],
                            report.join("\n"),
                            allowed,
                        );
                    }
                    Err(error) => {
                        show_preview(&window, &mut state.guided, Vec::new(), error, false)
                    }
                }
            }
        }
    });

    window.on_menu_preview({
        let shared = state.clone();
        let weak = window.as_weak();
        move |page, keys, labels| {
            let mut state = shared.borrow_mut();
            let Some(sample) = state.sample.as_ref() else {
                return;
            };
            let labels: Vec<String> = labels
                .split(',')
                .map(|part| part.trim().to_owned())
                .collect();
            let labels = (!(labels.len() == 1 && labels[0].is_empty())).then_some(labels);
            let accepted = (!keys.is_empty()).then_some(keys.as_str());
            let original_keys = current(sample, "menu/alternative_select_keys")
                .ok()
                .flatten();
            let original_labels = current(sample, "menu/alternative_select_labels")
                .ok()
                .flatten()
                .and_then(text_values);
            let original_keys = match &original_keys {
                Some(ConfigValue::String(value)) => Some(value.as_str()),
                _ => None,
            };
            let preview = menu_slots(
                i64::from(page),
                accepted.or(original_keys),
                labels.as_deref().or(original_labels.as_deref()),
            );
            let message = menu_message(&preview);
            let valid = !preview.issues.iter().any(|issue| {
                matches!(
                    issue,
                    MenuIssue::InvalidPageSize
                        | MenuIssue::MissingKey(_)
                        | MenuIssue::MissingLabel(_)
                        | MenuIssue::DuplicateKey(_)
                )
            });
            let mut changes = vec![(
                "menu/page_size".into(),
                ConfigValue::Integer(i64::from(page)),
            )];
            if let Some(keys) = accepted {
                changes.push((
                    "menu/alternative_select_keys".into(),
                    ConfigValue::String(keys.into()),
                ));
            }
            if let Some(labels) = labels {
                changes.push((
                    "menu/alternative_select_labels".into(),
                    ConfigValue::List(labels.into_iter().map(ConfigValue::String).collect()),
                ));
            }
            if let Some(window) = weak.upgrade() {
                show_preview(&window, &mut state.guided, changes, message, valid);
            }
        }
    });

    bind_binding(window, state);
    bind_spelling(window, state);
    bind_appearance(window, state);
}

fn show_preview(
    window: &WorkbenchWindow,
    editors: &mut Editors,
    changes: Vec<(String, ConfigValue)>,
    message: String,
    allowed: bool,
) {
    let allowed = allowed && !changes.is_empty();
    window.set_guided_status(message.into());
    window.set_guided_preview(if changes.is_empty() {
        "没有待写入的字段".into()
    } else {
        patch_summary(
            if editors.mode == 11 {
                "squirrel.custom.yaml"
            } else {
                "synthetic.custom.yaml"
            },
            &changes,
        )
        .into()
    });
    window.set_guided_can_apply(allowed);
    editors.pending = allowed.then_some(changes);
}

fn open_menu(window: &WorkbenchWindow, sample: &Sample) -> Result<(), String> {
    let page = match current(sample, "menu/page_size")? {
        Some(ConfigValue::Integer(value)) => {
            i32::try_from(value).map_err(|_| "候选数原值超出范围")?
        }
        _ => 5,
    };
    let keys = match current(sample, "menu/alternative_select_keys")? {
        Some(ConfigValue::String(value)) => value,
        None => String::new(),
        _ => return Err("选择键原值需要保留".into()),
    };
    let labels = match current(sample, "menu/alternative_select_labels")? {
        Some(value) => text_values(value)
            .ok_or("选择标签含未知原始类型")?
            .join(", "),
        None => String::new(),
    };
    window.set_menu_page_count(page);
    window.set_menu_keys(keys.into());
    window.set_menu_labels(labels.into());
    Ok(())
}

fn menu_message(preview: &rime_gui_core::candidate_settings::MenuPreview) -> String {
    let mut messages = preview
        .slots
        .iter()
        .map(|slot| {
            format!(
                "{} · 按键 {} · 标签 {}",
                slot.position,
                slot.key
                    .map_or_else(|| "缺失".into(), |key| key.to_string()),
                slot.label.as_deref().unwrap_or("缺失")
            )
        })
        .collect::<Vec<_>>();
    messages.extend(preview.issues.iter().map(|issue| match issue {
        MenuIssue::InvalidPageSize => "候选数应为 1 至 10".into(),
        MenuIssue::MissingKey(position) => format!("第 {position} 位缺少按键"),
        MenuIssue::MissingLabel(position) => format!("第 {position} 位缺少标签"),
        MenuIssue::DuplicateKey(key) => format!("重复选择键 {key}"),
        MenuIssue::ExtraKeys(count) => format!("多出的 {count} 个选择键将保留"),
        MenuIssue::ExtraLabels(count) => format!("多出的 {count} 个标签将保留"),
    }));
    messages.join("\n")
}

fn bind_binding(window: &WorkbenchWindow, state: &Rc<RefCell<Workbench>>) {
    window.on_binding_operation({
        let shared = state.clone();
        let weak = window.as_weak();
        move |operation, from, to, id| {
            let mut state = shared.borrow_mut();
            let editors = &mut state.guided;
            let Some(session) = editors.binding.as_mut() else {
                return;
            };
            let result = match operation.as_str() {
                "select" => index(from).map(|index| {
                    editors.selected = Some(index);
                }),
                "locate" => session
                    .locate(&id)
                    .ok_or("该来源位于中西文切换设置")
                    .map_err(str::to_owned)
                    .map(|index| {
                        editors.selected = Some(index);
                    }),
                "move" => index(from).and_then(|from| {
                    index(to).and_then(|to| {
                        session.move_row(from, to).map(|()| {
                            editors.selected = Some(to);
                        })
                    })
                }),
                "add" => session.add().map(|()| {
                    editors.selected = session.rows().len().checked_sub(1);
                }),
                "remove" => index(from)
                    .and_then(|index| session.remove(index))
                    .map(|()| {
                        editors.selected = session.rows().len().checked_sub(1);
                    }),
                _ => return,
            };
            editors.status = result.err().unwrap_or_default();
            if let Some(window) = weak.upgrade() {
                draw_binding(&window, &state);
            }
        }
    });
    window.on_binding_update({
        let shared = state.clone();
        let weak = window.as_weak();
        move |row, key, condition, action, argument| {
            let mut state = shared.borrow_mut();
            let editors = &mut state.guided;
            let Some(session) = editors.binding.as_mut() else {
                return;
            };
            let result = (|| {
                session.edit(
                    index(row)?,
                    &key,
                    choice(&CONDITIONS, condition)?,
                    choice(&ACTIONS, action)?,
                    &argument,
                )
            })();
            editors.status = result.err().unwrap_or_default();
            if let Some(window) = weak.upgrade() {
                draw_binding(&window, &state);
            }
        }
    });
}

fn bind_spelling(window: &WorkbenchWindow, state: &Rc<RefCell<Workbench>>) {
    window.on_spelling_operation({
        let shared = state.clone();
        let weak = window.as_weak();
        move |operation, from, to, text| {
            let mut state = shared.borrow_mut();
            let editors = &mut state.guided;
            let Some(session) = editors.spelling.as_mut() else {
                return;
            };
            let result = (|| -> Result<(), String> {
                match operation.as_str() {
                    "select" => {
                        editors.selected = Some(index(from)?);
                    }
                    "update" => {
                        session.replace(index(from)?, text.to_string())?;
                    }
                    "move" => {
                        session.move_rule(index(from)?, index(to)?)?;
                        editors.selected = Some(index(to)?);
                    }
                    "add" => {
                        session.add(text.to_string())?;
                        editors.selected = session.rules().len().checked_sub(1);
                    }
                    "remove" => {
                        session.remove(index(from)?)?;
                        editors.selected = session.rules().len().checked_sub(1);
                    }
                    "preset" => {
                        session.add_preset(
                            SchemeKind::FullPinyin,
                            choice(&[Preset::Nl, Preset::Zh, Preset::En], from)?,
                        )?;
                    }
                    "sample" => {
                        let Some(ConfigValue::String(rule)) = session.rules().get(index(from)?)
                        else {
                            return Err("选择可读取的规则后试样".into());
                        };
                        let result = spelling_rules::preview(rule, &text)?;
                        editors.spelling_result =
                            format!("{}\n{}", result.values.join(" / "), result.explanation);
                    }
                    _ => return Err("未知的规则操作".into()),
                }
                Ok(())
            })();
            editors.status = result.err().unwrap_or_default();
            if let Some(window) = weak.upgrade() {
                draw_spelling(&window, editors);
            }
        }
    });
}

fn fill_appearance(window: &WorkbenchWindow, sample: &Sample, index: i32) -> Result<(), String> {
    let theme = choice(&appearance::THEMES, index)?;
    let read = |key: &str| current_in(sample, Scope::Frontend, key);
    let choice_index = |key: &str, options: &[&str]| -> Result<i32, String> {
        let scoped = read(&format!("preset_color_schemes/{theme}/{key}"))?;
        let value = match scoped {
            Some(value) => Some(value),
            None => read(&format!("style/{key}"))?,
        };
        Ok(match value {
            Some(ConfigValue::String(value)) => options
                .iter()
                .position(|option| *option == value)
                .map_or(-1, |index| index as i32),
            _ => -1,
        })
    };
    let color = match read(&format!("preset_color_schemes/{theme}/back_color"))? {
        Some(ConfigValue::String(value)) => value,
        _ => return Err("原色值类型待核对，保留现有主题".into()),
    };
    window.set_appearance_theme(index);
    window.set_appearance_layout(choice_index("candidate_list_layout", &appearance::LAYOUTS)?);
    window.set_appearance_orientation(choice_index("text_orientation", &appearance::ORIENTATIONS)?);
    window.set_appearance_background(color.as_str().into());
    window.set_appearance_swatch(appearance::color(&color).map_or(slint::Color::default(), swatch));
    Ok(())
}

fn swatch(color: rime_gui_core::candidate_settings::Rgba) -> slint::Color {
    slint::Color::from_argb_u8(color.alpha, color.red, color.green, color.blue)
}

fn bind_appearance(window: &WorkbenchWindow, state: &Rc<RefCell<Workbench>>) {
    window.on_appearance_theme_chosen({
        let weak = window.as_weak();
        let shared = state.clone();
        move |index| {
            let mut state = shared.borrow_mut();
            if state.guided.mode != 11 {
                return;
            }
            state.guided.pending = None;
            if let (Some(window), Some(sample)) = (weak.upgrade(), state.sample.as_ref()) {
                window.set_guided_can_apply(false);
                window.set_guided_preview("".into());
                window.set_guided_status(
                    fill_appearance(&window, sample, index)
                        .err()
                        .unwrap_or_default()
                        .into(),
                );
            }
        }
    });

    window.on_appearance_preview({
        let weak = window.as_weak();
        let shared = state.clone();
        move |theme, layout, orientation, background| {
            let mut state = shared.borrow_mut();
            let Some(window) = weak.upgrade() else {
                return;
            };
            if state.guided.mode != 11 {
                return;
            }
            let result = (|| -> Result<_, String> {
                let color = appearance::color(&background)
                    .ok_or("鼠须管色值应为 0xBBGGRR 或 0xAABBGGRR")?;
                let theme = choice(&appearance::THEMES, theme)?;
                let layout = choice(&appearance::LAYOUTS, layout)?;
                let orientation = choice(&appearance::ORIENTATIONS, orientation)?;
                window.set_appearance_swatch(swatch(color));
                let channels = format!(
                    "红 {} · 绿 {} · 蓝 {} · 透明度 {} / 255 · 主题布局优先于全局样式",
                    color.red, color.green, color.blue, color.alpha
                );
                Ok((
                    appearance::overrides(theme, layout, orientation, &background),
                    channels,
                ))
            })();
            match result {
                Ok((changes, message)) => {
                    show_preview(&window, &mut state.guided, changes, message, true)
                }
                Err(error) => show_preview(&window, &mut state.guided, Vec::new(), error, false),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_uses_frontend_scope_and_restores_initial_absence() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut state = Workbench::new(None, true).unwrap();
        let changes = appearance::overrides("graphite", "linear", "vertical", "0xaa224488");
        apply_changes(&mut state, Scope::Frontend, changes).unwrap();
        assert!(state.preview().starts_with("squirrel.custom.yaml"));
        assert!(!state.preview().contains("synthetic.custom.yaml"));
        state.deploy(1);
        assert!(state.saved_by_job, "{}", state.status);
        let sample = state.sample.as_mut().unwrap();
        let frontend = sample.store.root().join("squirrel.custom.yaml");
        let contents = std::fs::read_to_string(&frontend).unwrap();
        assert!(contents.contains("0xaa224488") && contents.contains("linear"));
        assert!(sample.sources["squirrel.yaml"].contains("private_style: keep"));
        state.recovery.refresh(sample).unwrap();
        state.recovery.review(sample).unwrap();
        let review = state.recovery.review.take().unwrap();
        state.restore(review);
        assert_eq!(state.status, "隔离配置已回滚 · 模拟部署生效未知");
        assert!(!frontend.exists());
    }

    #[test]
    fn guided_groups_compile_as_one_step_and_keep_unmanaged_members() {
        if std::env::var_os("RIME_GUI_TEST_DEPLOYER").is_none() {
            return;
        }
        let mut state = Workbench::new(None, true).unwrap();
        let sample = state.sample.as_ref().unwrap();
        let mut bindings =
            bindings::Session::new(current(sample, BINDINGS).unwrap().unwrap()).unwrap();
        bindings.move_row(0, 1).unwrap();
        let mut spelling =
            spelling_rules::Session::new(current(sample, SPELLING).unwrap().unwrap()).unwrap();
        spelling
            .add_preset(SchemeKind::FullPinyin, Preset::En)
            .unwrap();
        let opencc = opencc_review(
            sample,
            &Request {
                instance: "traditional".into(),
                direction: Direction::TraditionalToSimplified,
                option: "traditional".into(),
                enabled: true,
            },
        )
        .unwrap();
        assert!(opencc.can_apply());
        let dictionary = dictionary_settings::plan(
            &SampleResources::default(),
            "translator",
            &current(sample, "translator").unwrap().unwrap(),
            &Selection {
                dictionary: "extended".into(),
                user_dict: "learning".into(),
                enable_user_dict: false,
            },
        );
        assert!(dictionary.can_apply() && dictionary.rebuild_index);
        let mut changes = opencc.changes;
        changes.extend([
            (BINDINGS.into(), bindings.finish().unwrap()),
            (SPELLING.into(), spelling.finish()),
            ("translator".into(), dictionary.value),
        ]);
        let sample = state.sample.as_ref().unwrap();
        let learning = sample.store.root().join("guides.userdb");
        std::fs::write(&learning, b"existing learning").unwrap();
        apply_changes(&mut state, Scope::Schema, changes).unwrap();
        assert!(state.draft_count() >= 5);
        assert!(state.preview().contains("custom_member"));
        let submitted = state.preview();
        state.transfer_history(false);
        assert_eq!(state.draft_count(), 0);
        state.transfer_history(true);
        assert_eq!(state.preview(), submitted);

        let sample = state.sample.as_ref().unwrap();
        let (compiler, identity) = super::super::sample_compiler().unwrap();
        let compiled = sample
            .draft
            .plan
            .clone()
            .unwrap()
            .try_compile(&compiler, &identity, &sample.sources)
            .unwrap();
        let yaml = &compiled.preview().compiled_yaml;
        assert_eq!(
            compiled_value(yaml, "traditional/opencc_config").unwrap(),
            Some(ConfigValue::String("t2s.json".into()))
        );
        assert_eq!(
            compiled_value(yaml, "translator/dictionary").unwrap(),
            Some(ConfigValue::String("extended".into()))
        );
        assert_eq!(
            compiled_value(yaml, "translator/custom_member").unwrap(),
            Some(ConfigValue::String("keep".into()))
        );
        assert!(yaml.contains("derive/en$/eng/"));
        assert!(yaml.contains("simplifier@traditional") && yaml.contains("uniquifier"));
        state.deploy(1);
        assert!(state.saved_by_job, "{}", state.status);
        assert_eq!(std::fs::read(learning).unwrap(), b"existing learning");
    }
}
