//! 按目标和修订追踪保存、部署请求与已验证配置。

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use crate::{
    config::{ConfigError, ConfigTarget, ValidatedPlan},
    config_store::{Snapshot, Store},
};

#[derive(Clone, Debug)]
pub struct ConfirmedConfig {
    target: ConfigTarget,
    yaml: String,
}
impl ConfirmedConfig {
    pub fn target(&self) -> &ConfigTarget {
        &self.target
    }
    pub fn yaml(&self) -> &str {
        &self.yaml
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeploymentStatus {
    Saved,
    Requested,
    Confirmed,
    Failed,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeploymentTicket {
    pub target: ConfigTarget,
    pub revision: u64,
    request: u64,
}

/// Confirmed 必须来自目标前端本次任务的实际产物，适配器应先核实完成证据。
pub enum DeploymentResult {
    Accepted,
    Confirmed { observed_yaml: String },
    Failed,
    Unknown,
}

pub trait DeploymentAdapter {
    fn request(&mut self, ticket: &DeploymentTicket) -> DeploymentResult;
}

#[derive(Debug)]
pub enum DeploymentError {
    Config(ConfigError),
    NoSavedConfiguration,
    Paused,
    StaleMaintenance,
    Busy,
    Conflict,
}
impl fmt::Display for DeploymentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(e) => write!(f, "{e}"),
            Self::NoSavedConfiguration => f.write_str("尚无可部署的已保存配置"),
            Self::Paused => f.write_str("目录维护期间暂停部署"),
            Self::Busy => f.write_str("同一目录已有未完成的部署"),
            Self::Conflict => f.write_str("已保存配置在部署前发生变化"),
            Self::StaleMaintenance => f.write_str("维护操作已结束或已被替代"),
        }
    }
}
impl std::error::Error for DeploymentError {}
impl From<ConfigError> for DeploymentError {
    fn from(value: ConfigError) -> Self {
        Self::Config(value)
    }
}

struct Saved {
    expected_files: BTreeMap<String, Option<Vec<u8>>>,
    revision: u64,
    expected_yaml: String,
    status: DeploymentStatus,
    pending: Option<DeploymentTicket>,
}
#[derive(Debug)]
pub struct Maintenance {
    initial_revision: Option<u64>,
    target: ConfigTarget,
    generation: u64,
}

#[derive(Default)]
pub struct DeploymentBook {
    saved: BTreeMap<ConfigTarget, Saved>,
    confirmed: BTreeMap<ConfigTarget, ConfirmedConfig>,
    generations: BTreeMap<std::path::PathBuf, u64>,
    paused: BTreeMap<std::path::PathBuf, u64>,
    sequence: u64,
    suspended: BTreeSet<std::path::PathBuf>,
}

impl DeploymentBook {
    pub fn status(&self, target: &ConfigTarget) -> Option<DeploymentStatus> {
        self.saved.get(target).map(|s| s.status)
    }
    pub fn confirmed(&self, target: &ConfigTarget) -> Option<&ConfirmedConfig> {
        self.confirmed.get(target)
    }
    pub fn draft_generation(&self, target: &ConfigTarget) -> u64 {
        *self.generations.get(target.directory()).unwrap_or(&0)
    }
    pub fn automatic_allowed(&self, target: &ConfigTarget, generation: u64) -> bool {
        !self.paused.contains_key(target.directory())
            && !self.suspended.contains(target.directory())
            && self.draft_generation(target) == generation
            && !matches!(
                self.status(target),
                Some(
                    DeploymentStatus::Failed
                        | DeploymentStatus::Unknown
                        | DeploymentStatus::Requested
                )
            )
    }

    fn idle(&self, target: &ConfigTarget) -> Result<(), DeploymentError> {
        if self
            .saved
            .iter()
            .any(|(t, s)| t.directory() == target.directory() && s.pending.is_some())
        {
            return Err(DeploymentError::Busy);
        }
        Ok(())
    }

    pub fn apply(
        &mut self,
        store: &Store,
        plan: ValidatedPlan,
    ) -> Result<Option<Snapshot>, DeploymentError> {
        if self.paused.contains_key(plan.target().directory()) {
            return Err(DeploymentError::Paused);
        }
        self.apply_validated(store, plan)
    }

    fn apply_validated(
        &mut self,
        store: &Store,
        plan: ValidatedPlan,
    ) -> Result<Option<Snapshot>, DeploymentError> {
        let target = plan.target().clone();
        self.idle(&target)?;
        let yaml = plan.preview().compiled_yaml.clone();
        let files = plan.expected_files().clone();
        let snapshot = match plan.apply(store) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.suspended.insert(target.directory().to_path_buf());
                return Err(error.into());
            }
        };
        if snapshot.is_some() || !self.saved.contains_key(&target) {
            self.record_saved(target, yaml, files);
        }
        Ok(snapshot)
    }

    fn record_saved(
        &mut self,
        target: ConfigTarget,
        yaml: String,
        expected_files: BTreeMap<String, Option<Vec<u8>>>,
    ) {
        self.sequence += 1;
        self.saved.insert(
            target,
            Saved {
                revision: self.sequence,
                expected_yaml: yaml,
                expected_files,
                status: DeploymentStatus::Saved,
                pending: None,
            },
        );
    }

    pub fn request_saved(
        &mut self,
        store: &Store,
        target: &ConfigTarget,
        adapter: &mut impl DeploymentAdapter,
    ) -> Result<DeploymentTicket, DeploymentError> {
        if store.root() != target.directory() {
            return Err(DeploymentError::Config(ConfigError::InvalidTarget));
        }
        if self.paused.contains_key(target.directory()) {
            return Err(DeploymentError::Paused);
        }
        self.idle(target)?;
        let saved = self
            .saved
            .get_mut(target)
            .ok_or(DeploymentError::NoSavedConfiguration)?;
        let names = saved.expected_files.keys().cloned().collect::<Vec<_>>();
        let current = match store.read(&names) {
            Ok(current) => current,
            Err(error) => {
                saved.status = DeploymentStatus::Unknown;
                self.suspended.insert(target.directory().to_path_buf());
                return Err(DeploymentError::Config(error.into()));
            }
        };
        if current.files != saved.expected_files {
            saved.status = DeploymentStatus::Unknown;
            self.suspended.insert(target.directory().to_path_buf());
            return Err(DeploymentError::Conflict);
        }
        self.sequence += 1;
        let ticket = DeploymentTicket {
            target: target.clone(),
            revision: saved.revision,
            request: self.sequence,
        };
        saved.status = DeploymentStatus::Requested;
        saved.pending = Some(ticket.clone());
        let outcome = adapter.request(&ticket);
        self.complete(&ticket, outcome);
        Ok(ticket)
    }

    pub fn apply_and_deploy(
        &mut self,
        store: &Store,
        plan: ValidatedPlan,
        adapter: &mut impl DeploymentAdapter,
    ) -> Result<DeploymentTicket, DeploymentError> {
        let target = plan.target().clone();
        self.apply(store, plan)?;
        self.request_saved(store, &target, adapter)
    }

    /// 过期任务不能更新其他修订。返回 false 说明本次结果已被忽略。
    pub fn complete(&mut self, ticket: &DeploymentTicket, result: DeploymentResult) -> bool {
        let Some(saved) = self.saved.get_mut(&ticket.target) else {
            return false;
        };
        if saved.pending.as_ref() != Some(ticket) || saved.revision != ticket.revision {
            return false;
        }
        match result {
            DeploymentResult::Accepted => {
                saved.status = DeploymentStatus::Requested;
                return true;
            }
            DeploymentResult::Confirmed { observed_yaml }
                if observed_yaml == saved.expected_yaml =>
            {
                saved.status = DeploymentStatus::Confirmed;
                self.suspended.remove(ticket.target.directory());
                self.confirmed.insert(
                    ticket.target.clone(),
                    ConfirmedConfig {
                        target: ticket.target.clone(),
                        yaml: observed_yaml,
                    },
                );
            }
            DeploymentResult::Failed => saved.status = DeploymentStatus::Failed,
            DeploymentResult::Unknown | DeploymentResult::Confirmed { .. } => {
                saved.status = DeploymentStatus::Unknown
            }
        }
        if matches!(
            saved.status,
            DeploymentStatus::Failed | DeploymentStatus::Unknown
        ) {
            self.suspended
                .insert(ticket.target.directory().to_path_buf());
        }
        saved.pending = None;
        true
    }

    /// 维护等待原生任务结束后开始，并废弃旧调度代次。
    pub fn pause_for_maintenance(
        &mut self,
        target: &ConfigTarget,
    ) -> Result<Maintenance, DeploymentError> {
        if self.paused.contains_key(target.directory()) {
            return Err(DeploymentError::Paused);
        }
        self.idle(target)?;
        let initial_revision = self.saved.get(target).map(|s| s.revision);
        let generation = self
            .generations
            .entry(target.directory().to_path_buf())
            .or_default();
        *generation += 1;
        self.paused
            .insert(target.directory().to_path_buf(), *generation);
        Ok(Maintenance {
            target: target.clone(),
            generation: *generation,
            initial_revision,
        })
    }
    fn check_maintenance(&self, token: &Maintenance) -> Result<(), DeploymentError> {
        if self.paused.get(token.target.directory()) != Some(&token.generation) {
            return Err(DeploymentError::StaleMaintenance);
        }
        Ok(())
    }
    pub fn apply_maintenance(
        &mut self,
        token: &Maintenance,
        store: &Store,
        plan: ValidatedPlan,
    ) -> Result<Option<Snapshot>, DeploymentError> {
        self.check_maintenance(token)?;
        if plan.target() != &token.target {
            return Err(DeploymentError::Config(ConfigError::InvalidTarget));
        }
        self.apply_validated(store, plan)
    }
    pub fn finish_maintenance(
        &mut self,
        store: &Store,
        token: Maintenance,
        deploy: bool,
        adapter: &mut impl DeploymentAdapter,
    ) -> Result<Option<DeploymentTicket>, DeploymentError> {
        self.check_maintenance(&token)?;
        let changed = self.saved.get(&token.target).map(|s| s.revision) != token.initial_revision;
        self.release_maintenance(&token);
        if deploy && changed {
            self.request_saved(store, &token.target, adapter).map(Some)
        } else {
            Ok(None)
        }
    }
    /// 取消尚未执行的维护。已经应用更改的维护必须显式结束或恢复。
    pub fn cancel_maintenance(&mut self, token: Maintenance) -> Result<(), DeploymentError> {
        self.check_maintenance(&token)?;
        if self.saved.get(&token.target).map(|s| s.revision) != token.initial_revision {
            return Err(DeploymentError::Conflict);
        }
        self.release_maintenance(&token);
        Ok(())
    }
    /// 资源有变更时，旧的编译证据和部署请求不能用于新资源版本。
    pub fn invalidate_after_resource_edit(
        &mut self,
        token: Maintenance,
    ) -> Result<(), DeploymentError> {
        self.check_maintenance(&token)?;
        let directory = token.target.directory();
        self.saved
            .retain(|target, _| target.directory() != directory);
        self.confirmed
            .retain(|target, _| target.directory() != directory);
        self.suspended.insert(directory.to_path_buf());
        self.release_maintenance(&token);
        Ok(())
    }
    fn release_maintenance(&mut self, token: &Maintenance) {
        self.paused.remove(token.target.directory());
        *self
            .generations
            .entry(token.target.directory().to_path_buf())
            .or_default() += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Frontend;
    fn target() -> (tempfile::TempDir, Store, ConfigTarget) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("user")).unwrap();
        let store = Store::open(dir.path().join("user"), dir.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "synthetic", "test").unwrap();
        (dir, store, target)
    }
    struct Fake {
        calls: usize,
    }
    impl DeploymentAdapter for Fake {
        fn request(&mut self, _: &DeploymentTicket) -> DeploymentResult {
            self.calls += 1;
            DeploymentResult::Accepted
        }
    }
    #[test]
    fn accepted_request_does_not_confirm_and_stale_results_are_ignored() {
        let (_dir, store, target) = target();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        book.record_saved(
            target.clone(),
            "menu: {page_size: 5}".into(),
            BTreeMap::new(),
        );
        let old = book.request_saved(&store, &target, &mut adapter).unwrap();
        assert_eq!(book.status(&target), Some(DeploymentStatus::Requested));
        assert!(book.confirmed(&target).is_none());
        book.complete(&old, DeploymentResult::Unknown);
        book.record_saved(
            target.clone(),
            "menu: {page_size: 7}".into(),
            BTreeMap::new(),
        );
        assert!(!book.complete(
            &old,
            DeploymentResult::Confirmed {
                observed_yaml: "menu: {page_size: 5}".into()
            }
        ));
        let current = book.request_saved(&store, &target, &mut adapter).unwrap();
        assert!(book.complete(
            &current,
            DeploymentResult::Confirmed {
                observed_yaml: "menu: {page_size: 7}".into()
            }
        ));
        assert_eq!(
            book.confirmed(&target).unwrap().yaml(),
            "menu: {page_size: 7}"
        );
    }
    #[test]
    fn mismatch_timeout_and_failure_pause_automatic_deployment() {
        let (_dir, store, target) = target();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        book.record_saved(target.clone(), "x: 1".into(), BTreeMap::new());
        for result in [
            DeploymentResult::Confirmed {
                observed_yaml: "x: 2".into(),
            },
            DeploymentResult::Unknown,
            DeploymentResult::Failed,
        ] {
            let ticket = book.request_saved(&store, &target, &mut adapter).unwrap();
            book.complete(&ticket, result);
            assert!(!book.automatic_allowed(&target, 0));
            assert!(book.confirmed(&target).is_none());
        }
    }
    #[test]
    fn maintenance_invalidates_old_drafts_and_deploys_once() {
        let (_dir, store, target) = target();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        book.record_saved(target.clone(), "x: 1".into(), BTreeMap::new());
        let old_generation = book.draft_generation(&target);
        let ticket = book.request_saved(&store, &target, &mut adapter).unwrap();
        assert!(matches!(
            book.pause_for_maintenance(&target),
            Err(DeploymentError::Busy)
        ));
        book.complete(&ticket, DeploymentResult::Unknown);
        let token = book.pause_for_maintenance(&target).unwrap();
        assert!(!book.automatic_allowed(&target, old_generation));
        assert!(book.request_saved(&store, &target, &mut adapter).is_err());
        assert!(!book.complete(&ticket, DeploymentResult::Failed));
        book.record_saved(target.clone(), "x: 2".into(), BTreeMap::new());
        book.finish_maintenance(&store, token, true, &mut adapter)
            .unwrap();
        assert_eq!(adapter.calls, 2);
        assert!(!book.automatic_allowed(&target, old_generation));
    }
    #[test]
    fn changed_disk_blocks_dispatch_and_pauses_automatic_work() {
        let (_dir, store, target) = target();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        std::fs::write(store.root().join("default.custom.yaml"), "x: 1").unwrap();
        book.record_saved(
            target.clone(),
            "x: 1".into(),
            BTreeMap::from([("default.custom.yaml".into(), Some(b"x: 1".to_vec()))]),
        );
        std::fs::write(store.root().join("default.custom.yaml"), "x: 2").unwrap();
        assert!(matches!(
            book.request_saved(&store, &target, &mut adapter),
            Err(DeploymentError::Conflict)
        ));
        assert_eq!(adapter.calls, 0);
        assert!(!book.automatic_allowed(&target, 0));
    }
    #[test]
    fn pending_request_blocks_other_targets_sharing_the_directory() {
        let (_dir, store, target) = target();
        let other = ConfigTarget::new(&store, Frontend::Weasel, "synthetic", "second").unwrap();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        book.record_saved(target.clone(), "x: 1".into(), BTreeMap::new());
        book.record_saved(other.clone(), "x: 1".into(), BTreeMap::new());
        book.request_saved(&store, &target, &mut adapter).unwrap();
        assert!(matches!(
            book.request_saved(&store, &other, &mut adapter),
            Err(DeploymentError::Busy)
        ));
        assert!(matches!(
            book.pause_for_maintenance(&other),
            Err(DeploymentError::Busy)
        ));
        assert_eq!(adapter.calls, 1);
    }
    #[test]
    fn unchanged_maintenance_and_cancel_do_not_deploy() {
        let (_dir, store, target) = target();
        let mut book = DeploymentBook::default();
        let mut adapter = Fake { calls: 0 };
        book.record_saved(target.clone(), "x: 1".into(), BTreeMap::new());
        let token = book.pause_for_maintenance(&target).unwrap();
        assert!(
            book.finish_maintenance(&store, token, true, &mut adapter)
                .unwrap()
                .is_none()
        );
        let token = book.pause_for_maintenance(&target).unwrap();
        book.cancel_maintenance(token).unwrap();
        assert_eq!(adapter.calls, 0);
    }
}
