//! 将已核对的名录和目标证据投影到资源页。

use std::sync::OnceLock;

use rime_gui_core::{
    config::Frontend,
    extension_status::{
        Capability, ExtensionAction, ExtensionStatus, NativeModule, Reference, Resources,
    },
    recipe_catalog::{RecipeCandidate, bundled_candidates},
};

use super::Workbench;
use crate::ResourceRowData;

pub(super) fn rows(state: &Workbench) -> Vec<ResourceRowData> {
    match (state.page, state.section) {
        (0, 2) => recipes(),
        (2, 0) => extensions(),
        _ => Vec::new(),
    }
}

fn recipes() -> Vec<ResourceRowData> {
    static CANDIDATES: OnceLock<Result<Vec<RecipeCandidate>, &'static str>> = OnceLock::new();
    match CANDIDATES.get_or_init(bundled_candidates) {
        Ok(candidates) => candidates
            .iter()
            .map(|candidate| {
                let name = match candidate.id {
                    "luna-pinyin" => "明月拼音",
                    "prelude" => "基础配置",
                    "essay" => "八股文词库",
                    _ => candidate.id,
                };
                let dependency = if candidate.dependencies.is_empty() {
                    "".into()
                } else {
                    format!(" · 依赖 {}", candidate.dependencies.join("、"))
                };
                ResourceRowData {
                    name: name.into(),
                    summary: format!(
                        "{} · {}{dependency}",
                        candidate.repository, candidate.license
                    )
                    .into(),
                    status: "固定版本候选".into(),
                }
            })
            .collect(),
        Err(error) => vec![ResourceRowData {
            name: "配方名录".into(),
            summary: (*error).into(),
            status: "待核对".into(),
        }],
    }
}

fn extensions() -> Vec<ResourceRowData> {
    [
        NativeModule::Lua,
        NativeModule::Octagram,
        NativeModule::Predict,
    ]
    .map(|module| {
        let evidence = ExtensionStatus {
            module,
            capability: Capability::Unknown,
            resources: Resources::Unknown,
            reference: Reference::Unknown,
        };
        let status = match evidence.action(Frontend::Squirrel) {
            ExtensionAction::CheckTarget => "能力待确认",
            _ => "目标待核对",
        };
        ResourceRowData {
            name: format!("librime-{}", module.id()).into(),
            summary: "模块、资源、方案引用和生效状态等待目标证据".into(),
            status: status.into(),
        }
    })
    .into()
}
