//! 首批配方来源核对。版本引用由资源事务独立核验，名录浏览不下载或写入目标。

use rime_plum::{配方依賴, 配方名片, 配方名錄};

pub const PLUM_VERSION: &str = "0.4.0";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipeCandidate {
    pub id: &'static str,
    pub repository: &'static str,
    pub revision: &'static str,
    pub license: &'static str,
    pub dependencies: Vec<String>,
    pub provides: Vec<String>,
}

pub fn bundled_candidates() -> Result<Vec<RecipeCandidate>, &'static str> {
    let catalog = 配方名錄::內置默認();
    [
        (
            "prelude",
            "rime/rime-prelude",
            "f84155789a78912f7b7dada7549618a7146345b7",
        ),
        (
            "essay",
            "rime/rime-essay",
            "231c194e114d0cdd33cb8efb436d31faac55b8bc",
        ),
        (
            "stroke",
            "rime/rime-stroke",
            "f82e1d854e8bed022a743e6bbdeb798b6193ce07",
        ),
        (
            "luna-pinyin",
            "rime/rime-luna-pinyin",
            "f37b542c8cc41e79682e5e3040154ce6e3f17ff8",
        ),
    ]
    .into_iter()
    .map(|(id, repository, revision)| {
        let recipe = catalog.recipes.get(id).ok_or("内置名录缺少已核实配方")?;
        let card: 配方名片 = recipe
            .source
            .as_deref()
            .ok_or("配方来源待核实")?
            .parse()
            .map_err(|_| "配方来源格式无效")?;
        if card.to_string() != repository {
            return Err("配方来源变化，等待重新核验");
        }
        let mut dependencies = recipe
            .dependencies
            .iter()
            .map(|dependency| match dependency {
                配方依賴::簡寫(id) => Ok(id.clone()),
                配方依賴::調用(_) => Err("首批名录含未核实的参数化依赖"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        // 上游名录省略方案内的必需反查词典，这里补齐已经核定的依赖。
        if id == "luna-pinyin" && !dependencies.iter().any(|item| item == "stroke") {
            dependencies.push("stroke".into());
        }
        Ok(RecipeCandidate {
            id,
            repository,
            revision,
            license: "LGPL-3.0",
            dependencies,
            provides: recipe.provides.clone(),
        })
    })
    .collect()
}

/// 只解析已经核定来源的首批配方，依赖先于使用者返回。
pub fn resolve(id: &str) -> Result<Vec<RecipeCandidate>, String> {
    fn visit(
        id: &str,
        catalog: &[RecipeCandidate],
        visiting: &mut std::collections::BTreeSet<String>,
        result: &mut Vec<RecipeCandidate>,
    ) -> Result<(), String> {
        if result.iter().any(|recipe| recipe.id == id) {
            return Ok(());
        }
        if !visiting.insert(id.into()) {
            return Err("配方依赖形成循环".into());
        }
        let recipe = catalog
            .iter()
            .find(|recipe| recipe.id == id)
            .ok_or("配方不在已核定名录中")?;
        for dependency in &recipe.dependencies {
            visit(dependency, catalog, visiting, result)?;
        }
        visiting.remove(id);
        result.push(recipe.clone());
        Ok(())
    }
    let catalog = bundled_candidates()?;
    let mut result = Vec::new();
    visit(
        id,
        &catalog,
        &mut std::collections::BTreeSet::new(),
        &mut result,
    )?;
    Ok(result)
}

// 固定提交的数据文件经逐项审阅，SHA-256 同时绑定文件名和原始字节。
// 原文包含系统内置 script_translator、可选补丁和 URL 正则，这些文本仅对下表原始内容放行。
const REVIEWED_SOURCES: &[(&str, &str)] = &[
    (
        "stroke.schema.yaml",
        "06f680cf7c9d9a69948681ee25e9f6aeccfde4d8d590f93e179d4c4b3caee879",
    ),
    (
        "stroke.dict.yaml",
        "b3e93dce89c185f45c3d6e189b86b3a8626913352cc85e1094c786579a665791",
    ),
    (
        "default.yaml",
        "dc8df4f766185579d1d8b0a68447fc823d422f5d6d6cce605305e1a5515678b9",
    ),
    (
        "essay.txt",
        "ac9888ed1c3f874b07b1f7e2da1097cc31ad7bfc8b06a6fdf595a62db1f8b72b",
    ),
    (
        "key_bindings.yaml",
        "ee2476598b4cae89068b823868196eb07b5f72007a600814fe5804b39008b3ed",
    ),
    (
        "luna_pinyin.dict.yaml",
        "c58691039241a9e361c829b44bca28275e46bb27b75c0fdeaad68defc4e10396",
    ),
    (
        "luna_pinyin.schema.yaml",
        "668b4d4957e4cc8f9cea32ed3f08f0ecf4a7be8cdba058700507487bd96dd5c7",
    ),
    (
        "luna_pinyin_fluency.schema.yaml",
        "5430a576b6780a068e37f83f541a6e9d1eff59be233e3a02a193aee1b102bb51",
    ),
    (
        "luna_pinyin_simp.schema.yaml",
        "403cf4c6abffe5fc6c1cec072b0142304ccd9ff032fef0cfffcc020ef2eb06ee",
    ),
    (
        "luna_pinyin_tw.schema.yaml",
        "4e4bfc32f1884506242e21aa89cb22696c58cc27711d7f14e00541e5fa108fcb",
    ),
    (
        "luna_quanpin.schema.yaml",
        "1d2bc8f0a62179f149f6449185ed787f761e8f53c304e5e11a78461b9a8d7999",
    ),
    (
        "pinyin.yaml",
        "caa220b05172bf35775db07fed6ead7719c742e6139232d9797040dbe65f746c",
    ),
    (
        "punctuation.yaml",
        "d6f89592149098f0a2d0ed3e5c83f49adb6226cdf1d967b0bc0d293f4e5c496a",
    ),
    (
        "symbols.yaml",
        "6d08969525bd66c67abf1791c99928079356bd0e673386c49c1959d2a52fdbba",
    ),
];

pub(crate) fn reviewed_source(name: &str, bytes: &[u8]) -> bool {
    use sha2::{Digest, Sha256};
    let Some((_, expected)) = REVIEWED_SOURCES.iter().find(|(file, _)| *file == name) else {
        return false;
    };
    format!("{:x}", Sha256::digest(bytes)) == *expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_sources_require_the_exact_filename_and_bytes() {
        assert!(!reviewed_source("default.yaml", b""));
        assert!(!reviewed_source("unknown.yaml", b"config_version: '1.0'"));
        let Some(root) = std::env::var_os("RIME_GUI_TEST_REVIEWED_DIR") else {
            return;
        };
        for (name, _) in REVIEWED_SOURCES {
            let mut bytes = std::fs::read(std::path::Path::new(&root).join(name)).unwrap();
            assert!(reviewed_source(name, &bytes), "{name}");
            assert!(!reviewed_source(&format!("elsewhere/{name}"), &bytes));
            bytes.push(b'\n');
            assert!(!reviewed_source(name, &bytes));
        }
    }

    #[test]
    fn upstream_catalog_matches_the_pinned_first_scheme_and_dependencies() {
        let entries = bundled_candidates().unwrap();
        let luna = entries
            .iter()
            .find(|recipe| recipe.id == "luna-pinyin")
            .unwrap();
        assert_eq!(luna.dependencies, ["prelude", "essay", "stroke"]);
        assert!(
            luna.provides
                .iter()
                .any(|item| item == "schema:luna_pinyin")
        );
        assert!(entries.iter().all(|recipe| recipe.revision.len() == 40));
        assert_eq!(
            resolve("luna-pinyin")
                .unwrap()
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            ["prelude", "essay", "stroke", "luna-pinyin"]
        );
        assert!(resolve("unapproved").is_err());
    }
}
