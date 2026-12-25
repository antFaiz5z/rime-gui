//! 扩展状态分别表达引擎能力、资源、方案引用和部署证据。

use crate::config::Frontend;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeModule {
    Lua,
    Octagram,
    Predict,
}

impl NativeModule {
    pub fn id(self) -> &'static str {
        match self {
            Self::Lua => "lua",
            Self::Octagram => "octagram",
            Self::Predict => "predict",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    Unknown,
    Missing,
    Incompatible,
    Compatible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resources {
    Unknown,
    Missing,
    Available,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reference {
    Unknown,
    Absent,
    Saved,
    Confirmed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExtensionAction {
    CheckTarget,
    UpgradeFrontend(Frontend),
    InstallResources,
    Enable,
    DeploySavedReference,
    Available,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExtensionStatus {
    pub module: NativeModule,
    pub capability: Capability,
    pub resources: Resources,
    pub reference: Reference,
}

impl ExtensionStatus {
    pub fn action(self, frontend: Frontend) -> ExtensionAction {
        match (self.capability, self.resources, self.reference) {
            (Capability::Missing | Capability::Incompatible, _, _) => {
                ExtensionAction::UpgradeFrontend(frontend)
            }
            (Capability::Unknown, _, _) | (_, Resources::Unknown, _) => {
                ExtensionAction::CheckTarget
            }
            (Capability::Compatible, Resources::Missing, _) => ExtensionAction::InstallResources,
            (Capability::Compatible, Resources::Available, Reference::Unknown) => {
                ExtensionAction::CheckTarget
            }
            (Capability::Compatible, Resources::Available, Reference::Absent) => {
                ExtensionAction::Enable
            }
            (Capability::Compatible, Resources::Available, Reference::Saved) => {
                ExtensionAction::DeploySavedReference
            }
            (Capability::Compatible, Resources::Available, Reference::Confirmed) => {
                ExtensionAction::Available
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_resources_do_not_imply_an_usable_native_module() {
        let mut status = ExtensionStatus {
            module: NativeModule::Lua,
            capability: Capability::Unknown,
            resources: Resources::Available,
            reference: Reference::Confirmed,
        };
        assert_eq!(
            status.action(Frontend::Squirrel),
            ExtensionAction::CheckTarget
        );
        for capability in [Capability::Missing, Capability::Incompatible] {
            status.capability = capability;
            assert_eq!(
                status.action(Frontend::Squirrel),
                ExtensionAction::UpgradeFrontend(Frontend::Squirrel)
            );
        }
    }

    #[test]
    fn compatible_module_requires_resource_installation_then_confirmed_deployment() {
        let mut status = ExtensionStatus {
            module: NativeModule::Octagram,
            capability: Capability::Compatible,
            resources: Resources::Missing,
            reference: Reference::Absent,
        };
        assert_eq!(
            status.action(Frontend::Fcitx5),
            ExtensionAction::InstallResources
        );
        status.resources = Resources::Available;
        assert_eq!(status.action(Frontend::Fcitx5), ExtensionAction::Enable);
        status.reference = Reference::Saved;
        assert_eq!(
            status.action(Frontend::Fcitx5),
            ExtensionAction::DeploySavedReference
        );
        status.reference = Reference::Confirmed;
        assert_eq!(status.action(Frontend::Fcitx5), ExtensionAction::Available);
    }
}
