//! 将固定版本配方、资源计划和方案列表投影到工作台。

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use rime_gui_core::{
    config::{Scope, ValueSource},
    config_store::{Change, ResourceUpdate},
    config_yaml::{ConfigValue, PatchEdit, edit_patch, patch_value},
    recipe_catalog::{RecipeCandidate, bundled_candidates, resolve},
    recipe_staging,
    resource_manifest::{KeepReason, Manifest, OwnedPatch, References},
    resource_plan::{self, Plan},
    resource_removal, scheme_selection, static_dictionary,
};

use super::{
    Sample, Workbench, WorkbenchWindow, extensions, field, learning, names, sample_compiler,
};
use crate::ResourceRowData;

pub(super) struct Review {
    plan: Plan,
    schema: String,
    kind: ReviewKind,
    details: Vec<String>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ReviewKind {
    Install,
    Remove,
    Restore,
    Dictionary,
}

pub(super) fn rows(state: &Workbench) -> Vec<ResourceRowData> {
    match (state.page, state.section) {
        (0, 0 | 1) => state
            .sample
            .as_ref()
            .map_or_else(Vec::new, |sample| schemes(sample, state.section == 0)),
        (0, 2) => {
            let mut rows = recipes(state);
            if state
                .sample
                .as_ref()
                .is_some_and(|sample| sample.store.has_resource_restore())
            {
                rows.push(row(
                    "last-removal",
                    "上次资源移除",
                    "核对原文件、关联补丁、当前状态后恢复",
                    "历史记录",
                    "预览恢复",
                    false,
                    false,
                ));
            }
            rows
        }
        (1, 0) => state.sample.as_ref().map_or_else(Vec::new, dictionaries),
        (1, 1) => state.sample.as_ref().map_or_else(Vec::new, |_| {
            vec![row(
                "custom_phrase.txt",
                "自定义短语",
                "词条、编码及顺序或权重",
                "文本交换",
                "导入与导出",
                false,
                false,
            )]
        }),
        (1, 2) => {
            let available = state.sample.is_some() && learning::available();
            vec![row(
                "user-dictionary",
                "个人学习词库",
                "需要目标前端提供兼容的独占访问接口",
                if available {
                    "隔离样本"
                } else {
                    "能力待确认"
                },
                if available { "交换学习词库" } else { "" },
                false,
                false,
            )]
        }
        (2, 0 | 1) => extensions::rows(state),
        _ => Vec::new(),
    }
}

pub(super) fn row(
    id: &str,
    name: &str,
    summary: &str,
    status: &str,
    action: &str,
    up: bool,
    down: bool,
) -> ResourceRowData {
    ResourceRowData {
        id: id.into(),
        name: name.into(),
        summary: summary.into(),
        status: status.into(),
        action: action.into(),
        move_up: up,
        move_down: down,
    }
}

fn label(id: &str) -> &str {
    match id {
        "luna-pinyin" | "luna_pinyin" => "明月拼音",
        "prelude" => "基础配置",
        "essay" => "八股文词库",
        "stroke" => "笔画",
        "synthetic" => "合成测试方案",
        _ => id,
    }
}

fn recipes(state: &Workbench) -> Vec<ResourceRowData> {
    static CANDIDATES: OnceLock<Result<Vec<RecipeCandidate>, &'static str>> = OnceLock::new();
    let owned = state
        .sample
        .as_ref()
        .and_then(|sample| manifest(sample).ok().flatten());
    match CANDIDATES.get_or_init(bundled_candidates) {
        Ok(candidates) => candidates
            .iter()
            .filter(|candidate| candidate.id != "stroke")
            .map(|candidate| {
                let deps = if candidate.dependencies.is_empty() {
                    String::new()
                } else {
                    format!(" · 依赖 {}", candidate.dependencies.join("、"))
                };
                row(
                    candidate.id,
                    label(candidate.id),
                    &format!("{} · {}{deps}", candidate.repository, candidate.license),
                    if owned
                        .as_ref()
                        .is_some_and(|value| value.resources.contains_key(candidate.id))
                    {
                        "已安装"
                    } else {
                        "固定版本候选"
                    },
                    if state
                        .sample
                        .as_ref()
                        .is_some_and(|sample| !sample.recovery_blocked)
                    {
                        if candidate.id == "luna-pinyin"
                            && owned
                                .as_ref()
                                .is_some_and(|value| value.resources.contains_key(candidate.id))
                        {
                            "预览移除"
                        } else {
                            "预览安装"
                        }
                    } else {
                        ""
                    },
                    false,
                    false,
                )
            })
            .collect(),
        Err(error) => vec![row("", "配方名录", error, "待核对", "", false, false)],
    }
}

fn manifest(sample: &Sample) -> Result<Option<Manifest>, String> {
    sample
        .store
        .resource_manifest()
        .map_err(|error| error.to_string())
}

fn schema_id(filename: &str) -> Option<&str> {
    filename.strip_suffix(".schema.yaml")
}

fn installed(sample: &Sample) -> BTreeSet<String> {
    sample
        .sources
        .keys()
        .filter_map(|name| schema_id(name).map(str::to_owned))
        .collect()
}

fn selection(sample: &Sample) -> Result<ConfigValue, String> {
    selection_in(sample, sample.draft.plan.as_ref())
}

fn selection_in(
    sample: &Sample,
    plan: Option<&rime_gui_core::config::ChangePlan>,
) -> Result<ConfigValue, String> {
    let plan = plan.ok_or("请先重新读取配置")?;
    match plan
        .inspect(Scope::Global, &field("schema_list"), None)
        .source
    {
        ValueSource::Explicit { value, .. } | ValueSource::Inherited { value, .. } => Ok(value),
        ValueSource::ReadOnly(reason) => Err(reason),
        ValueSource::Unset => scheme_selection::enable(None, &sample.target.schema),
    }
}

fn schemes(sample: &Sample, enabled_only: bool) -> Vec<ResourceRowData> {
    let result = selection(sample).and_then(|current| scheme_selection::configured_ids(&current));
    let ids = match result {
        Ok(ids) => ids,
        Err(error) => return vec![row("", "方案清单", &error, "待核对", "", false, false)],
    };
    let available = installed(sample);
    let listed: Vec<_> = if enabled_only {
        ids.clone()
    } else {
        available.iter().cloned().collect()
    };
    listed
        .iter()
        .map(|id| {
            let index = ids.iter().position(|active| active == id);
            let ready = available.contains(id) && !sample.recovery_blocked;
            row(
                id,
                label(id),
                id,
                if !available.contains(id) {
                    "源文件待确认"
                } else if index.is_some() {
                    "选单已配置"
                } else {
                    "已安装"
                },
                if !ready {
                    ""
                } else if index.is_some() {
                    "停用"
                } else {
                    "启用"
                },
                ready && index.is_some_and(|i| i > 0),
                ready && index.is_some_and(|i| i + 1 < ids.len()),
            )
        })
        .collect()
}

pub(super) fn edit_selection(state: &mut Workbench, id: &str, action: &str) -> Result<(), String> {
    let sample = state.sample.as_ref().ok_or("请先选择受支持的配置目标")?;
    if state.busy || !installed(sample).contains(id) {
        return Err("方案源文件尚未核实".into());
    }
    let current = selection(sample)?;
    let value = match action {
        "启用" => scheme_selection::enable(Some(&current), id)?,
        "停用" => scheme_selection::disable(&current, id)?,
        "上移" => scheme_selection::move_by(&current, id, -1)?,
        "下移" => scheme_selection::move_by(&current, id, 1)?,
        _ => return Err("未知方案操作".into()),
    };
    state.install_edits([(Scope::Global, field("schema_list"), PatchEdit::Set(value))])
}

enum DownloadError {
    Cancelled,
    Transport(String),
    Worker(String),
}

impl DownloadError {
    fn message(self) -> String {
        match self {
            Self::Cancelled => "配方下载已取消".into(),
            Self::Transport(reason) | Self::Worker(reason) => reason,
        }
    }
}

fn worker_download(
    id: &str,
    destination: &Path,
    cancelled: &AtomicBool,
    reviewed: bool,
) -> Result<(), DownloadError> {
    let engine = std::env::current_exe()
        .map_err(|_| DownloadError::Worker("无法定位配方工作进程".into()))?;
    let mut diagnostic =
        tempfile::tempfile().map_err(|_| DownloadError::Worker("无法创建下载任务记录".into()))?;
    let output = diagnostic
        .try_clone()
        .map_err(|_| DownloadError::Worker("无法写入下载任务记录".into()))?;
    let mut child = Command::new(engine)
        .arg(if reviewed {
            "--internal-download-assets"
        } else {
            "--internal-download-recipe"
        })
        .arg(id)
        .arg(destination)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(output)
        .spawn()
        .map_err(|_| DownloadError::Worker("无法启动配方下载".into()))?;
    let started = Instant::now();
    let timeout = Duration::from_secs(if reviewed { 90 } else { 15 });
    loop {
        if cancelled.load(Ordering::Acquire) || started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled.load(Ordering::Acquire) {
                DownloadError::Cancelled
            } else {
                DownloadError::Transport("配方下载超时".into())
            });
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                let message = (|| {
                    diagnostic.seek(SeekFrom::Start(0)).ok()?;
                    let mut text = String::new();
                    diagnostic.take(4096).read_to_string(&mut text).ok()?;
                    text.lines()
                        .find_map(|line| line.strip_prefix("松烟墨："))
                        .map(str::to_owned)
                })()
                .unwrap_or_else(|| "配方下载进程异常结束".into());
                return Err(if status.code() == Some(3) {
                    DownloadError::Transport(message)
                } else {
                    DownloadError::Worker(message)
                });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(DownloadError::Worker("无法取得配方下载结果".into()));
            }
        }
    }
}

pub(super) fn prepare_recipe(
    sample: &Sample,
    id: &str,
    cancelled: &AtomicBool,
) -> Result<Review, String> {
    let recipes = resolve(id)?;
    let workspace = tempfile::tempdir().map_err(|_| "无法创建下载工作区")?;
    let (staged, transport) = match worker_download(id, workspace.path(), cancelled, false) {
        Ok(()) => {
            let checkouts: BTreeMap<String, PathBuf> = recipes
                .iter()
                .map(|recipe| (recipe.id.into(), workspace.path().join(recipe.repository)))
                .collect();
            let staged = recipe_staging::prepare_checkouts(
                id,
                &checkouts,
                sample.store.root(),
                resource_plan::digest,
            )?;
            (staged, "从固定 Git 提交取得文件。".into())
        }
        Err(DownloadError::Transport(cause)) if !cancelled.load(Ordering::Acquire) => {
            let fallback = tempfile::tempdir().map_err(|_| "无法创建固定来源下载工作区")?;
            worker_download(id, fallback.path(), cancelled, true).map_err(|error| {
                format!("Git 下载：{cause}。固定 HTTPS 下载：{}", error.message())
            })?;
            let staged = recipe_staging::prepare_reviewed_sources(
                id,
                fallback.path(),
                sample.store.root(),
                resource_plan::digest,
            )?;
            (
                staged,
                format!("Git 下载：{cause}。已改用固定 HTTPS 来源，文件摘要核对通过。"),
            )
        }
        Err(error) => return Err(error.message()),
    };
    let plan = resource_plan::recipe_install(&sample.store, &sample.target.schema, staged)?
        .with_config(capture_config(sample)?)?;
    Ok(Review {
        plan,
        schema: if id == "luna-pinyin" {
            "luna_pinyin".into()
        } else {
            sample.target.schema.clone()
        },
        kind: ReviewKind::Install,
        details: vec![transport],
    })
}

fn capture_config(sample: &Sample) -> Result<Vec<Change>, String> {
    let config = sample
        .store
        .read(&names())
        .map_err(|error| error.to_string())?;
    Ok(config
        .files
        .into_iter()
        .map(|(file, value)| Change {
            file,
            before: value.clone(),
            after: value,
        })
        .collect())
}

const MOUNT_FIELD: &str = "translator/dictionary";

pub(super) fn dictionary_ids(sample: &Sample) -> impl Iterator<Item = &str> {
    sample
        .sources
        .keys()
        .filter_map(|name| name.strip_suffix(".dict.yaml"))
}

fn dictionaries(sample: &Sample) -> Vec<ResourceRowData> {
    let mut result = vec![row(
        "",
        "静态词典",
        "导入独立词典源文件，可挂载到当前方案",
        "UTF-8 YAML",
        "导入词典",
        false,
        false,
    )];
    result.extend(dictionary_ids(sample).map(|id| {
        let filename = format!("{id}.dict.yaml");
        row(
            &filename,
            id,
            &filename,
            "可检查源码",
            "导出源码",
            false,
            false,
        )
    }));
    result
}

fn prepare_dictionary(sample: &Sample, path: &Path, mount: bool) -> Result<Review, String> {
    const MAX_SOURCE_BYTES: u64 = 8 * 1024 * 1024;
    if !path.is_absolute()
        || !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && !meta.is_symlink())
    {
        return Err("请选择一个普通词典文件的完整路径".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_SOURCE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "无法读取词典源文件")?;
    if bytes.len() as u64 > MAX_SOURCE_BYTES {
        return Err("词典源文件超过当前试编译的 8 MiB 限制".into());
    }
    let dictionary = static_dictionary::inspect(&bytes)?;
    let id = dictionary.metadata.id.as_str();
    let mut details = vec![format!("词典 {} · 版本 {}", id, dictionary.version)];
    if !dictionary.metadata.import_tables.is_empty() {
        details.push(format!(
            "引用词典 {}",
            dictionary.metadata.import_tables.join("、")
        ));
    }
    let available = dictionary_ids(sample).map(str::to_owned).collect();
    let mut plan =
        resource_plan::dictionary_import(&sample.store, &sample.target.schema, &bytes, &available)?;
    let mut changes = capture_config(sample)?;
    if mount {
        let override_file = format!("{}.custom.yaml", sample.target.schema);
        let change = changes
            .iter_mut()
            .find(|item| item.file == override_file)
            .ok_or("缺少方案覆盖文件基线")?;
        let source = change
            .before
            .as_deref()
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| "方案补丁需要 UTF-8 编码")?;
        let before = source
            .map(|text| patch_value(text, MOUNT_FIELD))
            .transpose()
            .map_err(|error| error.to_string())?
            .flatten();
        let after = edit_patch(
            source,
            MOUNT_FIELD,
            &PatchEdit::Set(ConfigValue::String(id.into())),
        )
        .map_err(|error| error.to_string())?;
        change.after = after.map(String::into_bytes);
        plan = plan.with_owned_patch(
            OwnedPatch {
                owner: format!("dict.{id}"),
                file: override_file.clone(),
                config_path: MOUNT_FIELD.into(),
                before: before.map(|value| format!("{value:?}")),
                after: Some(id.into()),
            },
            &sample.target.schema,
        )?;
        details.push(format!("挂载 {}：{MOUNT_FIELD} = {id}", override_file));
    }
    Ok(Review {
        plan: plan.with_config(changes)?,
        schema: sample.target.schema.clone(),
        kind: ReviewKind::Dictionary,
        details,
    })
}

fn export_dictionary(sample: &Sample, file: &str, destination: &Path) -> Result<(), String> {
    check_export_location(destination, Some(sample.store.root()))?;
    if !file.ends_with(".dict.yaml") {
        return Err("未选中可导出的静态词典".into());
    }
    let source = sample
        .store
        .read_resource(file)
        .map_err(|error| error.to_string())?;
    let bytes = match source {
        Some(bytes) => bytes,
        None => sample
            .sources
            .get(file)
            .ok_or("无法读取词典源文件")?
            .as_bytes()
            .to_vec(),
    };
    static_dictionary::export_source(&static_dictionary::inspect(&bytes)?, destination)
}

pub(super) fn check_export_location(
    destination: &Path,
    target: Option<&Path>,
) -> Result<(), String> {
    let inside = destination
        .parent()
        .and_then(|path| path.canonicalize().ok())
        .is_some_and(|parent| target.is_some_and(|root| parent.starts_with(root)));
    if inside {
        Err("请导出到管理目录以外的位置".into())
    } else {
        Ok(())
    }
}

fn prepare_removal(sample: &Sample, id: &str) -> Result<Review, String> {
    if id != "luna-pinyin" {
        return Err("此资源尚无独立移除计划".into());
    }
    let changes = capture_config(sample)?;
    let installed = manifest(sample)?.ok_or("当前目标没有安装记录")?;
    // 两个方案源文件互为反查来源，基础配置和公共词库则独立保留。
    let selected = ["luna-pinyin", "stroke"]
        .into_iter()
        .filter(|id| installed.resources.contains_key(*id))
        .map(str::to_owned)
        .collect();
    let mut active = BTreeSet::from([sample.target.schema.clone()]);
    for current in [sample.draft.baseline.as_ref(), sample.draft.plan.as_ref()] {
        active.extend(scheme_selection::configured_ids(&selection_in(
            sample, current,
        )?)?);
    }
    let mut references = References::default();
    for change in &changes {
        let Some(before) = change.before.as_deref() else {
            continue;
        };
        let text = std::str::from_utf8(before).map_err(|_| "配置补丁的编码待核对")?;
        if ["__include", "__patch", "luna_pinyin", "stroke"]
            .iter()
            .any(|token| text.contains(token))
        {
            references.unresolved = true;
        }
    }
    let preview = resource_removal::prepare(&sample.store, &selected, &references, &active)?;
    let details = preview
        .keeps
        .iter()
        .map(|file| {
            let reason = match file.reason {
                KeepReason::Modified => "文件已手动修改",
                KeepReason::SharedOwner | KeepReason::Referenced => "仍有共享归属或方案引用",
                KeepReason::UnresolvedReferences => "引用尚未核对",
                _ => "缺少可安全移除的文件证据",
            };
            format!("保留 {} · {reason}", file.path)
        })
        .collect::<Vec<_>>();
    if !preview.retained_resources.is_empty() || preview.update.files.is_empty() {
        return Err(format!(
            "请先停用明月拼音和笔画方案，并核对待保留文件。\n{}",
            details.join("\n")
        ));
    }
    Ok(Review {
        plan: Plan::from_update(preview.update, changes)?,
        schema: sample.target.schema.clone(),
        kind: ReviewKind::Remove,
        details,
    })
}

fn prepare_restore(sample: &Sample) -> Result<Review, String> {
    let restore = sample
        .store
        .preview_resource_restore(&sample.target.schema)
        .map_err(|error| error.to_string())?;
    let schema = if restore
        .update
        .files
        .iter()
        .any(|file| file.file == "luna_pinyin.schema.yaml" && file.after.is_some())
    {
        "luna_pinyin".into()
    } else {
        sample.target.schema.clone()
    };
    Ok(Review {
        plan: Plan::from_update(restore.update, restore.config)?,
        schema,
        kind: ReviewKind::Restore,
        details: vec!["恢复上次移除的文件及归属。确认前核对当前状态，试编译通过后写入。".into()],
    })
}

impl Review {
    fn preview(&self) -> String {
        let mut lines = Vec::new();
        for entry in self.plan.manifest().resources.values() {
            lines.push(format!(
                "{}\n{} · {}",
                entry.source_url, entry.revision, entry.license
            ));
            if !entry.dependencies.is_empty() {
                lines.push(format!(
                    "依赖 {}",
                    entry
                        .dependencies
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                ));
            }
        }
        for file in self.plan.files() {
            let action = if file.after.is_none() {
                "移除"
            } else if file.before == file.after {
                "保留"
            } else if self.kind == ReviewKind::Restore {
                "恢复"
            } else {
                "新增"
            };
            lines.push(format!("{action} {}", file.file));
        }
        lines.extend(self.details.iter().cloned());
        if self.kind == ReviewKind::Install {
            lines.push("安装与启用是独立操作。安装前会在工作副本中试编译。".into());
        }
        lines.join("\n")
    }

    pub(super) fn apply(self, sample: &mut Sample) -> Result<bool, String> {
        let config_changed = self
            .plan
            .changes()
            .iter()
            .any(|change| change.before != change.after);
        let (compiler, engine) = sample_compiler()?;
        let names: Vec<_> = self
            .plan
            .files()
            .iter()
            .filter(|file| file.file.ends_with(".yaml"))
            .map(|file| file.file.clone())
            .collect();
        let mounted = if self.kind == ReviewKind::Dictionary && config_changed {
            self.plan
                .changes()
                .iter()
                .find(|change| change.before != change.after)
                .and_then(|change| change.after.as_deref())
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(|text| patch_value(text, MOUNT_FIELD))
                .transpose()
                .map_err(|error| error.to_string())?
                .flatten()
        } else {
            None
        };
        let plan = self
            .plan
            .try_compile(&compiler, &engine, &sample.sources, &self.schema)?;
        if let Some(expected) = mounted {
            let effective = rime_gui_core::config_yaml::compiled_value(
                &plan.compiled.compiled_yaml,
                MOUNT_FIELD,
            )
            .map_err(|error| error.to_string())?;
            if effective != Some(expected) {
                return Err("试编译结果与词典挂载预览不一致".into());
            }
        }
        let installed_sources: Vec<_> = names
            .into_iter()
            .map(|name| {
                let value = plan.compiled.sources.get(&name).cloned();
                (name, value)
            })
            .collect();
        plan.apply(&sample.store)
            .map_err(|error| sample.recover_failed_write(error))?;
        for (name, value) in installed_sources {
            if let Some(value) = value {
                sample.sources.insert(name, value);
            } else {
                sample.sources.remove(&name);
            }
        }
        if config_changed {
            sample.recapture_saved()?;
        }
        Ok(config_changed)
    }
}

pub(super) fn apply_phrase(sample: &mut Sample, change: Change) -> Result<(), String> {
    let before = manifest(sample)?;
    let after = before.clone().unwrap_or_else(|| Manifest {
        version: 1,
        target: sample.target.schema.clone(),
        resources: BTreeMap::new(),
        files: BTreeMap::new(),
        patches: Vec::new(),
    });
    sample
        .store
        .apply_resources(
            &[],
            ResourceUpdate {
                files: vec![change],
                before,
                after,
            },
        )
        .map_err(|error| sample.recover_failed_write(error.to_string()))?;
    Ok(())
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    window.set_resource_busy(state.busy);
    let review = state
        .sample
        .as_ref()
        .and_then(|sample| sample.resource_review.as_ref());
    window.set_resource_preview(
        review
            .map(Review::preview)
            .unwrap_or_else(|| state.status.clone())
            .into(),
    );
    window.set_resource_operation(
        match review.map(|review| review.kind) {
            Some(ReviewKind::Remove) => "移除",
            Some(ReviewKind::Restore) => "恢复",
            _ => "安装",
        }
        .into(),
    );
    window.set_resource_can_apply(review.is_some() && sample_compiler().is_ok() && !state.busy);
    window.set_phrase_lines(
        std::rc::Rc::new(slint::VecModel::from(
            state
                .phrases
                .rows()
                .into_iter()
                .map(slint::SharedString::from)
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
    window.set_dictionary_can_export(state.selected_dictionary.is_some() && !state.busy);
    window.set_phrase_issues(state.phrases.issues().into());
    window.set_phrase_status(state.phrases.status.as_str().into());
    window.set_phrase_can_apply(state.phrases.can_apply() && !state.busy);
}

pub(super) fn bind(window: &WorkbenchWindow, shared: std::rc::Rc<std::cell::RefCell<Workbench>>) {
    use super::{phrases, refresh_and_schedule, start_job};
    use slint::ComponentHandle;

    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_resource_action(move |id, action| {
            if shared.borrow().busy {
                return 0;
            }
            if shared.borrow().page == 2 {
                let result = extensions::open(&mut shared.borrow_mut(), &id);
                refresh_and_schedule(&weak, &shared);
                return result;
            }
            match action.as_str() {
                "预览安装" => {
                    let cancellation = std::sync::Arc::new(AtomicBool::new(false));
                    {
                        let mut state = shared.borrow_mut();
                        let Some(sample) = state.sample.as_mut() else {
                            return 0;
                        };
                        sample.resource_review = None;
                        state.resource_cancel = Some(cancellation.clone());
                    }
                    start_job(&weak, &shared, false, move |job| {
                        let Some(sample) = job.sample.as_mut() else {
                            return;
                        };
                        job.status = match prepare_recipe(sample, &id, &cancellation) {
                            Ok(review) if !cancellation.load(Ordering::Acquire) => {
                                sample.resource_review = Some(review);
                                "安装计划已就绪".into()
                            }
                            Ok(_) => "配方下载已取消".into(),
                            Err(error) => error,
                        };
                    });
                    12
                }
                "预览移除" | "预览恢复" => {
                    {
                        let mut state = shared.borrow_mut();
                        let Some(sample) = state.sample.as_mut() else {
                            return 0;
                        };
                        let preview = if action == "预览恢复" {
                            prepare_restore(sample)
                        } else {
                            prepare_removal(sample, &id)
                        };
                        match preview {
                            Ok(review) => sample.resource_review = Some(review),
                            Err(error) => {
                                sample.resource_review = None;
                                state.status = error;
                            }
                        }
                    }
                    refresh_and_schedule(&weak, &shared);
                    12
                }
                "导入词典" | "导出源码" => {
                    {
                        let mut state = shared.borrow_mut();
                        state.selected_dictionary = (action == "导出源码").then(|| id.to_string());
                        state.status = if action == "导出源码" {
                            format!("将原样导出 {id}")
                        } else {
                            "选择词典文件后预览安装或挂载。".into()
                        };
                        if let Some(sample) = state.sample.as_mut() {
                            sample.resource_review = None;
                        }
                    }
                    refresh_and_schedule(&weak, &shared);
                    14
                }
                "导入与导出" => {
                    shared.borrow_mut().phrases.clear();
                    refresh_and_schedule(&weak, &shared);
                    13
                }
                "交换学习词库" => {
                    {
                        let mut state = shared.borrow_mut();
                        let Some(sample) = state.sample.as_mut() else {
                            return 0;
                        };
                        if !learning::available() {
                            return 0;
                        }
                        sample.learning.clear_preview();
                        state.status = "选择 TSV 或同名词典的快照，先核对预览。".into();
                    }
                    refresh_and_schedule(&weak, &shared);
                    15
                }
                _ => {
                    {
                        let mut state = shared.borrow_mut();
                        if let Err(error) = edit_selection(&mut state, &id, &action) {
                            state.status = error;
                        }
                    }
                    refresh_and_schedule(&weak, &shared);
                    0
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_resource_install(move || {
            start_job(&weak, &shared, false, |job| {
                let Some(sample) = job.sample.as_mut() else {
                    return;
                };
                let Some(review) = sample.resource_review.take() else {
                    return;
                };
                let kind = review.kind;
                job.status = match apply_maintenance(sample, |sample| review.apply(sample)) {
                    Ok(config_changed) => {
                        job.saved_by_job = config_changed;
                        match kind {
                            ReviewKind::Install => "配方文件已安装 · 可在已安装页启用",
                            ReviewKind::Remove => "方案资源已移除",
                            ReviewKind::Restore => "上次移除的方案资源已恢复 · 生效待确认",
                            ReviewKind::Dictionary => "已保存词典操作 · 生效待确认",
                        }
                        .into()
                    }
                    Err(error) => error,
                };
                job.deploy_issue = Some("自动部署已暂停 · 请核对资源操作结果");
                job.history.push(job.status.clone());
            });
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_resource_close(move || {
            {
                let mut state = shared.borrow_mut();
                if let Some(cancel) = state.resource_cancel.take() {
                    cancel.store(true, Ordering::Release);
                }
                if let Some(sample) = state.sample.as_mut() {
                    sample.resource_review = None;
                    sample.learning.clear_preview();
                }
                state.phrases.clear();
                state.selected_dictionary = None;
                state.extension_review = None;
            }
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_phrase_preview(move |path, text, code, third| {
            let mut state = shared.borrow_mut();
            let result = preview_phrase(
                &mut state,
                Some(Path::new(path.as_str())),
                text,
                code,
                third,
            );
            if let Err(error) = result {
                state.phrases.status = error;
            }
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_phrase_saved(move |text, code, third| {
            let mut state = shared.borrow_mut();
            if let Err(error) = preview_phrase(&mut state, None, text, code, third) {
                state.phrases.status = error;
            }
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_phrase_export(move |path| {
            let mut state = shared.borrow_mut();
            let destination = Path::new(path.as_str());
            let target = state.sample.as_ref().map(|sample| sample.store.root());
            let result = check_export_location(destination, target)
                .and_then(|()| state.phrases.export_file(destination));
            state.phrases.status = match result {
                Ok(()) => "已导出短语文本".into(),
                Err(error) => error,
            };
            drop(state);
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_phrase_apply(move || {
            let change = {
                let mut state = shared.borrow_mut();
                match state.phrases.planned_change() {
                    Ok(change) => {
                        state.phrases.clear();
                        change
                    }
                    Err(error) => {
                        state.phrases.status = error;
                        drop(state);
                        refresh_and_schedule(&weak, &shared);
                        return;
                    }
                }
            };
            start_job(&weak, &shared, false, |job| {
                let Some(sample) = job.sample.as_mut() else {
                    return;
                };
                job.status = match apply_maintenance(sample, |sample| apply_phrase(sample, change))
                {
                    Ok(()) => "短语文件已保存 · 生效待确认".into(),
                    Err(error) => error,
                };
                job.deploy_issue = Some("自动部署已暂停 · 请核对短语操作结果");
                job.history.push(job.status.clone());
            });
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_dictionary_resource_preview(move |path, mount| {
            {
                let mut state = shared.borrow_mut();
                let Some(sample) = state.sample.as_mut() else {
                    return;
                };
                match prepare_dictionary(sample, Path::new(path.as_str()), mount) {
                    Ok(review) => {
                        sample.resource_review = Some(review);
                        state.status = "词典计划已就绪".into();
                    }
                    Err(error) => {
                        sample.resource_review = None;
                        state.status = error;
                    }
                }
            }
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_dictionary_resource_export(move |path| {
            {
                let mut state = shared.borrow_mut();
                let result = state
                    .sample
                    .as_ref()
                    .zip(state.selected_dictionary.as_deref())
                    .ok_or_else(|| "请先选择静态词典".into())
                    .and_then(|(sample, file)| {
                        export_dictionary(sample, file, Path::new(path.as_str()))
                    });
                state.status = match result {
                    Ok(()) => "已原样导出词典源码".into(),
                    Err(error) => error,
                };
            }
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_dictionary_resource_clear(move || {
            {
                let mut state = shared.borrow_mut();
                if let Some(sample) = state.sample.as_mut() {
                    sample.resource_review = None;
                }
                state.status = "请按新路径或挂载范围重新预览。".into();
            }
            refresh_and_schedule(&weak, &shared);
        });
    }
    {
        let weak = window.as_weak();
        window.on_phrase_clear(move || {
            shared.borrow_mut().phrases.clear();
            refresh_and_schedule(&weak, &shared);
        });
    }

    fn preview_phrase(
        state: &mut Workbench,
        path: Option<&Path>,
        text: i32,
        code: i32,
        third: i32,
    ) -> Result<(), String> {
        state.phrases.clear();
        let sample = state.sample.as_ref().ok_or("请先验证目标目录")?;
        if state.busy || sample.recovery_blocked {
            return Err("请先处理当前资源任务".into());
        }
        let mapping = phrases::mapping(text, code, third)?;
        if let Some(path) = path {
            state
                .phrases
                .preview_import(path, sample.store.root(), mapping)
        } else {
            state.phrases.preview_saved(sample.store.root(), mapping)
        }
    }
}

fn apply_maintenance<T>(
    sample: &mut Sample,
    run: impl FnOnce(&mut Sample) -> Result<T, String>,
) -> Result<T, String> {
    if sample.recovery_blocked {
        return Err("请先恢复上一项资源事务".into());
    }
    let token = sample
        .deployments
        .pause_for_maintenance(&sample.target)
        .map_err(|error| error.to_string())?;
    let result = run(sample);
    if result.is_ok() {
        sample
            .deployments
            .invalidate_after_resource_edit(token)
            .map_err(|error| error.to_string())?;
    } else {
        sample
            .deployments
            .cancel_maintenance(token)
            .map_err(|error| error.to_string())?;
    }
    result
}

#[cfg(test)]
#[test]
fn isolated_recipe_dictionary_and_scheme_lifecycle() {
    let Some(directory) = std::env::var_os("RIME_GUI_TEST_REVIEWED_DIR") else {
        return;
    };
    if sample_compiler().is_err() {
        return;
    }
    let mut state = Workbench::new(None, true).unwrap();
    let sample = state.sample.as_mut().unwrap();
    let staged = recipe_staging::prepare_reviewed_sources(
        "luna-pinyin",
        Path::new(&directory),
        sample.store.root(),
        resource_plan::digest,
    )
    .unwrap();
    let plan = resource_plan::recipe_install(&sample.store, &sample.target.schema, staged)
        .unwrap()
        .with_config(capture_config(sample).unwrap())
        .unwrap();
    assert!(!sample.store.root().join("luna_pinyin.schema.yaml").exists());
    Review {
        plan,
        schema: "luna_pinyin".into(),
        kind: ReviewKind::Install,
        details: Vec::new(),
    }
    .apply(sample)
    .unwrap();
    assert!(
        sample
            .store
            .root()
            .join("luna_pinyin.schema.yaml")
            .is_file()
    );
    assert_eq!(
        scheme_selection::configured_ids(&selection(sample).unwrap()).unwrap(),
        ["synthetic"]
    );

    edit_selection(&mut state, "luna_pinyin", "启用").unwrap();
    edit_selection(&mut state, "luna_pinyin", "上移").unwrap();
    assert_eq!(state.draft_count(), 1);
    state.deploy(1);
    assert!(state.status.contains("已保存"), "{}", state.status);
    assert!(prepare_removal(state.sample.as_ref().unwrap(), "luna-pinyin").is_err());
    edit_selection(&mut state, "luna_pinyin", "停用").unwrap();
    state.deploy(1);
    assert!(state.status.contains("已保存"), "{}", state.status);

    let sample = state.sample.as_mut().unwrap();
    let exchange = tempfile::tempdir().unwrap();
    let source = exchange.path().join("test-dict.yaml");
    let original = "---\nname: fixture_dict\nversion: '1'\nsort: original\n...\n词条\tci tiao\n";
    fs::write(&source, original).unwrap();
    let review = prepare_dictionary(sample, &source, true).unwrap();
    assert!(!sample.store.root().join("fixture_dict.dict.yaml").exists());
    assert!(apply_maintenance(sample, |sample| review.apply(sample)).unwrap());
    state.deploy(0);
    assert!(state.status.contains("生效待确认"), "{}", state.status);
    let sample = state.sample.as_mut().unwrap();
    let exported = exchange.path().join("exported.dict.yaml");
    export_dictionary(sample, "fixture_dict.dict.yaml", &exported).unwrap();
    assert_eq!(fs::read_to_string(exported).unwrap(), original);
    assert_eq!(
        dictionary_ids(sample).find(|id| *id == "fixture_dict"),
        Some("fixture_dict")
    );

    let before_removal = sample.store.resource_manifest().unwrap().unwrap();
    let before_schema = fs::read(sample.store.root().join("luna_pinyin.schema.yaml")).unwrap();
    let preview = prepare_removal(sample, "luna-pinyin").unwrap();
    assert!(preview.preview().contains("移除 luna_pinyin.schema.yaml"));
    preview.apply(sample).unwrap();
    assert!(!sample.store.root().join("luna_pinyin.schema.yaml").exists());
    assert!(!sample.store.root().join("stroke.schema.yaml").exists());
    assert!(sample.store.root().join("default.yaml").exists());
    assert!(sample.store.root().join("essay.txt").exists());
    assert!(sample.store.root().join("fixture_dict.dict.yaml").exists());
    let restore = prepare_restore(sample).unwrap();
    assert!(restore.preview().contains("恢复 luna_pinyin.schema.yaml"));
    assert!(!sample.store.root().join("luna_pinyin.schema.yaml").exists());
    restore.apply(sample).unwrap();
    assert_eq!(
        fs::read(sample.store.root().join("luna_pinyin.schema.yaml")).unwrap(),
        before_schema
    );
    assert_eq!(
        sample.store.resource_manifest().unwrap().unwrap(),
        before_removal
    );
    assert!(prepare_restore(sample).is_err());
}
