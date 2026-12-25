//! 同时向资源页和关于页提供当前目标的扩展证据。样本只验证事务和配置草稿。

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use rime_gui_core::{
    config::{ChangePlan, Frontend, Scope, ValueSource},
    config_store::ResourceUpdate,
    config_yaml::{ConfigValue, PatchEdit, compiled_value},
    extension_assets::{self, Approval, Asset},
    extension_status::{
        Capability, ExtensionAction, ExtensionStatus, NativeModule, Reference, Resources,
    },
    resource_plan::digest,
};
use slint::ComponentHandle;

use super::{
    Sample, Workbench, WorkbenchWindow, about::Component, field, refresh_and_schedule, resources,
};

const MODULES: [NativeModule; 3] = [
    NativeModule::Lua,
    NativeModule::Octagram,
    NativeModule::Predict,
];
const PATHS: [&str; 6] = [
    "engine/processors",
    "engine/translators",
    "switches",
    "grammar/language",
    "translator/contextual_suggestions",
    "predictor/db",
];

#[derive(Clone, Copy)]
pub(super) struct Fixture {
    capability: Capability,
}

impl Fixture {
    pub(super) fn selected() -> Option<Self> {
        let requested = std::env::var("RIME_GUI_TEST_EXTENSIONS").ok()?;
        let capability = match requested.as_str() {
            "available" => Capability::Compatible,
            "missing" => Capability::Missing,
            "incompatible" => Capability::Incompatible,
            _ => return None,
        };
        Some(Self { capability })
    }

    fn asset(self, module: NativeModule) -> Asset {
        let entry = "rime_gui_extension_fixture";
        let (path, bytes): (String, &[u8]) = match module {
            NativeModule::Lua => (
                format!("lua/{entry}.lua"),
                b"return function(input, segment, env) end\n",
            ),
            NativeModule::Octagram => (
                format!("{entry}.gram"),
                b"rime-gui simulated grammar fixture\n",
            ),
            NativeModule::Predict => (
                "predict.db".into(),
                b"rime-gui simulated prediction fixture\n",
            ),
        };
        Asset {
            module,
            entry: entry.into(),
            source_url: "local:extension-fixture".into(),
            revision: "fixture-v1".into(),
            license: "MIT".into(),
            path,
            bytes: bytes.to_vec(),
            expected_digest: digest(bytes),
            approval: Approval::Reviewed,
        }
    }
}

struct Report {
    status: ExtensionStatus,
    fixture: bool,
    revision: Option<String>,
    draft: bool,
    disk_module: bool,
}

fn values(sample: &Sample, plan: &ChangePlan) -> Result<BTreeMap<String, ConfigValue>, String> {
    let source = sample
        .sources
        .get(&format!("{}.schema.yaml", sample.target.schema))
        .ok_or("缺少隔离方案的来源")?;
    let mut result = BTreeMap::new();
    for path in PATHS {
        let value = match plan.inspect(Scope::Schema, &field(path), None).source {
            ValueSource::Explicit { value, .. } | ValueSource::Inherited { value, .. } => {
                Some(value)
            }
            ValueSource::Unset => {
                compiled_value(source, path).map_err(|error| error.to_string())?
            }
            ValueSource::ReadOnly(reason) => return Err(reason),
        };
        if let Some(value) = value {
            result.insert(path.into(), value);
        }
    }
    Ok(result)
}

fn inspect(sample: Option<&Sample>, module: NativeModule) -> Report {
    let mut report = Report {
        status: ExtensionStatus {
            module,
            capability: Capability::Unknown,
            resources: Resources::Unknown,
            reference: Reference::Unknown,
        },
        fixture: false,
        revision: None,
        draft: false,
        disk_module: false,
    };
    let Some((sample, fixture)) =
        sample.and_then(|sample| sample.extensions.map(|fixture| (sample, fixture)))
    else {
        return report;
    };
    let asset = fixture.asset(module);
    report.fixture = true;
    report.status.capability = fixture.capability;
    if let (Ok(manifest), Ok(observed)) = (
        sample.store.resource_manifest(),
        sample.store.read_resource(&asset.path),
    ) {
        let resource = manifest
            .as_ref()
            .and_then(|manifest| manifest.resources.get(&asset.id()));
        report.status.resources = match (resource, observed) {
            (None, None) => Resources::Missing,
            (Some(resource), Some(bytes))
                if resource.source_url == asset.source_url
                    && resource.digest == asset.expected_digest
                    && digest(&bytes) == asset.expected_digest =>
            {
                report.revision = Some(resource.revision.clone());
                Resources::Available
            }
            _ => Resources::Unknown,
        };
    }
    if let Some(saved) = sample
        .draft
        .baseline
        .as_ref()
        .and_then(|plan| values(sample, plan).ok())
    {
        report.status.reference = extension_assets::reference(&asset, &saved, false);
        if report.status.reference == Reference::Absent
            && let Some(draft) = sample
                .draft
                .plan
                .as_ref()
                .and_then(|plan| values(sample, plan).ok())
        {
            report.draft = extension_assets::reference(&asset, &draft, false) == Reference::Saved;
        }
    }
    report
}

fn reported(state: &Workbench, module: NativeModule) -> Report {
    let mut report = inspect(state.sample.as_ref(), module);
    if !state.sample_mode() {
        if let Some(target) = state.targets.evidence() {
            let evidence = target.module(module);
            report.disk_module = evidence.file_observed;
            report.status.capability = evidence.runtime;
        } else if let Some(target) = state.targets.selected() {
            report.disk_module = target.module_files.iter().any(|(kind, _)| *kind == module);
        }
    }
    report
}

impl Report {
    fn caption(&self) -> &'static str {
        match self.status.capability {
            Capability::Unknown => "能力待确认",
            Capability::Missing => "缺少模块",
            Capability::Incompatible => "版本不兼容",
            Capability::Compatible if self.draft => "启用草稿",
            Capability::Compatible if self.status.resources == Resources::Missing => "缺少资源",
            Capability::Compatible if self.status.resources == Resources::Unknown => "资源待核对",
            Capability::Compatible => "资源已核对",
        }
    }

    fn summary(&self) -> String {
        let assets = match self.status.resources {
            Resources::Unknown => "待核对",
            Resources::Missing => "缺失",
            Resources::Available => "齐备",
        };
        let reference = if self.draft {
            "草稿"
        } else {
            match self.status.reference {
                Reference::Unknown => "待核对",
                Reference::Absent => "未设置",
                Reference::Saved => "已保存",
                Reference::Confirmed => "已确认",
            }
        };
        format!(
            "{}模块 {} · 资源 {assets} · 引用 {reference} · 生效待确认",
            if self.fixture {
                "隔离样本 · "
            } else if self.disk_module {
                "已发现模块文件 · "
            } else {
                ""
            },
            self.caption()
        )
    }
}

pub(super) fn rows(state: &Workbench) -> Vec<crate::ResourceRowData> {
    let frontend = state
        .sample
        .as_ref()
        .map(|sample| sample.target.frontend)
        .or_else(|| state.targets.selected().map(|target| target.frontend))
        .unwrap_or(Frontend::Squirrel);
    MODULES
        .into_iter()
        .filter_map(|module| {
            let report = reported(state, module);
            if state.section == 1 && report.status.resources != Resources::Available {
                return None;
            }
            let action = if report.draft {
                "查看扩展"
            } else {
                match report.status.action(frontend) {
                    ExtensionAction::UpgradeFrontend(Frontend::Squirrel) => "升级鼠须管",
                    ExtensionAction::UpgradeFrontend(_) => "查看安装渠道",
                    ExtensionAction::InstallResources => "安装资源",
                    ExtensionAction::Enable => "启用扩展",
                    _ => "查看扩展",
                }
            };
            Some(resources::row(
                module.id(),
                &format!("librime-{}", module.id()),
                &report.summary(),
                report.caption(),
                action,
                false,
                false,
            ))
        })
        .collect()
}

pub(super) fn fill_about(state: &Workbench, components: &mut Vec<Component>) {
    for (module, project) in MODULES.into_iter().zip(6..9) {
        let report = reported(state, module);
        if let Some(component) = components.iter_mut().find(|entry| entry.project == project) {
            component.evidence = report.summary();
        }
        if let Some(revision) = report.revision {
            components.push(Component {
                name: format!("{} 隔离资源", module.id()),
                version: revision,
                evidence: "应用受管资源清单及文件摘要 · 仅样本".into(),
                project,
            });
        }
    }
}

enum Action {
    Install(Box<ResourceUpdate>),
    Enable(Vec<(String, ConfigValue)>),
}

pub(super) struct Review {
    title: String,
    body: String,
    url: &'static str,
    action: Option<Action>,
    module: NativeModule,
    target: Option<rime_gui_core::config::ConfigTarget>,
}

fn review(state: &Workbench, module: NativeModule) -> Review {
    let sample = state.sample.as_ref();
    let report = reported(state, module);
    let frontend = sample
        .map(|sample| sample.target.frontend)
        .or_else(|| state.targets.selected().map(|target| target.frontend))
        .unwrap_or(Frontend::Squirrel);
    let mut review = Review {
        title: format!("librime-{}", module.id()),
        body: report.summary(),
        url: "",
        action: None,
        module,
        target: sample.map(|sample| sample.target.clone()),
    };
    if report.fixture {
        review
            .body
            .push_str("\n\n当前样本使用模拟能力与资源证据，只验证安装、文件归属和引用草稿。");
    }
    if report.draft {
        review
            .body
            .push_str("\n当前引用已在共享配置草稿中，可用撤销移除本次修改。");
        return review;
    }
    match report.status.action(frontend) {
        ExtensionAction::UpgradeFrontend(Frontend::Squirrel) => {
            review.url = "https://github.com/rime/squirrel/releases";
            review
                .body
                .push_str("\n从官方发行渠道获取兼容的鼠须管安装包。");
        }
        ExtensionAction::UpgradeFrontend(frontend) => {
            let project = match frontend {
                Frontend::Weasel => 2,
                Frontend::Fcitx5 => 3,
                Frontend::IBus => 4,
                Frontend::Squirrel => 1,
            };
            review.url = super::about::project_url(project).unwrap_or_default();
        }
        ExtensionAction::InstallResources | ExtensionAction::Enable => {
            let Some((sample, fixture)) =
                sample.and_then(|sample| sample.extensions.map(|fixture| (sample, fixture)))
            else {
                return review;
            };
            let asset = fixture.asset(module);
            match report.status.action(frontend) {
                ExtensionAction::InstallResources => {
                    review.body.push_str(&format!(
                        "\n\n目标 {}\n版本 {} · {}\n内容摘要 {}\n文件 {}",
                        sample.target.schema,
                        asset.revision,
                        asset.license,
                        asset.expected_digest,
                        asset.path
                    ));
                    match extension_assets::prepare_install(
                        &sample.store,
                        &sample.target.schema,
                        report.status,
                        &asset,
                    ) {
                        Ok(update) => review.action = Some(Action::Install(Box::new(update))),
                        Err(error) => review.body.push_str(&format!("\n{error}")),
                    }
                }
                _ => {
                    let result = sample
                        .draft
                        .plan
                        .as_ref()
                        .ok_or_else(|| "请重新读取配置".to_owned())
                        .and_then(|plan| values(sample, plan))
                        .and_then(|values| {
                            extension_assets::enable_changes(report.status, &asset, &values)
                        });
                    match result {
                        Ok(changes) => {
                            for (path, value) in &changes {
                                review.body.push_str(&format!("\n{path} · {value:?}"));
                            }
                            review.action = Some(Action::Enable(changes));
                        }
                        Err(error) => review.body.push_str(&format!("\n{error}")),
                    }
                }
            }
        }
        _ => review
            .body
            .push_str("\n需要目标前端提供可加载的模块、资源以及部署证据。"),
    }
    review
}

pub(super) fn open(state: &mut Workbench, id: &str) -> i32 {
    let Some(module) = MODULES.into_iter().find(|module| module.id() == id) else {
        return 0;
    };
    state.extension_review = Some(review(state, module));
    16
}

fn apply(state: &mut Workbench) -> Result<String, String> {
    let review = state.extension_review.take().ok_or("请先预览扩展操作")?;
    let sample = state
        .sample
        .as_mut()
        .filter(|sample| Some(&sample.target) == review.target.as_ref())
        .ok_or("扩展目标已变化，请重新预览")?;
    if sample.recovery_blocked || state.busy {
        return Err("请先处理当前事务".into());
    }
    match review.action.ok_or("当前扩展没有可执行操作")? {
        Action::Install(update) => {
            sample
                .store
                .apply_resources(&[], *update)
                .map_err(|error| sample.recover_failed_write(error.to_string()))?;
            Ok("隔离资源已安装，可继续预览启用草稿。".into())
        }
        Action::Enable(changes) => {
            let status = inspect(Some(sample), review.module).status;
            let asset = sample
                .extensions
                .ok_or("没有样本资源来源")?
                .asset(review.module);
            let plan = sample.draft.plan.as_ref().ok_or("请重新读取配置")?;
            let expected =
                extension_assets::enable_changes(status, &asset, &values(sample, plan)?)?;
            if expected != changes {
                return Err("扩展状态或引用已变化，请重新预览".into());
            }
            state.install_edits(
                changes
                    .into_iter()
                    .map(|(path, value)| (Scope::Schema, field(&path), PatchEdit::Set(value))),
            )?;
            Ok("扩展引用已暂存到隔离配置草稿。".into())
        }
    }
}

pub(super) fn blocked_deployment(sample: &Sample) -> bool {
    sample.extensions.is_some()
        && MODULES
            .into_iter()
            .any(|module| inspect(Some(sample), module).draft)
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    let review = state.extension_review.as_ref();
    window.set_extension_title(
        review
            .map_or("插件与扩展", |preview| preview.title.as_str())
            .into(),
    );
    window.set_extension_summary(
        review
            .map_or(state.status.as_str(), |preview| preview.body.as_str())
            .into(),
    );
    window.set_extension_link(review.map_or("", |preview| preview.url).into());
    window.set_extension_action(
        review
            .and_then(|preview| preview.action.as_ref())
            .map_or("", |action| match action {
                Action::Install(_) => "确认安装",
                Action::Enable(_) => "加入草稿",
            })
            .into(),
    );
}

pub(super) fn bind(window: &WorkbenchWindow, shared: Rc<RefCell<Workbench>>) {
    let weak = window.as_weak();
    window.on_extension_apply(move || {
        {
            let mut state = shared.borrow_mut();
            state.status = match apply(&mut state) {
                Ok(message) | Err(message) => message,
            };
        }
        refresh_and_schedule(&weak, &shared);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rime_gui_core::extension_status::ExtensionAction;

    #[test]
    fn explicit_fixtures_install_and_enable_without_runtime_claims() {
        let mut workbench = Workbench::new(None, true).unwrap();
        let sample = workbench.sample.as_mut().unwrap();
        sample.extensions = Some(Fixture {
            capability: Capability::Compatible,
        });
        for module in MODULES {
            let report = inspect(workbench.sample.as_ref(), module);
            assert_eq!(
                report.status.action(Frontend::Squirrel),
                ExtensionAction::InstallResources
            );
            assert_eq!(open(&mut workbench, module.id()), 16);
            let sample = workbench.sample.as_ref().unwrap();
            let asset = sample.extensions.unwrap().asset(module);
            assert!(sample.store.read_resource(&asset.path).unwrap().is_none());
            apply(&mut workbench).unwrap();
            assert_eq!(
                inspect(workbench.sample.as_ref(), module)
                    .status
                    .action(Frontend::Squirrel),
                ExtensionAction::Enable
            );
            open(&mut workbench, module.id());
            apply(&mut workbench).unwrap();
            let report = inspect(workbench.sample.as_ref(), module);
            assert!(report.draft);
            assert_eq!(report.status.reference, Reference::Absent);
        }
        assert!(blocked_deployment(workbench.sample.as_ref().unwrap()));
        workbench.deploy(0);
        assert!(workbench.status.contains("扩展样本"));
        let sample = workbench.sample.as_ref().unwrap();
        assert!(!sample.store.root().join("synthetic.custom.yaml").exists());
    }

    #[test]
    fn unknown_and_noncompatible_evidence_only_provide_diagnostics() {
        let mut workbench = Workbench::new(None, true).unwrap();
        workbench.sample.as_mut().unwrap().extensions = None;
        open(&mut workbench, "lua");
        assert!(
            workbench
                .extension_review
                .as_ref()
                .unwrap()
                .action
                .is_none()
        );
        for capability in [Capability::Missing, Capability::Incompatible] {
            workbench.sample.as_mut().unwrap().extensions = Some(Fixture { capability });
            open(&mut workbench, "predict");
            let review = workbench.extension_review.as_ref().unwrap();
            assert!(!review.url.is_empty());
            assert!(review.action.is_none());
        }
    }
}
