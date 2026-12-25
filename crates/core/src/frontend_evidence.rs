//! 将安装、历史产物、配套工具与运行态证据绑定到同一检测批次。

use std::path::PathBuf;

use crate::{
    config::Frontend,
    extension_status::{Capability, NativeModule},
    frontend_discovery::Target,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceKey {
    instance: String,
    frontend: Frontend,
    directory: PathBuf,
    installation: PathBuf,
    generation: u64,
}

impl EvidenceKey {
    pub fn capture(target: &Target, generation: u64) -> Result<Self, String> {
        Ok(Self {
            instance: target.id.clone(),
            frontend: target.frontend,
            directory: target
                .user_dir
                .canonicalize()
                .map_err(|_| "目标目录不可访问")?,
            installation: target
                .installation
                .canonicalize()
                .map_err(|_| "安装实例不可访问")?,
            generation,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleEvidence {
    pub module: NativeModule,
    pub file_observed: bool,
    pub runtime: Capability,
}

/// 进程映像匹配只证明目标进程存在，不证明其已加载的引擎版本或模块能力。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessEvidence {
    Unknown,
    Absent,
    MatchingImage,
}

#[derive(Clone, Debug)]
pub struct EvidenceReport {
    key: EvidenceKey,
    pub installed_version: Option<String>,
    pub build_version: Option<String>,
    pub compiled_engine_version: Option<String>,
    pub helper_engine_version: Option<String>,
    pub runtime_engine_version: Option<String>,
    pub process: ProcessEvidence,
    modules: [ModuleEvidence; 3],
}

impl EvidenceReport {
    pub fn from_discovery(target: &Target, generation: u64) -> Result<Self, String> {
        Ok(Self {
            key: EvidenceKey::capture(target, generation)?,
            installed_version: target.product_version.clone(),
            build_version: target.build_version.clone(),
            compiled_engine_version: target.compiled_engine_version.clone(),
            helper_engine_version: None,
            runtime_engine_version: None,
            process: ProcessEvidence::Unknown,
            modules: [
                NativeModule::Lua,
                NativeModule::Octagram,
                NativeModule::Predict,
            ]
            .map(|module| ModuleEvidence {
                module,
                file_observed: target
                    .module_files
                    .iter()
                    .any(|(found, _)| *found == module),
                runtime: Capability::Unknown,
            }),
        })
    }

    pub fn key(&self) -> &EvidenceKey {
        &self.key
    }

    pub fn matches(&self, target: &Target, generation: u64) -> bool {
        EvidenceKey::capture(target, generation).is_ok_and(|key| key == self.key)
    }

    /// version 由已选安装包的隔离试编译结果提供。其他检测批次的结果返回 false。
    pub fn record_helper(&mut self, key: &EvidenceKey, version: &str) -> bool {
        if key != &self.key || !valid_version(version) {
            return false;
        }
        self.helper_engine_version = Some(version.into());
        true
    }

    /// running 由相同检测批次的精确映像检查提供。
    pub fn record_process(&mut self, key: &EvidenceKey, running: bool) -> bool {
        if key != &self.key {
            return false;
        }
        self.process = if running {
            ProcessEvidence::MatchingImage
        } else {
            ProcessEvidence::Absent
        };
        true
    }

    pub fn module(&self, module: NativeModule) -> &ModuleEvidence {
        &self.modules[match module {
            NativeModule::Lua => 0,
            NativeModule::Octagram => 1,
            NativeModule::Predict => 2,
        }]
    }
}

fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 80
        && version.as_bytes()[0].is_ascii_digit()
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &std::path::Path) -> Target {
        let installation = root.join("frontend");
        let user_dir = root.join("user");
        std::fs::create_dir(&installation).unwrap();
        std::fs::create_dir(&user_dir).unwrap();
        Target {
            id: "instance".into(),
            frontend: Frontend::Squirrel,
            installation,
            user_dir,
            shared_dir: None,
            tool: None,
            product_version: Some("1.1".into()),
            build_version: Some("12".into()),
            compiled_engine_version: Some("1.15.0".into()),
            module_files: vec![(NativeModule::Lua, root.join("lua.dylib"))],
            evidence: "fixture".into(),
            runtime_confirmed: false,
        }
    }

    #[test]
    fn helper_and_process_evidence_do_not_promote_runtime_capabilities() {
        let directory = tempfile::tempdir().unwrap();
        let target = fixture(directory.path());
        let mut report = EvidenceReport::from_discovery(&target, 7).unwrap();
        let key = report.key().clone();
        assert!(report.record_helper(&key, "1.16.0"));
        assert!(report.record_process(&key, true));
        assert_eq!(report.compiled_engine_version.as_deref(), Some("1.15.0"));
        assert_eq!(report.helper_engine_version.as_deref(), Some("1.16.0"));
        assert_eq!(report.runtime_engine_version, None);
        assert!(report.module(NativeModule::Lua).file_observed);
        assert!(!report.module(NativeModule::Predict).file_observed);
        assert!(
            report
                .modules
                .iter()
                .all(|module| module.runtime == Capability::Unknown)
        );
        assert!(!report.record_helper(&key, "\n1.16.0"));
        assert_eq!(report.helper_engine_version.as_deref(), Some("1.16.0"));
    }

    #[test]
    fn stale_batch_and_shared_directory_instance_cannot_replace_evidence() {
        let directory = tempfile::tempdir().unwrap();
        let mut target = fixture(directory.path());
        let mut report = EvidenceReport::from_discovery(&target, 7).unwrap();
        let late = EvidenceKey::capture(&target, 6).unwrap();
        assert!(!report.record_helper(&late, "1.14.0"));
        assert!(!report.record_process(&late, true));
        assert_eq!(report.process, ProcessEvidence::Unknown);
        assert_eq!(report.helper_engine_version, None);
        assert!(report.matches(&target, 7));
        target.id = "other-installation".into();
        assert!(!report.matches(&target, 7));
        let other = EvidenceKey::capture(&target, 7).unwrap();
        assert!(!report.record_process(&other, true));
        target.id = "instance".into();
        std::fs::create_dir(directory.path().join("relocated")).unwrap();
        target.user_dir = directory.path().join("relocated");
        assert!(!report.matches(&target, 7));
    }
}
