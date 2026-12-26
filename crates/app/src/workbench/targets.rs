//! 本地安装发现和选择。此处只读取安装证据，不写入用户输入法目录。

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use rime_gui_core::{
    config::Frontend,
    frontend_discovery::{self, Target},
    frontend_evidence::{EvidenceKey, EvidenceReport, ProcessEvidence},
};
use slint::{ComponentHandle, SharedString, VecModel};

use super::{Workbench, about::Component, live, refresh_and_schedule};
use crate::{TargetChoiceData, WorkbenchWindow};

#[derive(Default)]
pub(super) struct Picker {
    entries: Vec<Target>,
    selected: Option<String>,
    pub(super) loading: bool,
    generation: u64,
    evidence: Option<EvidenceReport>,
    version_request: u64,
    version_snapshot: Option<VersionSnapshot>,
}

struct VersionSnapshot {
    request: u64,
    generation: u64,
    original: Target,
    current: Option<Target>,
    read_at: String,
}

impl Picker {
    pub(super) fn selected(&self) -> Option<&Target> {
        self.entries
            .iter()
            .find(|target| Some(&target.id) == self.selected.as_ref())
    }

    fn current_snapshot(&self) -> Option<&VersionSnapshot> {
        self.version_snapshot.as_ref().filter(|snapshot| {
            self.version_request == snapshot.request
                && self.generation == snapshot.generation
                && self
                    .selected()
                    .is_some_and(|target| same_instance(target, &snapshot.original))
        })
    }

    pub(super) fn version_target(&self) -> Option<&Target> {
        self.current_snapshot()
            .map_or_else(|| self.selected(), |snapshot| snapshot.current.as_ref())
    }

    pub(super) fn version_read_at(&self) -> &str {
        self.current_snapshot()
            .map_or("安装版本来自发现快照", |snapshot| {
                snapshot.read_at.as_str()
            })
    }

    pub(super) fn version_evidence(&self) -> Option<&EvidenceReport> {
        if self.current_snapshot().is_some() {
            None
        } else {
            self.evidence()
        }
    }

    fn accept_versions(&mut self, snapshot: VersionSnapshot) -> bool {
        if snapshot.request != self.version_request
            || snapshot.generation != self.generation
            || !self
                .selected()
                .is_some_and(|target| same_instance(target, &snapshot.original))
        {
            return false;
        }
        self.version_snapshot = Some(snapshot);
        true
    }

    pub(super) fn entries(&self) -> &[Target] {
        &self.entries
    }

    pub(super) fn has_entries(&self) -> bool {
        !self.entries.is_empty()
    }

    pub(super) fn evidence(&self) -> Option<&EvidenceReport> {
        self.evidence.as_ref()
    }

    pub(super) fn record_probe(&mut self, key: &EvidenceKey, version: &str, running: Option<bool>) {
        let current = self.evidence.as_ref().is_some_and(|report| {
            self.selected()
                .is_some_and(|target| report.matches(target, self.generation))
        });
        if current && let Some(report) = self.evidence.as_mut() {
            if !report.record_helper(key, version) {
                return;
            }
            if let Some(running) = running {
                report.record_process(key, running);
            }
        }
    }

    fn reset_evidence(&mut self) {
        self.evidence = self
            .selected()
            .and_then(|target| EvidenceReport::from_discovery(target, self.generation).ok());
    }

    pub(super) fn clear(&mut self) {
        self.selected = None;
        self.generation = self.generation.wrapping_add(1);
        self.loading = false;
        self.evidence = None;
    }

    fn select(&mut self, index: i32) -> Option<PathBuf> {
        if self.loading {
            return None;
        }
        let entry = self.entries.get(usize::try_from(index).ok()?)?;
        let directory = entry.user_dir.clone();
        self.selected = Some(entry.id.clone());
        self.generation = self.generation.wrapping_add(1);
        self.reset_evidence();
        Some(directory)
    }

    fn apply_scan(
        &mut self,
        generation: u64,
        entries: Vec<Target>,
        requested_directory: Option<&Path>,
    ) {
        if self.generation != generation {
            return;
        }
        let previous_dir = self.selected().map(|target| target.user_dir.clone());
        self.loading = false;
        self.entries = entries;
        if self
            .selected()
            .is_some_and(|target| Some(&target.user_dir) == previous_dir.as_ref())
        {
            self.reset_evidence();
            return;
        }
        self.selected = None;
        if let Some(requested) =
            requested_directory.and_then(|directory| directory.canonicalize().ok())
        {
            let mut candidates = self.entries.iter().filter(|entry| {
                entry
                    .user_dir
                    .canonicalize()
                    .is_ok_and(|directory| directory == requested)
            });
            if let Some(target) = candidates.next()
                && candidates.next().is_none()
            {
                self.selected = Some(target.id.clone());
            }
        }
        self.reset_evidence();
    }
}

pub(super) fn name(frontend: Frontend) -> &'static str {
    match frontend {
        Frontend::Squirrel => "鼠须管",
        Frontend::Weasel => "小狼毫",
        Frontend::Fcitx5 => "Fcitx5-Rime",
        Frontend::IBus => "IBus-Rime",
    }
}

pub(super) fn version(target: &Target) -> String {
    if let Some(version) = &target.product_version {
        version.clone()
    } else if let Some(build) = &target.build_version {
        format!("构建版 {build}")
    } else {
        "安装版本待确认".into()
    }
}

pub(super) fn fill_about(
    target: &Target,
    evidence: Option<&EvidenceReport>,
    rows: &mut Vec<Component>,
) {
    let id = match target.frontend {
        Frontend::Squirrel => 1,
        Frontend::Weasel => 2,
        Frontend::Fcitx5 => 3,
        Frontend::IBus => 4,
    };
    if let Some(row) = rows.iter_mut().find(|row| row.project == id) {
        row.version = evidence
            .and_then(|report| {
                report.installed_version.clone().or_else(|| {
                    report
                        .build_version
                        .as_ref()
                        .map(|build| format!("构建版 {build}"))
                })
            })
            .unwrap_or_else(|| version(target));
        let process = match evidence.map(|report| report.process) {
            Some(ProcessEvidence::MatchingImage) => " · 已发现唯一匹配的运行映像",
            Some(ProcessEvidence::Absent) => " · 未发现唯一匹配的运行映像",
            _ => "",
        };
        row.evidence = format!("{}{process} · 运行态待确认", target.evidence);
    }
    if let Some(version) = evidence
        .and_then(|report| report.compiled_engine_version.as_ref())
        .or(target.compiled_engine_version.as_ref())
    {
        rows.push(Component {
            name: "现存编译记录中的 librime".into(),
            version: version.clone(),
            evidence: "目标目录的编译产物 · 当前运行版本待确认".into(),
            project: 5,
        });
    }
    if let Some(version) = evidence.and_then(|report| report.helper_engine_version.as_ref()) {
        rows.push(Component {
            name: "鼠须管配套试编译引擎".into(),
            version: version.clone(),
            evidence: "隔离编译产物 · 运行态待确认".into(),
            project: 5,
        });
    }
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    let picker = &state.targets;
    let rows = picker
        .entries
        .iter()
        .map(|entry| TargetChoiceData {
            title: format!("{} · {}", name(entry.frontend), version(entry)).into(),
            directory: entry.user_dir.to_string_lossy().into_owned().into(),
            evidence: format!(
                "{} · {} · 运行态待确认\n安装位置 {}",
                entry.evidence,
                if entry.tool.is_some() {
                    "已找到配套工具"
                } else {
                    "配套工具待核对"
                },
                entry.installation.display(),
            )
            .into(),
        })
        .collect::<Vec<_>>();
    window.set_target_choices(Rc::new(VecModel::from(rows)).into());
    window.set_target_selected_index(
        picker
            .entries
            .iter()
            .position(|entry| Some(&entry.id) == picker.selected.as_ref())
            .map_or(-1, |index| index as i32),
    );
    window.set_target_scanning(picker.loading);
    window.set_target_scan_status(SharedString::from(
        if state.live.busy || state.platform_deployment.busy() {
            "配置任务进行中，请等待完成。"
        } else if state.live.draft_count() > 0 {
            "请先应用或撤销当前目标的草稿。"
        } else {
            match (picker.loading, picker.entries.is_empty()) {
                (true, _) | (false, true) => "",
                (false, false) => "选择要管理的安装实例。当前可查看安装与目录证据。",
            }
        },
    ));
}

pub(super) fn bind(window: &WorkbenchWindow, shared: Rc<RefCell<Workbench>>) {
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_target_refresh(move || refresh(&weak, &shared));
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_target_select(move |index| {
            {
                let mut state = shared.borrow_mut();
                if state.sample_mode()
                    || state.live.busy
                    || state.platform_deployment.busy()
                    || state.live.draft_count() > 0
                {
                    return false;
                }
                let Some(directory) = state.targets.select(index) else {
                    return false;
                };
                state.directory = Some(directory);
                state.live = live::Live::default();
                state.platform_deployment.clear();
                state.recovery = Default::default();
                state.status = "已选择安装实例 · 配置与部署能力待核对".into();
            }
            refresh_and_schedule(&weak, &shared);
            live::load_selected(&weak, &shared);
            true
        });
    }
    if !shared.borrow().sample_mode() {
        refresh(&window.as_weak(), &shared);
    }
}

fn same_instance(left: &Target, right: &Target) -> bool {
    left.id == right.id
        && left.frontend == right.frontend
        && left.installation == right.installation
        && left.user_dir == right.user_dir
}

/// 只更新版本快照，保留编辑会话、草稿、部署和恢复任务。
pub(super) fn refresh_versions(
    window: &slint::Weak<WorkbenchWindow>,
    state: &Rc<RefCell<Workbench>>,
) {
    let request = {
        let mut state = state.borrow_mut();
        let Some(original) = state.targets.selected().cloned() else {
            return;
        };
        state.targets.version_request = state.targets.version_request.wrapping_add(1);
        (
            state.targets.version_request,
            state.targets.generation,
            original,
        )
    };
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let current = frontend_discovery::discover()
            .into_iter()
            .find(|target| same_instance(target, &request.2));
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| {
                let seconds = elapsed.as_secs() % 86400;
                format!(
                    "UTC {:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds % 3600 / 60,
                    seconds % 60
                )
            })
            .unwrap_or_else(|_| "待确认".into());
        let _ = sender.send(VersionSnapshot {
            request: request.0,
            generation: request.1,
            original: request.2,
            current,
            read_at: format!("读取时间 {timestamp}"),
        });
    });
    poll_versions(receiver, window.clone(), state.clone());
}

fn poll_versions(
    receiver: mpsc::Receiver<VersionSnapshot>,
    window: slint::Weak<WorkbenchWindow>,
    state: Rc<RefCell<Workbench>>,
) {
    slint::Timer::single_shot(Duration::from_millis(30), move || {
        match receiver.try_recv() {
            Ok(snapshot) => {
                let accepted = state.borrow_mut().targets.accept_versions(snapshot);
                if accepted && let Some(window) = window.upgrade() {
                    super::render_about(&window, &state.borrow());
                    super::startup::render(&window, &state.borrow());
                }
            }
            Err(mpsc::TryRecvError::Empty) if window.upgrade().is_some() => {
                poll_versions(receiver, window, state)
            }
            _ => {}
        }
    });
}

pub(super) fn refresh(window: &slint::Weak<WorkbenchWindow>, state: &Rc<RefCell<Workbench>>) {
    let generation = {
        let mut workbench = state.borrow_mut();
        if workbench.sample_mode()
            || workbench.targets.loading
            || workbench.live.busy
            || workbench.platform_deployment.busy()
            || workbench.live.draft_count() > 0
        {
            return;
        }
        workbench.targets.generation = workbench.targets.generation.wrapping_add(1);
        workbench.targets.loading = true;
        workbench.platform_deployment.clear();
        workbench.targets.generation
    };
    refresh_and_schedule(window, state);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(frontend_discovery::discover());
    });
    poll(receiver, window.clone(), state.clone(), generation);
}

fn poll(
    receiver: mpsc::Receiver<Vec<Target>>,
    window: slint::Weak<WorkbenchWindow>,
    state: Rc<RefCell<Workbench>>,
    generation: u64,
) {
    slint::Timer::single_shot(Duration::from_millis(30), move || {
        let result = match receiver.try_recv() {
            Ok(entries) => entries,
            Err(mpsc::TryRecvError::Empty) => {
                if window.upgrade().is_some() {
                    poll(receiver, window, state, generation);
                }
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        {
            let mut workbench = state.borrow_mut();
            if workbench.targets.generation != generation {
                return;
            }
            let directory = workbench.directory.clone();
            workbench
                .targets
                .apply_scan(generation, result, directory.as_deref());
            workbench.live = live::Live::default();
            workbench.recovery = Default::default();
        }
        refresh_and_schedule(&window, &state);
        live::load_selected(&window, &state);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_user_directory_requires_explicit_instance_selection() {
        let root = tempfile::tempdir().unwrap();
        let user_dir = root.path().join("user");
        std::fs::create_dir(&user_dir).unwrap();
        let entry = |id: &str| Target {
            id: id.into(),
            frontend: Frontend::Squirrel,
            installation: root.path().join(format!("{id}.app")),
            user_dir: user_dir.clone(),
            shared_dir: None,
            tool: None,
            product_version: None,
            build_version: Some(id.into()),
            compiled_engine_version: None,
            module_files: Vec::new(),
            evidence: "测试安装记录".into(),
            runtime_confirmed: false,
        };
        let mut picker = Picker::default();
        picker.apply_scan(0, vec![entry("first"), entry("second")], Some(&user_dir));
        assert!(picker.selected().is_none());
        assert_eq!(picker.select(1).as_ref(), Some(&user_dir));
        assert_eq!(picker.selected().unwrap().id, "second");
        let original = picker.selected().unwrap().clone();
        let mut updated = original.clone();
        updated.build_version = Some("new-version".into());
        let snapshot = || VersionSnapshot {
            request: 0,
            generation: picker.generation,
            original: original.clone(),
            current: Some(updated.clone()),
            read_at: "fixture".into(),
        };
        let observed = snapshot();
        let late = snapshot();
        assert!(picker.accept_versions(observed));
        assert_eq!(
            picker.version_target().unwrap().build_version.as_deref(),
            Some("new-version")
        );
        assert_eq!(
            picker.selected().unwrap().build_version.as_deref(),
            Some("second")
        );
        picker.version_request += 1;
        assert!(!picker.accept_versions(late));
        assert_eq!(
            picker.version_target().unwrap().build_version.as_deref(),
            Some("second")
        );

        picker.apply_scan(0, vec![entry("first")], Some(&user_dir));
        assert_eq!(picker.selected().unwrap().id, "second");
        picker.apply_scan(
            picker.generation,
            vec![entry("second"), entry("first")],
            Some(&user_dir),
        );
        assert_eq!(picker.selected().unwrap().id, "second");
        let mut relocated = entry("second");
        relocated.user_dir = root.path().join("relocated");
        picker.apply_scan(picker.generation, vec![relocated], Some(&user_dir));
        assert!(picker.selected().is_none());
    }

    #[test]
    fn late_discovery_cannot_reselect_a_cleared_target() {
        let mut picker = Picker {
            generation: 1,
            loading: true,
            ..Picker::default()
        };
        picker.clear();
        picker.loading = true;
        picker.apply_scan(1, Vec::new(), None);
        assert!(picker.loading);
        assert!(picker.selected().is_none());
        picker.apply_scan(2, Vec::new(), None);
        assert!(!picker.loading);
    }
}
