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
pub const GIT_DOWNLOAD_FAILED: &str = "配方仓库下载失败";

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

pub struct RecipePlan {
    pub recipes: Vec<crate::recipe_catalog::RecipeCandidate>,
    pub files: Vec<PlannedFile>,
    /// 同一文件可能同时属于多个依赖，移除时逐个解除归属。
    pub owners: BTreeMap<String, BTreeSet<String>>,
}

/// Git 传输失败后的固定 HTTPS 数据下载路径，所有地址和摘要均来自已审阅名录。
pub fn download_reviewed_sources(id: &str, download: &Path) -> Result<(), String> {
    let recipes = crate::recipe_catalog::resolve(id)?;
    plain_path(download, "")?;
    if !download.is_dir()
        || fs::read_dir(download)
            .map_err(|_| "无法读取下载目录")?
            .next()
            .is_some()
    {
        return Err("下载工作区必须为空目录".into());
    }
    let mut requested = BTreeSet::new();
    let mut total = 0;
    let mut curl = curl::easy::Easy::new();
    let mut setup = || -> Result<(), curl::Error> {
        curl.follow_location(false)?;
        curl.connect_timeout(std::time::Duration::from_secs(10))?;
        curl.timeout(std::time::Duration::from_secs(40))?;
        curl.ssl_verify_peer(true)?;
        curl.ssl_verify_host(true)?;
        Ok(())
    };
    setup().map_err(|_| "无法初始化固定来源下载")?;
    for recipe in recipes {
        for &name in approved_files(recipe.id)? {
            if !requested.insert(name) || requested.len() > 32 {
                return Err("固定下载文件重复或数量超限".into());
            }
            let url = format!(
                "https://raw.githubusercontent.com/{}/{}/{}",
                recipe.repository, recipe.revision, name
            );
            curl.url(&url).map_err(|_| "固定配方下载地址无效")?;
            let mut bytes = Vec::new();
            {
                let mut transfer = curl.transfer();
                transfer
                    .write_function(|chunk| {
                        if bytes
                            .len()
                            .saturating_add(chunk.len())
                            .saturating_add(total)
                            > MAX_BYTES
                        {
                            return Ok(0);
                        }
                        bytes.extend_from_slice(chunk);
                        Ok(chunk.len())
                    })
                    .map_err(|_| "无法初始化资源接收")?;
                transfer
                    .perform()
                    .map_err(|_| "固定来源下载中断或超时，未修改目标")?;
            }
            if curl.response_code().map_err(|_| "无法核对下载状态")? != 200
                || !crate::recipe_catalog::reviewed_source(name, &bytes)
            {
                return Err("固定来源内容与已审阅摘要不一致".into());
            }
            total += bytes.len();
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(download.join(name))
                .map_err(|_| "无法创建下载资源副本")?;
            file.write_all(&bytes).map_err(|_| "下载资源副本写入失败")?;
        }
    }
    Ok(())
}

/// 仅对完整、精确匹配已审阅摘要的数据目录生成安装预览。
pub fn prepare_reviewed_sources(
    id: &str,
    directory: &Path,
    target: &Path,
    digest: impl Fn(&[u8]) -> String,
) -> Result<RecipePlan, String> {
    let recipes = crate::recipe_catalog::resolve(id)?;
    let mut expected = BTreeMap::new();
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut total = 0;
    for recipe in &recipes {
        for &name in approved_files(recipe.id)? {
            plain_path(directory, name)?;
            let bytes = read(&directory.join(name), MAX_BYTES - total)?;
            total += bytes.len();
            if !crate::recipe_catalog::reviewed_source(name, &bytes) {
                return Err("资源副本与已审阅摘要不一致".into());
            }
            expected.insert(name.to_string(), digest(&bytes));
            owners
                .entry(name.to_string())
                .or_default()
                .insert(recipe.id.to_string());
        }
    }
    let staged = prepare_local(directory, &expected, target, digest)?;
    Ok(RecipePlan {
        recipes,
        files: staged.files,
        owners,
    })
}

fn approved_files(id: &str) -> Result<&'static [&'static str], String> {
    match id {
        "prelude" => Ok(&[
            "default.yaml",
            "key_bindings.yaml",
            "punctuation.yaml",
            "symbols.yaml",
        ]),
        "essay" => Ok(&["essay.txt"]),
        "stroke" => Ok(&["stroke.schema.yaml", "stroke.dict.yaml"]),
        "luna-pinyin" => Ok(&[
            "luna_pinyin.dict.yaml",
            "luna_pinyin.schema.yaml",
            "luna_pinyin_fluency.schema.yaml",
            "luna_pinyin_simp.schema.yaml",
            "luna_pinyin_tw.schema.yaml",
            "luna_quanpin.schema.yaml",
            "pinyin.yaml",
        ]),
        _ => Err("配方尚未核定可安装文件".into()),
    }
}

/// 下载发生在私有临时目录，仅读取固定提交内已经核定的普通数据文件。
/// 网络失败或 worker 被终止时，不产生目标目录写入，也不执行仓库脚本。
pub fn prepare_download(
    id: &str,
    target: &Path,
    digest: impl Fn(&[u8]) -> String,
) -> Result<RecipePlan, String> {
    let download = tempfile::tempdir().map_err(|_| "无法创建下载工作区")?;
    let checkouts = download_checkouts(id, download.path())?;
    prepare_checkouts(id, &checkouts, target, digest)
}

/// download 为父进程创建的全新私有目录。该操作只获取配方，不接触目标目录。
/// 父进程负责超时终止 worker，并在回收后删除此目录。
pub fn download_checkouts(
    id: &str,
    download: &Path,
) -> Result<BTreeMap<String, std::path::PathBuf>, String> {
    let recipes = crate::recipe_catalog::resolve(id)?;
    plain_path(download, "")?;
    if !download.is_dir()
        || fs::read_dir(download)
            .map_err(|_| "无法读取下载目录")?
            .next()
            .is_some()
    {
        return Err("下载工作区必须为空目录".into());
    }
    let cards = recipes
        .iter()
        .map(|recipe| recipe.repository.parse())
        .collect::<Result<Vec<rime_plum::配方名片>, _>>()
        .map_err(|_| "已核定配方来源格式无效")?;
    rime_plum::下載配方包(&cards, download, &rime_plum::下載參數::default())
        .map_err(|_| GIT_DOWNLOAD_FAILED)?;
    let mut checkouts = BTreeMap::new();
    for recipe in &recipes {
        checkouts.insert(recipe.id.to_string(), download.join(recipe.repository));
    }
    Ok(checkouts)
}

/// 本地缓存和离线测试使用同一提交、文件范围及摘要校验。
/// checkout 必须是包含名录中固定提交的 Git 仓库，工作树修改不会进入计划。
pub fn prepare_checkouts(
    id: &str,
    checkouts: &BTreeMap<String, std::path::PathBuf>,
    target: &Path,
    digest: impl Fn(&[u8]) -> String,
) -> Result<RecipePlan, String> {
    let recipes = crate::recipe_catalog::resolve(id)?;
    let plan = prepare_resolved_checkouts(recipes, checkouts, target, digest)?;
    if plan
        .files
        .iter()
        .any(|file| !crate::recipe_catalog::reviewed_source(&file.path, &file.after))
    {
        return Err("固定来源内容与已审阅摘要不一致".into());
    }
    Ok(plan)
}

fn prepare_resolved_checkouts(
    recipes: Vec<crate::recipe_catalog::RecipeCandidate>,
    checkouts: &BTreeMap<String, std::path::PathBuf>,
    target: &Path,
    digest: impl Fn(&[u8]) -> String,
) -> Result<RecipePlan, String> {
    let workspace = tempfile::tempdir().map_err(|_| "无法创建资源副本")?;
    let mut expected = BTreeMap::new();
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut total = 0;
    for recipe in &recipes {
        let checkout = checkouts.get(recipe.id).ok_or("依赖尚未下载完整")?;
        let repo = git2::Repository::open(checkout).map_err(|_| "下载目录不是有效资源仓库")?;
        let revision = git2::Oid::from_str(recipe.revision).map_err(|_| "固定提交格式无效")?;
        let commit = repo
            .find_commit(revision)
            .map_err(|_| "未获取核定版本，安装计划未生成")?;
        let tree = commit.tree().map_err(|_| "无法读取固定提交内容")?;
        for &name in approved_files(recipe.id)? {
            let entry = tree
                .get_path(Path::new(name))
                .map_err(|_| "固定提交缺少核定资源")?;
            if entry.filemode() != 0o100644 {
                return Err("资源包含链接或可执行文件".into());
            }
            let blob = repo.find_blob(entry.id()).map_err(|_| "资源下载不完整")?;
            total += blob.size();
            if total > MAX_BYTES {
                return Err("资源超过暂存大小限制".into());
            }
            let bytes = blob.content();
            let checksum = digest(bytes);
            if let Some(previous) = expected.get(name) {
                if previous != &checksum
                    || fs::read(workspace.path().join(name)).map_err(|_| "无法核对共享资源")?
                        != bytes
                {
                    return Err("依赖包含内容不同的同名资源".into());
                }
            } else {
                fs::write(workspace.path().join(name), bytes).map_err(|_| "资源副本写入失败")?;
                expected.insert(name.to_string(), checksum);
            }
            owners
                .entry(name.to_string())
                .or_default()
                .insert(recipe.id.to_string());
        }
    }
    let staged = prepare_local(workspace.path(), &expected, target, digest)?;
    Ok(RecipePlan {
        recipes,
        files: staged.files,
        owners,
    })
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
        && (path.ends_with(".yaml")
            || path.ends_with(".gram")
            || matches!(path, "rime.lua" | "essay.txt"))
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
    fn fixed_tree_ignores_worktree_changes_and_failure_keeps_target() {
        let checkout = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(target.path().join("personal.userdb"), b"learning").unwrap();
        let repo = git2::Repository::init(checkout.path()).unwrap();
        for &name in approved_files("prelude").unwrap() {
            fs::write(checkout.path().join(name), b"original: true\n").unwrap();
        }
        let mut index = repo.index().unwrap();
        index
            .add_all(["*.yaml"], git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature =
            git2::Signature::new("fixture", "fixture@example.invalid", &git2::Time::new(0, 0))
                .unwrap();
        let oid = repo
            .commit(Some("HEAD"), &signature, &signature, "fixture", &tree, &[])
            .unwrap();
        let mut recipe = crate::recipe_catalog::resolve("prelude").unwrap().remove(0);
        // 固定提交来自本测试生成的仓库，不依赖远程网络和本机词库。
        recipe.revision = Box::leak(oid.to_string().into_boxed_str());
        fs::write(checkout.path().join("default.yaml"), b"tampered: true\n").unwrap();
        fs::write(checkout.path().join("install.sh"), b"exit 1\n").unwrap();
        let checkouts = BTreeMap::from([("prelude".into(), checkout.path().to_path_buf())]);
        let plan =
            prepare_resolved_checkouts(vec![recipe.clone()], &checkouts, target.path(), digest)
                .unwrap();
        assert_eq!(plan.files.len(), 4);
        assert!(
            plan.files
                .iter()
                .all(|file| file.after == b"original: true\n")
        );
        assert_eq!(
            plan.owners["default.yaml"],
            BTreeSet::from(["prelude".to_string()])
        );
        assert!(!target.path().join("default.yaml").exists());
        assert!(
            prepare_resolved_checkouts(vec![recipe], &BTreeMap::new(), target.path(), digest)
                .is_err()
        );
        assert_eq!(
            fs::read(target.path().join("personal.userdb")).unwrap(),
            b"learning"
        );
        assert!(!target.path().join("default.yaml").exists());
    }

    #[test]
    fn unknown_recipe_and_incomplete_download_do_not_produce_plan() {
        let target = tempfile::tempdir().unwrap();
        let checkouts = BTreeMap::new();
        assert!(prepare_checkouts("../unapproved", &checkouts, target.path(), digest).is_err());
        assert!(prepare_checkouts("luna-pinyin", &checkouts, target.path(), digest).is_err());
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
    }

    #[test]
    fn pinned_download_stages_first_scheme_with_dependencies_when_enabled() {
        if std::env::var_os("RIME_GUI_TEST_DOWNLOAD").is_none() {
            return;
        }
        let target = tempfile::tempdir().unwrap();
        let plan = prepare_download("luna-pinyin", target.path(), digest).unwrap();
        assert_eq!(plan.recipes.len(), 4);
        assert_eq!(plan.files.len(), 14);
        assert_eq!(plan.owners["essay.txt"], BTreeSet::from(["essay".into()]));
        assert!(plan.files.iter().all(|file| file.before.is_none()));
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
    }

    #[test]
    fn reviewed_http_payload_is_complete_and_tampering_or_scripts_block_plan() {
        let Some(root) = std::env::var_os("RIME_GUI_TEST_REVIEWED_DIR") else {
            return;
        };
        let package = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let root = Path::new(&root);
        let source = crate::recipe_catalog::resolve("luna-pinyin").unwrap();
        for recipe in &source {
            for &name in approved_files(recipe.id).unwrap() {
                fs::copy(root.join(name), package.path().join(name)).unwrap();
            }
        }
        let plan =
            prepare_reviewed_sources("luna-pinyin", package.path(), target.path(), digest).unwrap();
        assert_eq!(plan.files.len(), 14);
        assert_eq!(plan.recipes.len(), 4);
        fs::write(package.path().join("install.sh"), b"exit 1").unwrap();
        assert!(
            prepare_reviewed_sources("luna-pinyin", package.path(), target.path(), digest).is_err()
        );
        fs::remove_file(package.path().join("install.sh")).unwrap();
        fs::write(package.path().join("default.yaml"), b"injected: true").unwrap();
        assert!(
            prepare_reviewed_sources("luna-pinyin", package.path(), target.path(), digest).is_err()
        );
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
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
