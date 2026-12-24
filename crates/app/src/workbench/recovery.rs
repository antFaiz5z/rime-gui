//! 隔离管理目标的配置版本、迁移包与恢复预览。

use super::{Sample, names};
use rime_gui_core::{
    config::{ChangePlan, RestorePreview, prepare_restore},
    config_store::{Snapshot, SnapshotVersion},
    deployment::Maintenance,
};
use std::collections::BTreeSet;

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
        });
        Ok(())
    }
}

fn content(source: Option<&[u8]>) -> std::borrow::Cow<'_, str> {
    source.map_or_else(|| "（文件不存在）".into(), String::from_utf8_lossy)
}
