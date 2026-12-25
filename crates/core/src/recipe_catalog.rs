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
        let dependencies = recipe
            .dependencies
            .iter()
            .map(|dependency| match dependency {
                配方依賴::簡寫(id) => Ok(id.clone()),
                配方依賴::調用(_) => Err("首批名录含未核实的参数化依赖"),
            })
            .collect::<Result<Vec<_>, _>>()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_catalog_matches_the_pinned_first_scheme_and_dependencies() {
        let entries = bundled_candidates().unwrap();
        let luna = entries
            .iter()
            .find(|recipe| recipe.id == "luna-pinyin")
            .unwrap();
        assert_eq!(luna.dependencies, ["prelude", "essay"]);
        assert!(
            luna.provides
                .iter()
                .any(|item| item == "schema:luna_pinyin")
        );
        assert!(entries.iter().all(|recipe| recipe.revision.len() == 40));
    }
}
