//! 首次提示标记属于应用资料档，准备状态始终从当前目标重新读取。
use super::{Workbench, WorkbenchWindow};
use rime_gui_core::{
    config_yaml::{compiled_value, patch_value},
    frontend_discovery::Target,
    scheme_selection::configured_ids,
};
use std::{fs, io::ErrorKind, path::Path};

fn claim_prompt(path: &Path) -> std::io::Result<bool> {
    fs::create_dir_all(path.parent().ok_or(ErrorKind::InvalidInput)?)?;
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => {
            file.sync_all()?;
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

pub(super) fn app_profile() -> Option<std::path::PathBuf> {
    let root = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(|home| std::path::PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| std::path::PathBuf::from(home).join(".local/state"))
            })
    };
    root.filter(|root| root.is_absolute())
        .map(|root| root.join("rime-gui"))
}

pub(super) fn first_prompt() -> bool {
    app_profile().is_some_and(|root| claim_prompt(&root.join("startup-shown")).unwrap_or(false))
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    let target = state.targets.version_target();
    let installation = if state.targets.loading {
        "正在检测安装实例"
    } else if target.is_some() {
        "已发现所选安装实例，渠道核验见管理安装"
    } else {
        "请选择安装实例，或从管理安装开始"
    };
    window.set_startup_input_guide(match target.map(|target| target.frontend) {
        Some(rime_gui_core::config::Frontend::Squirrel) => "https://support.apple.com/guide/mac-help/write-in-another-language-on-mac-mchlp1406/mac",
        Some(rime_gui_core::config::Frontend::Weasel) => "https://support.microsoft.com/en-us/windows/hardware/input-devices/manage-the-language-and-keyboard-input-layout-settings-in-windows",
        Some(rime_gui_core::config::Frontend::Fcitx5) => "https://fcitx-im.org/wiki/Setup_Fcitx_5/en",
        Some(rime_gui_core::config::Frontend::IBus) => "https://help.gnome.org/gnome-help/keyboard-layouts.html",
        None => "",
    }.into());
    window.set_startup_installation(installation.into());
    window.set_startup_target_key(
        target
            .map(|target| {
                format!(
                    "{}|{}|{}",
                    target.id,
                    target
                        .product_version
                        .as_ref()
                        .or(target.build_version.as_ref())
                        .map_or("", String::as_str),
                    target.user_dir.display(),
                )
            })
            .unwrap_or_default()
            .into(),
    );
    if !window.get_startup_open() {
        return;
    }
    let directory = target.map_or("尚未选择用户目录", |target| {
        if target.user_dir.is_dir() {
            "已定位用户目录，写入能力按当前任务核验"
        } else {
            "用户目录尚不可访问"
        }
    });
    window.set_startup_directory(directory.into());
    window.set_startup_preparation(
        target
            .map_or_else(
                || "请先选择安装实例，再核对方案。".into(),
                |target| {
                    inspect_schemes(target)
                        .unwrap_or_else(|reason| format!("方案状态待核对 · {reason}"))
                },
            )
            .into(),
    );
}

fn bounded_source(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|_| "配置文件不可读取")?;
    if !file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() <= 1024 * 1024)
    {
        return Err("配置文件体积或类型待核对".into());
    }
    let mut text = String::new();
    file.take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|_| "配置格式待核对")?;
    if text.len() > 1024 * 1024 {
        return Err("配置文件过大".into());
    }
    Ok(text)
}

fn inspect_schemes(target: &Target) -> Result<String, String> {
    let custom = target.user_dir.join("default.custom.yaml");
    let override_list = if custom.exists() {
        patch_value(&bounded_source(&custom)?, "schema_list")
            .map_err(|_| "方案覆盖结构需要高级核对")?
    } else {
        None
    };
    let configured = match override_list {
        Some(value) => value,
        None => {
            let local = target.user_dir.join("default.yaml");
            let source = if local.is_file() {
                local
            } else {
                target
                    .shared_dir
                    .as_ref()
                    .ok_or("未找到共享配置目录")?
                    .join("default.yaml")
            };
            compiled_value(&bounded_source(&source)?, "schema_list")
                .map_err(|_| "方案清单无法解析")?
                .ok_or("尚未保存方案启用清单")?
        }
    };
    let ids = configured_ids(&configured)?;
    if ids.is_empty() {
        return Ok("尚未保存启用方案，请到方案页选择。".into());
    }
    let installed = ids
        .iter()
        .filter(|id| {
            id.len() <= 128
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                && (target.user_dir.join(format!("{id}.schema.yaml")).is_file()
                    || target
                        .shared_dir
                        .as_ref()
                        .is_some_and(|root| root.join(format!("{id}.schema.yaml")).is_file()))
        })
        .count();
    if ids.len() > 64 {
        return Err("方案数量超出本次核对范围".into());
    }
    let mut budget = 64;
    let dependencies = ids
        .iter()
        .map(|id| {
            declared_dependencies(
                target,
                id,
                &mut std::collections::BTreeSet::new(),
                &mut budget,
            )
        })
        .collect::<Result<Vec<_>, _>>();
    let dependency_status = match dependencies {
        Ok(_) => "声明的方案依赖已定位；编译、词典及兼容性待核对".to_owned(),
        Err(reason) => format!("方案依赖待核对 · {reason}"),
    };
    Ok(format!(
        "已保存启用 {} 个方案，其中 {} 个可定位源文件。{dependency_status}。",
        ids.len(),
        installed
    ))
}

fn valid_schema_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn declared_dependencies(
    target: &Target,
    id: &str,
    visiting: &mut std::collections::BTreeSet<String>,
    budget: &mut usize,
) -> Result<(), String> {
    if !valid_schema_id(id) {
        return Err("方案标识需要高级核对".into());
    }
    if *budget == 0 || visiting.len() >= 16 {
        return Err("方案依赖超出核对范围".into());
    }
    *budget -= 1;
    if !visiting.insert(id.into()) {
        return Err(format!("方案 {id} 存在循环依赖"));
    }
    let user = target.user_dir.join(format!("{id}.schema.yaml"));
    let path = if user.is_file() {
        user
    } else {
        target
            .shared_dir
            .as_ref()
            .ok_or_else(|| format!("缺少方案 {id}"))?
            .join(format!("{id}.schema.yaml"))
    };
    let text = bounded_source(&path).map_err(|_| format!("方案 {id} 不可读取"))?;
    let mut dependencies = compiled_value(&text, "schema/dependencies")
        .map_err(|_| format!("方案 {id} 的依赖格式待核对"))?;
    let custom = target.user_dir.join(format!("{id}.custom.yaml"));
    if custom.exists()
        && let Some(value) = patch_value(&bounded_source(&custom)?, "schema/dependencies")
            .map_err(|_| format!("方案 {id} 的依赖覆盖待核对"))?
    {
        dependencies = Some(value);
    }
    match dependencies {
        Some(rime_gui_core::config_yaml::ConfigValue::List(rows)) => {
            for row in rows {
                let rime_gui_core::config_yaml::ConfigValue::String(dependency) = row else {
                    return Err(format!("方案 {id} 的依赖标识格式待核对"));
                };
                declared_dependencies(target, &dependency, visiting, budget)?;
            }
        }
        Some(rime_gui_core::config_yaml::ConfigValue::EmptyList) | None => {}
        _ => return Err(format!("方案 {id} 的依赖不是列表")),
    }
    visiting.remove(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_claim_is_persistent_and_independent_of_preparation() {
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("profile/startup-shown");
        assert!(claim_prompt(&marker).unwrap());
        assert!(!claim_prompt(&marker).unwrap());
        assert!(claim_prompt(&root.path().join("another/startup-shown")).unwrap());
    }
    #[test]
    fn saved_schema_override_reports_installed_and_missing_resources() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        fs::create_dir(&user).unwrap();
        fs::write(
            user.join("default.yaml"),
            "schema_list:\n  - schema: base\n",
        )
        .unwrap();
        fs::write(
            user.join("default.custom.yaml"),
            "patch:\n  schema_list:\n    - schema: chosen\n    - schema: missing\n",
        )
        .unwrap();
        fs::write(
            user.join("chosen.schema.yaml"),
            "schema:\n  schema_id: chosen\n",
        )
        .unwrap();
        let target = Target {
            id: "fixture".into(),
            frontend: rime_gui_core::config::Frontend::Squirrel,
            installation: root.path().join("Squirrel.app"),
            user_dir: user.clone(),
            shared_dir: None,
            tool: None,
            product_version: None,
            build_version: None,
            compiled_engine_version: None,
            module_files: Vec::new(),
            evidence: "fixture".into(),
            runtime_confirmed: false,
        };
        let message = inspect_schemes(&target).unwrap();
        assert!(message.contains("已保存启用 2"));
        assert!(message.contains("1 个可定位"));
        assert!(message.contains("方案依赖待核对"));
        fs::write(
            user.join("default.custom.yaml"),
            "patch:\n  schema_list: []\n",
        )
        .unwrap();
        assert!(inspect_schemes(&target).unwrap().contains("尚未保存启用"));
        fs::write(
            user.join("chosen.schema.yaml"),
            "schema:\n  dependencies:\n    - missing\n",
        )
        .unwrap();
        assert!(
            declared_dependencies(&target, "chosen", &mut Default::default(), &mut 64)
                .unwrap_err()
                .contains("缺少方案 missing")
        );
        fs::write(
            user.join("missing.schema.yaml"),
            "schema:\n  dependencies:\n    - chosen\n",
        )
        .unwrap();
        assert!(
            declared_dependencies(&target, "chosen", &mut Default::default(), &mut 64)
                .unwrap_err()
                .contains("循环")
        );
        fs::write(
            user.join("missing.schema.yaml"),
            "schema:\n  dependencies: []\n",
        )
        .unwrap();
        assert!(declared_dependencies(&target, "chosen", &mut Default::default(), &mut 64).is_ok());
        assert!(declared_dependencies(&target, "chosen", &mut Default::default(), &mut 1).is_err());
    }
}
