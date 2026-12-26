//! 只读部署观察。编译产物相容与输入法运行时确认分别记录。

use crate::{
    config::{ConfigTarget, Frontend},
    config_yaml::{ConfigValue, compiled_value},
    frontend_discovery::Target,
};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

fn query(program: &str, args: &[&str]) -> Result<String, String> {
    let mut output = tempfile::tempfile().map_err(|_| "无法创建进程观察记录")?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|_| "无法读取进程观察记录")?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法查询当前运行实例")?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("运行实例查询失败".into()),
            Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("运行实例查询超时".into());
            }
        }
    }
    output
        .seek(SeekFrom::Start(0))
        .map_err(|_| "无法读取运行实例结果")?;
    let mut bytes = Vec::new();
    output
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取运行实例结果")?;
    if bytes.len() > 1024 * 1024 {
        return Err("运行实例结果超限".into());
    }
    String::from_utf8(bytes).map_err(|_| "运行实例结果编码无效".into())
}

fn matching_process(lines: &str, executable: &Path) -> bool {
    let candidates: Vec<_> = lines
        .lines()
        .map(|line| Path::new(line.trim()))
        .filter(|path| path.file_name().is_some_and(|name| name == "Squirrel"))
        .collect();
    candidates.as_slice() == [executable]
}

pub(crate) fn macos_account() -> Result<(String, PathBuf), String> {
    let uid = query("/usr/bin/id", &["-u"])?;
    let uid = uid.trim();
    if uid.is_empty() || !uid.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("无法核对当前用户".into());
    }
    let account = query("/usr/bin/dscacheutil", &["-q", "user", "-a", "uid", uid])?;
    let mut homes = account
        .lines()
        .filter_map(|line| line.strip_prefix("dir: "));
    let home = homes
        .next()
        .map(Path::new)
        .filter(|home| home.is_absolute())
        .ok_or("无法核对当前账号的主目录")?;
    if homes.next().is_some() {
        return Err("当前账号有多个主目录记录".into());
    }
    Ok((uid.into(), home.into()))
}

/// 只核对当前用户是否正在运行精确的鼠须管映像，不推断模块或引擎版本。
pub fn squirrel_running(target: &Target) -> Result<bool, String> {
    if target.frontend != Frontend::Squirrel || !cfg!(target_os = "macos") {
        return Err("此平台尚无已验证的运行实例查询".into());
    }
    let executable = fs::canonicalize(target.installation.join("Contents/MacOS/Squirrel"))
        .map_err(|_| "所选鼠须管程序不可访问")?;
    let (uid, home) = macos_account()?;
    let actual_user =
        fs::canonicalize(home.join("Library/Rime")).map_err(|_| "无法核对鼠须管用户目录")?;
    if fs::canonicalize(&target.user_dir).map_err(|_| "目标目录不可访问")? != actual_user {
        return Err("所选目录与鼠须管的当前用户目录不符".into());
    }
    let processes = query("/bin/ps", &["-U", &uid, "-ww", "-o", "comm="])?;
    Ok(matching_process(&processes, &executable))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    Pending,
    CompatibleArtifact,
    IncompatibleArtifact,
    TargetChanged,
}

struct Artifact {
    bytes: Vec<u8>,
    modified: SystemTime,
}

fn artifact(target: &ConfigTarget, filename: &str) -> Result<Option<Artifact>, String> {
    let root = target.directory();
    if fs::canonicalize(root).map_err(|_| "配置目录不可访问")? != root {
        return Err("配置目录身份变化".into());
    }
    let build = root.join("build");
    let path = build.join(filename);
    for checked in [&build, &path] {
        match fs::symlink_metadata(checked) {
            Ok(metadata) if metadata.is_symlink() => return Err("编译产物包含链接".into()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("编译产物不可访问".into()),
        }
    }
    let metadata = fs::metadata(&path).map_err(|_| "无法核对编译产物")?;
    if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
        return Err("编译产物类型或体积无效".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|_| "无法读取编译产物")?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("编译产物超过观察限制".into());
    }
    Ok(Some(Artifact {
        bytes,
        modified: metadata.modified().map_err(|_| "无法读取产物时间")?,
    }))
}

/// 生命周期由一次请求持有，调用方同时保留对应 DeploymentTicket。
pub struct BuildObservation {
    target: ConfigTarget,
    filename: String,
    before: Option<Artifact>,
    started: SystemTime,
    expected: BTreeMap<String, ConfigValue>,
}

impl BuildObservation {
    /// expected 必须来自同一目标已验证计划，包含方案 ID 和本次受影响的有效路径。
    pub fn capture(
        target: &ConfigTarget,
        expected: BTreeMap<String, ConfigValue>,
    ) -> Result<Self, String> {
        if expected.len() < 2
            || expected.len() > 256
            || expected.get("schema/schema_id") != Some(&ConfigValue::String(target.schema.clone()))
        {
            return Err("缺少同一方案的有效值验证范围".into());
        }
        let filename = format!("{}.schema.yaml", target.schema);
        Ok(Self {
            target: target.clone(),
            before: artifact(target, &filename)?,
            filename,
            started: SystemTime::now(),
            expected,
        })
    }

    /// 前端有效配置观察绑定 squirrel.yaml，不以方案编译产物代替前端样式。
    pub fn capture_squirrel(
        target: &ConfigTarget,
        expected: BTreeMap<String, ConfigValue>,
    ) -> Result<Self, String> {
        if target.frontend != Frontend::Squirrel
            || expected.is_empty()
            || expected.len() > 128
            || expected.keys().any(|path| !path.starts_with("style/"))
        {
            return Err("鼠须管样式观察范围无效".into());
        }
        Self::capture_frontend(target, expected)
    }

    /// 已核对的默认构建位置为用户目录下 build。
    /// 依据 librime 1.16.0 setup.cc 58–65，前端覆盖 staging_dir 时需另行适配。
    /// Weasel 0.17.4 与 IBus-Rime 57fba747 的部署分别提交对应 YAML 文件。
    pub fn capture_frontend(
        target: &ConfigTarget,
        expected: BTreeMap<String, ConfigValue>,
    ) -> Result<Self, String> {
        let filename = match target.frontend {
            Frontend::Squirrel => "squirrel.yaml",
            Frontend::Weasel => "weasel.yaml",
            Frontend::IBus => "ibus_rime.yaml",
            Frontend::Fcitx5 => return Err("Fcitx5 前端配置需要会话接口核对".into()),
        }
        .to_owned();
        if expected.is_empty()
            || expected.len() > 128
            || expected.keys().any(|path| {
                path.len() > 512
                    || path.split('/').any(|part| {
                        part.is_empty()
                            || !part
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
                    })
            })
        {
            return Err("前端有效值观察范围无效".into());
        }
        Ok(Self {
            target: target.clone(),
            before: artifact(target, &filename)?,
            filename,
            started: SystemTime::now(),
            expected,
        })
    }

    /// 相容产物仅证明本次观察到编译值匹配，运行态确认仍需前端证据。
    pub fn observe(&self, target: &ConfigTarget) -> Result<Observation, String> {
        if target != &self.target {
            return Ok(Observation::TargetChanged);
        }
        let Some(current) = artifact(target, &self.filename)? else {
            return Ok(Observation::Pending);
        };
        if current.modified < self.started
            || self
                .before
                .as_ref()
                .is_some_and(|before| before.bytes == current.bytes)
        {
            return Ok(Observation::Pending);
        }
        let Ok(yaml) = std::str::from_utf8(&current.bytes) else {
            return Ok(Observation::IncompatibleArtifact);
        };
        let matching = self.expected.iter().all(|(path, expected)| {
            compiled_value(yaml, path).ok().flatten().as_ref() == Some(expected)
        });
        Ok(if matching {
            Observation::CompatibleArtifact
        } else {
            Observation::IncompatibleArtifact
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_store::Store;

    fn write_artifact(path: &Path, yaml: &str, modified: SystemTime) {
        fs::write(path, yaml).unwrap();
        // 文件系统的时钟粒度可能比 SystemTime::now 粗，显式约定夹具的时间顺序。
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    #[test]
    fn process_identity_requires_exact_executable_path() {
        let path = Path::new("/Library/Input Methods/Squirrel.app/Contents/MacOS/Squirrel");
        assert!(matching_process(
            "/Library/Input Methods/Squirrel.app/Contents/MacOS/Squirrel\n",
            path
        ));
        assert!(!matching_process("/other/Squirrel\n", path));
        assert!(!matching_process(
            "/Library/Input Methods/Squirrel.app/Contents/MacOS/Squirrel\n/other/Squirrel\n",
            path
        ));
        assert!(!matching_process(
            "/Library/Input Methods/Squirrel.app/Contents/MacOS/Squirrel --reload\n",
            path
        ));
    }

    #[test]
    fn fresh_matching_artifact_stays_distinct_from_runtime_confirmation() {
        let temp = tempfile::tempdir().unwrap();
        let user = temp.path().join("user");
        fs::create_dir(&user).unwrap();
        let store = Store::open(&user, temp.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::IBus, "probe", "instance").unwrap();
        let expected = BTreeMap::from([
            (
                "schema/schema_id".into(),
                ConfigValue::String("probe".into()),
            ),
            ("menu/page_size".into(), ConfigValue::Integer(7)),
        ]);
        let observation = BuildObservation::capture(&target, expected).unwrap();
        assert_eq!(observation.observe(&target).unwrap(), Observation::Pending);
        fs::create_dir(user.join("build")).unwrap();
        let output = user.join("build/probe.schema.yaml");
        let matching = "schema:\n  schema_id: probe\nmenu:\n  page_size: 7\n";
        let fresh = observation.started + Duration::from_secs(2);
        write_artifact(
            &output,
            matching,
            observation.started - Duration::from_secs(2),
        );
        assert_eq!(observation.observe(&target).unwrap(), Observation::Pending);
        write_artifact(&output, matching, fresh);
        assert_eq!(
            observation.observe(&target).unwrap(),
            Observation::CompatibleArtifact
        );
        write_artifact(
            &output,
            "schema:\n  schema_id: probe\nmenu:\n  page_size: 8\n",
            fresh,
        );
        assert_eq!(
            observation.observe(&target).unwrap(),
            Observation::IncompatibleArtifact
        );
        let other = ConfigTarget::new(&store, Frontend::IBus, "probe", "other").unwrap();
        assert_eq!(
            observation.observe(&other).unwrap(),
            Observation::TargetChanged
        );
    }

    #[test]
    fn frontend_observation_reads_squirrel_style_artifact_only() {
        let temp = tempfile::tempdir().unwrap();
        let user = temp.path().join("user");
        fs::create_dir(&user).unwrap();
        let store = Store::open(&user, temp.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Squirrel, "probe", "instance").unwrap();
        let expected = BTreeMap::from([(
            "style/candidate_list_layout".into(),
            ConfigValue::String("linear".into()),
        )]);
        let observation = BuildObservation::capture_squirrel(&target, expected).unwrap();
        fs::create_dir(user.join("build")).unwrap();
        fs::write(
            user.join("build/probe.schema.yaml"),
            "style:\n  candidate_list_layout: linear\n",
        )
        .unwrap();
        assert_eq!(observation.observe(&target).unwrap(), Observation::Pending);
        write_artifact(
            &user.join("build/squirrel.yaml"),
            "style:\n  candidate_list_layout: linear\n",
            observation.started + Duration::from_secs(2),
        );
        assert_eq!(
            observation.observe(&target).unwrap(),
            Observation::CompatibleArtifact
        );
        let baseline = BuildObservation::capture_squirrel(
            &target,
            BTreeMap::from([(
                "style/candidate_list_layout".into(),
                ConfigValue::String("linear".into()),
            )]),
        )
        .unwrap();
        assert_eq!(baseline.observe(&target).unwrap(), Observation::Pending);
    }

    #[test]
    fn other_frontend_artifacts_are_bound_to_the_selected_frontend() {
        for (frontend, filename) in [
            (Frontend::Weasel, "weasel.yaml"),
            (Frontend::IBus, "ibus_rime.yaml"),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let user = temp.path().join("user");
            fs::create_dir(&user).unwrap();
            let store = Store::open(&user, temp.path().join("state")).unwrap();
            let target = ConfigTarget::new(&store, frontend, "probe", "instance").unwrap();
            let expected = BTreeMap::from([("style/font_point".into(), ConfigValue::Integer(16))]);
            let observation = BuildObservation::capture_frontend(&target, expected).unwrap();
            fs::create_dir(user.join("build")).unwrap();
            fs::write(
                user.join("build/squirrel.yaml"),
                "style:\n  font_point: 16\n",
            )
            .unwrap();
            assert_eq!(observation.observe(&target).unwrap(), Observation::Pending);
            let output = user.join("build").join(filename);
            let fresh = observation.started + Duration::from_secs(2);
            write_artifact(&output, "style:\n  font_point: 16\n", fresh);
            assert_eq!(
                observation.observe(&target).unwrap(),
                Observation::CompatibleArtifact
            );
            write_artifact(&output, "style:\n  font_point: 20\n", fresh);
            assert_eq!(
                observation.observe(&target).unwrap(),
                Observation::IncompatibleArtifact
            );
        }
    }

    #[test]
    fn session_config_and_invalid_observation_paths_require_their_own_adapter() {
        let temp = tempfile::tempdir().unwrap();
        let user = temp.path().join("user");
        fs::create_dir(&user).unwrap();
        let store = Store::open(&user, temp.path().join("state")).unwrap();
        let target = ConfigTarget::new(&store, Frontend::Fcitx5, "probe", "instance").unwrap();
        let expected = BTreeMap::from([("style/font_point".into(), ConfigValue::Integer(16))]);
        assert!(BuildObservation::capture_frontend(&target, expected).is_err());
        let target = ConfigTarget::new(&store, Frontend::Weasel, "probe", "instance").unwrap();
        assert!(BuildObservation::capture_frontend(&target, BTreeMap::new()).is_err());
        let invalid = BTreeMap::from([("style/../font_point".into(), ConfigValue::Integer(16))]);
        assert!(BuildObservation::capture_frontend(&target, invalid).is_err());
    }
}
