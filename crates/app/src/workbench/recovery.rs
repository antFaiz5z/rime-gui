//! 隔离管理目标的配置版本、迁移包与恢复预览。

use super::{Sample, names};
use rime_gui_core::{
    config::{ChangePlan, RestorePreview, prepare_restore},
    config_store::{Snapshot, SnapshotVersion},
    deployment::Maintenance,
    migration::{export_overlays, prepare_import},
};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

#[derive(Default)]
pub(super) struct Dialog {
    pub versions: Vec<SnapshotVersion>,
    pub selection: Option<usize>,
    pub review: Option<Review>,
    pub status: String,
}

pub(super) struct Review {
    pub text: String,
    pub maintenance: Maintenance,
    pub plan: Option<ChangePlan>,
    pub importing: bool,
}

/// 使用排他创建避免覆盖已有文件，配置包只包含已保存覆盖。
pub(super) fn export_package(
    sample: &Sample,
    path: &Path,
    revision: Option<&str>,
) -> Result<Vec<String>, String> {
    if !path.is_absolute() {
        return Err("请选择配置包的完整文件路径".into());
    }
    let snapshot = match revision {
        Some(id) => sample.store.load_snapshot(id),
        None => sample.store.read(&names()),
    }
    .map_err(|error| error.to_string())?;
    let package =
        export_overlays(&snapshot, sample.target.frontend).map_err(|error| error.to_string())?;
    if revision.is_none()
        && sample
            .store
            .read(&names())
            .map_err(|error| error.to_string())?
            .files
            != snapshot.files
    {
        return Err("配置在导出期间已变化，请重新导出".into());
    }
    write_new_package(path, &package.bytes)?;
    Ok(package.omitted)
}

pub(super) fn write_new_package(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "无法创建配置包，请选择尚不存在的文件名")?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err("配置包写入失败，请核对可用空间".into());
    }
    Ok(())
}

pub(super) fn read_package(path: &Path) -> Result<Vec<u8>, String> {
    if !path.is_absolute() {
        return Err("请选择配置包的完整文件路径".into());
    }
    const LIMIT: u64 = 8 * 1024 * 1024;
    let metadata = fs::metadata(path).map_err(|_| "无法打开配置包")?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err("配置包需要是 8 MiB 以内的普通文件".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| "无法打开配置包")?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取配置包")?;
    if bytes.len() as u64 > LIMIT {
        return Err("配置包超过大小限制".into());
    }
    Ok(bytes)
}

pub(super) fn backup(sample: &Sample) -> Result<Snapshot, String> {
    sample
        .store
        .snapshot(&names(), "manual")
        .map_err(|error| error.to_string())
}

/// None 指定固定初始版本。冲突由预览返回，确认前不接受任何覆盖。
fn preview_restore(sample: &Sample, revision: Option<&str>) -> Result<RestorePreview, String> {
    prepare_restore(
        &sample.store,
        sample.target.clone(),
        &names(),
        revision,
        &BTreeSet::new(),
    )
    .map_err(|error| error.to_string())
}

impl Dialog {
    pub fn import_package(
        &mut self,
        sample: &mut Sample,
        path: &Path,
        replace_conflicts: bool,
    ) -> Result<(), String> {
        let bytes = read_package(path)?;
        self.close_review(sample)?;
        let maintenance = sample
            .deployments
            .pause_for_maintenance(&sample.target)
            .map_err(|error| error.to_string())?;
        let proposal = match prepare_import(
            &sample.store,
            sample.target.clone(),
            &names(),
            &bytes,
            &names().into_iter().collect(),
            &BTreeSet::new(),
        ) {
            Ok(proposal) => proposal,
            Err(error) => {
                sample
                    .deployments
                    .cancel_maintenance(maintenance)
                    .map_err(|error| error.to_string())?;
                return Err(error.to_string());
            }
        };
        let proposal = if replace_conflicts {
            let accepted = proposal
                .conflicts
                .iter()
                .map(|conflict| conflict.location.clone())
                .collect();
            match prepare_import(
                &sample.store,
                sample.target.clone(),
                &names(),
                &bytes,
                &names().into_iter().collect(),
                &accepted,
            ) {
                Ok(replaced) => replaced,
                Err(error) => {
                    sample
                        .deployments
                        .cancel_maintenance(maintenance)
                        .map_err(|error| error.to_string())?;
                    return Err(error.to_string());
                }
            }
        } else {
            proposal
        };
        let mut changes = vec!["配置包仅包含配置覆盖，所需方案与资源需已安装。".into()];
        if replace_conflicts {
            changes.push("已选择使用包内值替换冲突项，请核对下列差异。".into());
        }
        let changed = proposal.plan.preview().count() > 0;
        for change in proposal.plan.preview() {
            changes.push(format!(
                "{}\n当前配置\n{}\n导入后\n{}",
                change.file,
                content(change.before.as_deref()),
                content(change.after.as_deref())
            ));
        }
        for conflict in &proposal.conflicts {
            changes.push(format!(
                "保留本地冲突项 · {} / {}\n本地 {:?}\n导入 {:?}",
                conflict.location.file, conflict.location.key, conflict.saved, conflict.incoming
            ));
        }
        if !proposal.incompatible_files.is_empty() {
            changes.push(format!(
                "前端不适用项已跳过 · {}",
                proposal.incompatible_files.join("、")
            ));
        }
        if !changed {
            changes.push("没有可导入的文件差异".into());
        }
        self.review = Some(Review {
            text: changes.join("\n\n"),
            maintenance,
            plan: changed.then_some(proposal.plan),
            importing: true,
        });
        Ok(())
    }
    pub fn close_review(&mut self, sample: &mut Sample) -> Result<(), String> {
        if let Some(review) = self.review.take() {
            sample
                .deployments
                .cancel_maintenance(review.maintenance)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub fn refresh(&mut self, sample: &mut Sample) -> Result<(), String> {
        self.close_review(sample)?;
        self.selection = None;
        self.versions.clear();
        self.versions = sample.store.versions().map_err(|error| error.to_string())?;
        self.selection = self.versions.iter().position(|version| version.initial);
        Ok(())
    }

    pub fn review(&mut self, sample: &mut Sample) -> Result<(), String> {
        let version = self
            .selection
            .and_then(|selected| self.versions.get(selected))
            .ok_or("请选择已存在的版本")?;
        let revision = (!version.initial).then(|| version.id.clone());
        self.close_review(sample)?;
        let maintenance = sample
            .deployments
            .pause_for_maintenance(&sample.target)
            .map_err(|error| error.to_string())?;
        let proposal = match preview_restore(sample, revision.as_deref()) {
            Ok(proposal) => proposal,
            Err(error) => {
                sample
                    .deployments
                    .cancel_maintenance(maintenance)
                    .map_err(|error| error.to_string())?;
                return Err(error);
            }
        };
        let mut changes = Vec::new();
        for change in proposal.plan.preview() {
            changes.push(format!(
                "{}\n当前配置\n{}\n恢复后\n{}",
                change.file,
                content(change.before.as_deref()),
                content(change.after.as_deref()),
            ));
        }
        let valid = !changes.is_empty() && proposal.conflicts.is_empty();
        if changes.is_empty() {
            changes.push("没有可恢复的文件差异".into());
        }
        if !proposal.conflicts.is_empty() {
            changes.push(format!(
                "外部修改需处理 · {}",
                proposal.conflicts.join("、")
            ));
        }
        if !proposal.outside_scope.is_empty() {
            changes.push(format!(
                "范围外文件保留 · {}",
                proposal.outside_scope.join("、")
            ));
        }
        self.review = Some(Review {
            text: changes.join("\n\n"),
            maintenance,
            plan: valid.then_some(proposal.plan),
            importing: false,
        });
        Ok(())
    }
}

fn content(source: Option<&[u8]>) -> std::borrow::Cow<'_, str> {
    source.map_or_else(|| "（文件不存在）".into(), String::from_utf8_lossy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workbench::Workbench;

    #[test]
    fn package_export_excludes_drafts_and_refuses_existing_destination() {
        let mut state = Workbench::new(None, true).unwrap();
        state.edit(
            "menu/page_size",
            rime_gui_core::config_yaml::ConfigValue::Integer(7),
        );
        let sample = state.sample.as_ref().unwrap();
        let destination = sample._fixture.path().join("settings.rime-config.json");
        export_package(sample, &destination, None).unwrap();
        let bytes = std::fs::read(&destination).unwrap();
        let package = String::from_utf8(bytes.clone()).unwrap();
        assert!(package.contains("page_size"));
        assert!(!package.contains("synthetic.custom.yaml"));
        assert!(export_package(sample, &destination, None).is_err());
        assert_eq!(std::fs::read(destination).unwrap(), bytes);
        assert_eq!(state.draft_count(), 1);
    }

    #[test]
    fn import_previews_explicit_conflict_policy_without_writing() {
        let mut state = Workbench::new(None, true).unwrap();
        let sample = state.sample.as_mut().unwrap();
        let path = sample._fixture.path().join("settings.rime-config.json");
        export_package(sample, &path, None).unwrap();
        let local = sample.store.root().join("default.custom.yaml");
        let changed = b"patch:\n  menu/page_size: 8\n  schema_list:\n    - schema: synthetic\n  custom/unknown: 'keep'\n";
        std::fs::write(&local, changed).unwrap();
        let mut dialog = Dialog::default();
        dialog.import_package(sample, &path, false).unwrap();
        assert!(dialog.review.as_ref().unwrap().importing);
        assert!(dialog.review.as_ref().unwrap().plan.is_none());
        assert!(
            dialog
                .review
                .as_ref()
                .unwrap()
                .text
                .contains("保留本地冲突项")
        );
        dialog.close_review(sample).unwrap();
        dialog.import_package(sample, &path, true).unwrap();
        let review = dialog.review.as_ref().unwrap();
        let plan = review.plan.as_ref().unwrap();
        let after = plan.preview().next().unwrap().after.unwrap();
        let after = String::from_utf8(after).unwrap();
        assert!(after.contains("page_size: 5"));
        assert!(after.contains("custom/unknown: 'keep'"));
        assert_eq!(std::fs::read(local).unwrap(), changed);
        dialog.close_review(sample).unwrap();
        std::fs::write(&path, b"invalid package").unwrap();
        assert!(dialog.import_package(sample, &path, false).is_err());
        let token = sample
            .deployments
            .pause_for_maintenance(&sample.target)
            .unwrap();
        sample.deployments.cancel_maintenance(token).unwrap();
    }
}
