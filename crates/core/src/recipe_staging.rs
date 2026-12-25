//! 已下载配方的离线暂存。库只接触私有副本，执行层另行确认资源事务。

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};

use crate::resource_manifest::relative_path;

const MAX_FILES: usize = 4096;
const MAX_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Eq, PartialEq)]
pub struct PlannedFile {
    pub path: String,
    pub digest: String,
    pub before: Option<Vec<u8>>,
    pub after: Vec<u8>,
}

pub struct StagedRecipe {
    pub files: Vec<PlannedFile>,
}

fn allowed(path: &str) -> bool {
    if !relative_path(path) || path.split('/').any(|part| part.starts_with('.')) {
        return false;
    }
    if path.starts_with("lua/") {
        return path.ends_with(".lua");
    }
    if path.starts_with("opencc/") {
        return [".json", ".ocd", ".ocd2", ".txt"]
            .iter()
            .any(|suffix| path.ends_with(suffix));
    }
    !path.contains('/')
        && !path.ends_with(".custom.yaml")
        && !path.ends_with(".recipe.yaml")
        && (path.ends_with(".yaml") || path.ends_with(".gram") || path == "rime.lua")
}

fn plain_path(root: &Path, relative: &str) -> Result<(), String> {
    let mut path = root.to_path_buf();
    if fs::symlink_metadata(&path)
        .map_err(|_| "无法读取资源目录")?
        .file_type()
        .is_symlink()
    {
        return Err("资源目录不能是符号链接".into());
    }
    for part in relative.split('/') {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err("资源路径包含符号链接".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err("无法核对资源路径".into()),
        }
    }
    Ok(())
}

fn read(path: &Path, remaining: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| "无法读取资源文件")?
        .take(remaining as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "资源读取中断")?;
    if bytes.len() > remaining {
        return Err("资源超过暂存大小限制".into());
    }
    Ok(bytes)
}

fn inventory(root: &Path, prefix: &str, files: &mut BTreeSet<String>) -> Result<(), String> {
    for entry in fs::read_dir(root.join(prefix)).map_err(|_| "无法扫描暂存目录")? {
        let entry = entry.map_err(|_| "资源扫描中断")?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "资源文件名编码无效")?;
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type().map_err(|_| "无法核对资源类型")?;
        if kind.is_symlink() {
            return Err("资源包包含符号链接".into());
        }
        if kind.is_dir() {
            if !relative_path(&path) || path.split('/').any(|part| part.starts_with('.')) {
                return Err("资源包包含未批准目录".into());
            }
            inventory(root, &path, files)?;
        } else if kind.is_file() && allowed(&path) {
            files.insert(path);
            if files.len() > MAX_FILES {
                return Err("资源文件数量超限".into());
            }
        } else {
            return Err("资源包包含未批准文件或执行步骤".into());
        }
    }
    Ok(())
}

/// checkout 是下载器核实版本后的专用产物目录，expected 为获准文件的内容摘要。
/// digest 由调用方提供已选定的摘要实现，输入、输出均按同一算法核对。
pub fn prepare_local(
    checkout: &Path,
    expected: &BTreeMap<String, String>,
    observed_target: &Path,
    digest: impl Fn(&[u8]) -> String,
) -> Result<StagedRecipe, String> {
    if expected.is_empty()
        || expected.len() > MAX_FILES
        || !checkout.is_dir()
        || !observed_target.is_dir()
    {
        return Err("配方输入目录或文件清单无效".into());
    }
    plain_path(checkout, "")?;
    plain_path(observed_target, "")?;
    let mut discovered = BTreeSet::new();
    inventory(checkout, "", &mut discovered)?;
    if discovered != expected.keys().cloned().collect() {
        return Err("配方文件与批准清单不一致".into());
    }
    let mut aliases = BTreeSet::new();
    let workspace = tempfile::tempdir().map_err(|_| "无法创建暂存目录")?;
    let package = workspace.path().join("pkg");
    let source = workspace.path().join("src");
    let runtime = workspace.path().join("stage");
    fs::create_dir(&package).map_err(|_| "无法创建配方副本")?;
    let mut total = 0;
    for (name, expected_digest) in expected {
        if !allowed(name) || !aliases.insert(name.to_lowercase()) || expected_digest.is_empty() {
            return Err("配方路径或摘要无效".into());
        }
        plain_path(checkout, name)?;
        let bytes = read(&checkout.join(name), MAX_BYTES - total)?;
        total += bytes.len();
        if digest(&bytes) != *expected_digest {
            return Err("配方资源摘要不匹配".into());
        }
        let copied = package.join(name);
        fs::create_dir_all(copied.parent().ok_or("资源路径无效")?)
            .map_err(|_| "无法创建资源副本目录")?;
        fs::write(copied, bytes).map_err(|_| "资源暂存写入失败")?;
    }
    rime_plum::從目錄安全安裝配方(&package, &source, &runtime, None, None)
        .map_err(|_| "配方库暂存失败，目标目录保持原状")?;
    let mut outputs = BTreeMap::new();
    for directory in [&source, &runtime] {
        if !directory.exists() {
            continue;
        }
        let mut files = BTreeSet::new();
        inventory(directory, "", &mut files)?;
        for name in files {
            if outputs
                .insert(name.clone(), directory.join(&name))
                .is_some()
            {
                return Err("编译源与运行资源存在同名目标".into());
            }
        }
    }
    if outputs.keys().cloned().collect::<BTreeSet<_>>() != discovered {
        return Err("配方库输出未完整覆盖批准资源".into());
    }
    let mut files = Vec::new();
    let mut preview_bytes = 0;
    for (name, staged) in outputs {
        let after = read(&staged, MAX_BYTES - preview_bytes)?;
        preview_bytes += after.len();
        let observed_digest = digest(&after);
        if expected.get(&name) != Some(&observed_digest) {
            return Err("配方暂存后的内容摘要不匹配".into());
        }
        plain_path(observed_target, &name)?;
        let destination = observed_target.join(&name);
        let before = if destination.exists() {
            let bytes = read(&destination, MAX_BYTES - preview_bytes)?;
            preview_bytes += bytes.len();
            Some(bytes)
        } else {
            None
        };
        files.push(PlannedFile {
            path: name,
            digest: observed_digest,
            before,
            after,
        });
    }
    Ok(StagedRecipe { files })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn digest(bytes: &[u8]) -> String {
        format!("fixture-{}", crc32fast::hash(bytes))
    }

    #[test]
    fn library_stages_approved_files_without_changing_the_target() {
        let checkout = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(checkout.path().join("sample.schema.yaml"), b"schema: {}\n").unwrap();
        fs::write(target.path().join("sample.schema.yaml"), b"original").unwrap();
        let expected = BTreeMap::from([("sample.schema.yaml".into(), digest(b"schema: {}\n"))]);
        let plan = prepare_local(checkout.path(), &expected, target.path(), digest).unwrap();
        assert_eq!(
            plan.files[0].before.as_deref(),
            Some(b"original".as_slice())
        );
        assert_eq!(plan.files[0].after, b"schema: {}\n");
        assert_eq!(
            fs::read(target.path().join("sample.schema.yaml")).unwrap(),
            b"original"
        );
        let bad = BTreeMap::from([("sample.schema.yaml".into(), "incorrect".into())]);
        assert!(prepare_local(checkout.path(), &bad, target.path(), digest).is_err());
        fs::write(checkout.path().join("install.sh"), b"exit 0").unwrap();
        assert!(prepare_local(checkout.path(), &expected, target.path(), digest).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_source_links_and_target_links_before_producing_a_plan() {
        let checkout = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        fs::write(checkout.path().join("sample.yaml"), b"sample").unwrap();
        let expected = BTreeMap::from([("sample.yaml".into(), digest(b"sample"))]);
        std::os::unix::fs::symlink(outside.path(), target.path().join("sample.yaml")).unwrap();
        assert!(prepare_local(checkout.path(), &expected, target.path(), digest).is_err());
        assert_eq!(fs::read(outside.path()).unwrap(), b"");
        assert!(!allowed("../sample.yaml") && !allowed("lua/../../sample.lua"));
    }
}
