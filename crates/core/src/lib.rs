pub mod candidate_settings;
pub mod config;
pub mod config_engine;
pub mod config_store;
pub mod config_yaml;
pub mod deployment;
pub mod deployment_observation;
pub mod dictionary_settings;
pub mod extension_assets;
pub mod extension_status;
pub mod fcitx_deploy;
pub mod frontend_deploy;
pub mod frontend_discovery;
pub mod frontend_evidence;
pub mod frontend_installation;
pub mod ibus_settings;
pub mod key_conflicts;
pub mod migration;
pub mod opencc;
pub mod phrase_exchange;
pub mod recipe_catalog;
pub mod recipe_staging;
pub mod resource_manifest;
pub mod resource_plan;
pub mod resource_removal;
pub mod scheme_selection;
pub mod settings_catalog;
pub mod spelling_rules;
pub mod squirrel_settings;
pub mod static_dictionary;
pub mod user_dictionary;

use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetState {
    NoTarget,
    Unavailable,
    PendingValidation,
}

impl TargetState {
    /// 只核对目录是否可读。确认前端和配置归属由后续的目标发现负责。
    pub fn inspect(directory: Option<&Path>) -> Self {
        match directory {
            None => Self::NoTarget,
            Some(path) if fs::read_dir(path).is_ok() => Self::PendingValidation,
            Some(_) => Self::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_selection_requires_no_filesystem_access() {
        assert_eq!(TargetState::inspect(None), TargetState::NoTarget);
    }

    #[test]
    fn a_file_is_not_a_usable_directory() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(
            TargetState::inspect(Some(&manifest)),
            TargetState::Unavailable
        );
    }

    #[test]
    fn a_readable_directory_still_requires_target_validation() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(
            TargetState::inspect(Some(directory)),
            TargetState::PendingValidation
        );
    }
}
