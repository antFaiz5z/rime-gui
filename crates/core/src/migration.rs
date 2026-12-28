//! 有界、可检查的配置包。导入只生成差异计划，确认、试编译和写入共用配置流水线。

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};

use crate::{
    config::{ChangePlan, ConfigError, ConfigTarget, Frontend},
    config_store::{Snapshot, Store, valid_filename},
    config_yaml::{ConfigValue, PatchEdit, edit_patch, patch_fields, patch_value},
};

const FORMAT: &str = "rime-gui-config";
const VERSION: u32 = 1;
const MAX_PACKAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_FILES: usize = 128;
const MAX_FIELDS_PER_FILE: usize = 512;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    version: u32,
    frontend: Frontend,
    files: Vec<PackageFile>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PackageFile {
    name: String,
    content: String,
    checksum: u32,
}

pub struct ExportedConfig {
    pub bytes: Vec<u8>,
    pub omitted: Vec<String>,
}

#[derive(Debug)]
pub enum PackageError {
    Format(serde_json::Error),
    UnsupportedFormat,
    InvalidFile(String),
    LimitExceeded,
    Config(ConfigError),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => write!(f, "配置包格式有误：{error}"),
            Self::UnsupportedFormat => write!(f, "不支持此配置包版本"),
            Self::InvalidFile(name) => write!(f, "配置包文件或内容无法核对：{name}"),
            Self::LimitExceeded => write!(f, "配置包超出文件数量或大小限制"),
            Self::Config(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PackageError {}

impl From<serde_json::Error> for PackageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Format(error)
    }
}
impl From<ConfigError> for PackageError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

fn overlay_filename(name: &str) -> bool {
    name.ends_with(".custom.yaml") && valid_filename(name)
}

fn portable(path: &str, value: &ConfigValue) -> bool {
    if path.split('/').any(|part| {
        part.starts_with("__")
            || matches!(
                part,
                "sync_dir"
                    | "backup_config_files"
                    | "installation_id"
                    | "password"
                    | "access_token"
                    | "api_key"
                    | "secret"
            )
    }) {
        return false;
    }
    match value {
        ConfigValue::String(text) => {
            let text = text.trim();
            let drive = text.as_bytes().get(1) == Some(&b':');
            !text.starts_with(['/', '\\', '~'])
                && !drive
                && !text.split(['/', '\\']).any(|part| part == "..")
        }
        ConfigValue::List(items) => items.iter().all(|item| portable(path, item)),
        ConfigValue::Map(items) => items.iter().all(|(key, item)| portable(key, item)),
        _ => true,
    }
}

fn checked_fields(file: &PackageFile) -> Result<Vec<(String, ConfigValue)>, PackageError> {
    if file.content.len() > MAX_FILE_BYTES {
        return Err(PackageError::LimitExceeded);
    }
    let invalid = || PackageError::InvalidFile(file.name.clone());
    if !overlay_filename(&file.name) || crc32fast::hash(file.content.as_bytes()) != file.checksum {
        return Err(invalid());
    }
    let fields = patch_fields(&file.content).map_err(|_| invalid())?;
    if fields.len() > MAX_FIELDS_PER_FILE {
        return Err(PackageError::LimitExceeded);
    }
    if fields.iter().any(|(key, value)| !portable(key, value)) {
        return Err(invalid());
    }
    Ok(fields)
}

pub fn export_overlays(
    snapshot: &Snapshot,
    frontend: Frontend,
) -> Result<ExportedConfig, PackageError> {
    let mut files = Vec::new();
    let mut omitted = Vec::new();
    for (name, content) in &snapshot.files {
        let Some(bytes) = content else { continue };
        let Some(content) = std::str::from_utf8(bytes)
            .ok()
            .filter(|_| overlay_filename(name))
        else {
            omitted.push(name.clone());
            continue;
        };
        if content.len() > MAX_FILE_BYTES {
            omitted.push(name.clone());
            continue;
        }
        let Ok(fields) = patch_fields(content) else {
            omitted.push(name.clone());
            continue;
        };
        if fields.len() > MAX_FIELDS_PER_FILE
            || fields.iter().any(|(key, value)| !portable(key, value))
        {
            omitted.push(name.clone());
            continue;
        }
        // 导出可解释的覆盖键。原始注释及非 patch 元数据保留在本地快照。
        let mut filtered = None;
        for (path, value) in fields {
            filtered = edit_patch(filtered.as_deref(), &path, &PatchEdit::Set(value))
                .map_err(|_| PackageError::InvalidFile(name.clone()))?;
        }
        let content = filtered.unwrap_or_else(|| "patch: {}\n".into());
        let checksum = crc32fast::hash(content.as_bytes());
        files.push(PackageFile {
            name: name.clone(),
            content,
            checksum,
        });
    }
    if files.len() > MAX_FILES
        || files.iter().map(|file| file.content.len()).sum::<usize>() > MAX_PACKAGE_BYTES
    {
        return Err(PackageError::LimitExceeded);
    }
    let bytes = serde_json::to_vec_pretty(&Manifest {
        format: FORMAT.into(),
        version: VERSION,
        frontend,
        files,
    })?;
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(PackageError::LimitExceeded);
    }
    Ok(ExportedConfig { bytes, omitted })
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ImportField {
    pub file: String,
    pub key: String,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ImportConflict {
    pub location: ImportField,
    pub saved: ConfigValue,
    pub incoming: ConfigValue,
}

pub struct ImportPreview {
    pub plan: ChangePlan,
    pub conflicts: Vec<ImportConflict>,
    pub incompatible_files: Vec<String>,
}

struct PortableOverlay {
    name: String,
    fields: Vec<(String, ConfigValue)>,
}

fn decode_package(payload: &[u8]) -> Result<(Frontend, Vec<PortableOverlay>), PackageError> {
    if payload.len() > MAX_PACKAGE_BYTES {
        return Err(PackageError::LimitExceeded);
    }
    let package: Manifest = serde_json::from_slice(payload)?;
    if package.version != VERSION || package.format != FORMAT {
        return Err(PackageError::UnsupportedFormat);
    }
    if package.files.len() > MAX_FILES {
        return Err(PackageError::LimitExceeded);
    }
    let mut checked = Vec::new();
    let mut names = BTreeSet::new();
    for file in package.files {
        if !names.insert(file.name.to_ascii_lowercase()) {
            return Err(PackageError::InvalidFile(file.name));
        }
        let fields = checked_fields(&file)?;
        checked.push(PortableOverlay {
            name: file.name,
            fields,
        });
    }
    Ok((package.frontend, checked))
}

/// 仅提取平台适配器已验证的字段，包中其他覆盖不会进入写入计划。
pub(crate) fn frontend_overlay_value(
    payload: &[u8],
    frontend: Frontend,
    filename: &str,
    key: &str,
) -> Result<Option<ConfigValue>, PackageError> {
    let (source_frontend, overlays) = decode_package(payload)?;
    let supported = frontend.yaml_override() == Some(filename)
        || (frontend == Frontend::IBus && filename == "ibus_rime.custom.yaml");
    if source_frontend != frontend || !supported {
        return Ok(None);
    }
    Ok(overlays
        .into_iter()
        .find(|overlay| overlay.name == filename)
        .and_then(|overlay| overlay.fields.into_iter().find(|(path, _)| path == key))
        .map(|(_, value)| value))
}

pub fn prepare_import(
    store: &Store,
    target: ConfigTarget,
    baseline_files: &[String],
    payload: &[u8],
    selected: &BTreeSet<String>,
    replace_conflicts: &BTreeSet<ImportField>,
) -> Result<ImportPreview, PackageError> {
    let (source_frontend, checked) = decode_package(payload)?;
    let mut plan = ChangePlan::capture(store, target, baseline_files)?;
    let mut conflicts = Vec::new();
    let mut incompatible_files = Vec::new();
    for PortableOverlay { name: file, fields } in checked {
        if !selected.contains(&file) {
            continue;
        }
        let frontend_specific = matches!(
            file.as_str(),
            "squirrel.custom.yaml"
                | "weasel.custom.yaml"
                | "fcitx5.custom.yaml"
                | "ibus.custom.yaml"
                | "ibus_rime.custom.yaml"
        );
        if frontend_specific
            && (source_frontend != plan.target().frontend
                || plan.target().frontend.yaml_override() != Some(&file))
        {
            incompatible_files.push(file);
            continue;
        }
        for (key, incoming) in fields {
            let location = ImportField {
                file: file.clone(),
                key,
            };
            let existing = plan
                .bytes(&file)?
                .map(std::str::from_utf8)
                .transpose()
                .map_err(|_| ConfigError::InvalidUtf8)?
                .map(|text| patch_value(text, &location.key))
                .transpose()
                .map_err(ConfigError::from)?
                .flatten();
            if let Some(saved) = existing {
                if saved == incoming {
                    continue;
                }
                if !replace_conflicts.contains(&location) {
                    conflicts.push(ImportConflict {
                        location,
                        saved,
                        incoming,
                    });
                    continue;
                }
            }
            plan.edit_overlay(&file, &location.key, &PatchEdit::Set(incoming))?;
        }
    }
    Ok(ImportPreview {
        plan,
        conflicts,
        incompatible_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_frontend_preview_preserves_local_source_and_filters_frontend() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let names = [
            "default.custom.yaml".to_string(),
            "squirrel.custom.yaml".to_string(),
        ];
        let saved = b"patch:\n  # local\n  menu/page_size: 5\n  custom/item: 'keep'\n";
        std::fs::write(root.path().join(&names[0]), saved).unwrap();
        let store = Store::open(root.path(), state.path()).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Weasel, "luna_pinyin", "test").unwrap();
        let payload = export_overlays(&Snapshot {
            version: 1, id: "test".into(), kind: "test".into(),
            files: [
                (names[0].clone(), Some(b"# private-comment\nsync_dir: private-root\npatch:\n  menu/page_size: 7\n  menu/alternative: false\n".to_vec())),
                (names[1].clone(), Some(b"patch:\n  style/font_point: 15\n".to_vec())),
                ("test.userdb".into(), Some(b"synthetic private database".to_vec())),
            ].into(),
        }, Frontend::Squirrel).unwrap();
        assert_eq!(payload.omitted, ["test.userdb"]);
        let encoded = std::str::from_utf8(&payload.bytes).unwrap();
        assert!(!encoded.contains("private-comment") && !encoded.contains("private-root"));
        let preview = prepare_import(
            &store,
            target,
            &names,
            &payload.bytes,
            &names.iter().cloned().collect(),
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(preview.conflicts.len(), 1);
        assert_eq!(preview.incompatible_files, [names[1].clone()]);
        let [change]: [_; 1] = preview
            .plan
            .preview()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let after = String::from_utf8(change.after.unwrap()).unwrap();
        assert!(after.starts_with(std::str::from_utf8(saved).unwrap()));
        assert!(after.ends_with("\"menu/alternative\": false\n"));
        assert_eq!(std::fs::read(root.path().join(&names[0])).unwrap(), saved);
    }

    #[test]
    fn rejects_oversized_payload_before_parsing_or_writing() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let store = Store::open(root.path(), state.path()).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "synthetic", "test").unwrap();
        let result = prepare_import(
            &store,
            target,
            &[],
            &vec![b' '; MAX_PACKAGE_BYTES + 1],
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        assert!(matches!(result, Err(PackageError::LimitExceeded)));
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn rejects_paths_checksum_failures_and_sync_metadata() {
        for (name, content, checksum) in [
            (
                "../default.custom.yaml",
                "patch:\n  menu/page_size: 5\n",
                true,
            ),
            (
                "default.custom.yaml",
                "patch:\n  menu/page_size: 5\n",
                false,
            ),
            (
                "default.custom.yaml",
                "patch:\n  sync_dir: '/elsewhere'\n",
                true,
            ),
        ] {
            let file = PackageFile {
                name: name.into(),
                content: content.into(),
                checksum: crc32fast::hash(content.as_bytes()) ^ u32::from(!checksum),
            };
            assert!(matches!(
                checked_fields(&file),
                Err(PackageError::InvalidFile(_))
            ));
        }
    }
}
