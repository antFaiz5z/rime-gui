//! 小狼毫 0.17.4 部署前后的运行实例与本次子进程日志核验。

use serde::Deserialize;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    frontend_discovery::Target,
    frontend_installation::weasel::{EXPECTED_VERSION, registration_owns_target},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ServerInstance {
    process_id: u32,
    creation_ticks: u64,
}

#[derive(Deserialize)]
struct ServerRecord {
    process_id: u32,
    creation_ticks: u64,
    executable: PathBuf,
    user_dir: PathBuf,
    deployer_version: String,
}

fn verify_server(
    record: ServerRecord,
    executable: &Path,
    user_dir: &Path,
) -> Result<ServerInstance, String> {
    if record.deployer_version.strip_suffix(".0") != Some(EXPECTED_VERSION) {
        return Err("小狼毫部署器版本与所选官方安装登记不一致。".into());
    }
    let mismatch = || "当前会话运行的小狼毫与选中的安装或用户目录不一致。".to_owned();
    let expected_executable = fs::canonicalize(executable).map_err(|_| mismatch())?;
    let expected_user_dir = fs::canonicalize(user_dir).map_err(|_| mismatch())?;
    if record.process_id == 0
        || record.creation_ticks == 0
        || !record.executable.is_absolute()
        || !record.user_dir.is_absolute()
        || !expected_executable.is_file()
        || !expected_user_dir.is_dir()
        || fs::canonicalize(&record.executable).as_ref().ok() != Some(&expected_executable)
        || fs::canonicalize(&record.user_dir).as_ref().ok() != Some(&expected_user_dir)
    {
        return Err(mismatch());
    }
    Ok(ServerInstance {
        process_id: record.process_id,
        creation_ticks: record.creation_ticks,
    })
}

pub(super) fn bound_server(target: &Target) -> Result<ServerInstance, String> {
    if !registration_owns_target(target)? {
        return Err("无法核对所选小狼毫的官方版本登记、安装目录和用户目录。".into());
    }
    let executable = target.installation.join("WeaselServer.exe");
    super::ordinary_ancestors(&executable)?;
    let record = server_record()?.ok_or("无法确认当前 Windows 会话中有唯一的小狼毫运行实例。")?;
    verify_server(record, &executable, &target.user_dir)
}

// 部署器的管道按用户名命名。其他会话中同一账号的进程也可能接到请求。
// 使用当前 Windows 账号 SID 核对所有同名服务，验证相应的会话、启动时间与实际程序路径。
const SERVER_QUERY: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$sid = $identity.User.Value
$userName = $identity.Name.Split('\')[-1]
$session = (Get-Process -Id $PID).SessionId
$matchingPipe = @(foreach ($entry in (Get-CimInstance -ClassName Win32_Process -Filter "Name = 'WeaselServer.exe'")) {
    $owner = Invoke-CimMethod -InputObject $entry -MethodName GetOwnerSid
    if ($owner.ReturnValue -ne 0 -or [string]::IsNullOrEmpty($owner.Sid)) { throw 'process owner unavailable' }
    if ($owner.Sid -eq $sid) { @{ entry = $entry; own = $true }; continue }
    $account = Invoke-CimMethod -InputObject $entry -MethodName GetOwner
    if ($account.ReturnValue -ne 0 -or [string]::IsNullOrEmpty($account.User)) { throw 'process account unavailable' }
    if ($account.User -eq $userName) { @{ entry = $entry; own = $false } }
})
if ($matchingPipe.Count -ne 1 -or -not $matchingPipe[0].own -or $matchingPipe[0].entry.SessionId -ne $session) { 'null'; exit 0 }
$server = $matchingPipe[0].entry
if ([string]::IsNullOrEmpty($server.ExecutablePath) -or $null -eq $server.CreationDate) { throw 'process identity unavailable' }
$deployerPath = [IO.Path]::Combine([IO.Path]::GetDirectoryName($server.ExecutablePath), 'WeaselDeployer.exe')
$version = (Get-Item -LiteralPath $deployerPath).VersionInfo

# 小狼毫 0.17.4 用 MAX_PATH 宽字符缓冲区读取 HKCU REG_SZ，默认路径取继承的 AppData。
$registry = [Microsoft.Win32.RegistryKey]::OpenBaseKey('CurrentUser','Registry32')
$settings = $registry.OpenSubKey('Software\Rime\Weasel')
$dir = ''
if ($null -ne $settings -and $settings.GetValueNames() -contains 'RimeUserDir' -and $settings.GetValueKind('RimeUserDir') -eq 'String') {
    $raw = [string]$settings.GetValue('RimeUserDir')
    if ($raw.Length -lt 260) { $dir = $raw.Split([char]0)[0] }
}
if ([string]::IsNullOrEmpty($dir) -and -not [string]::IsNullOrEmpty($env:APPDATA)) {
    $dir = [IO.Path]::Combine($env:APPDATA, 'Rime')
}
if ([string]::IsNullOrEmpty($dir) -or $dir.Length -ge 260) { throw 'user directory unavailable' }
@{
    process_id = $server.ProcessId
    creation_ticks = $server.CreationDate.ToUniversalTime().Ticks
    executable = $server.ExecutablePath
    user_dir = $dir
    deployer_version = '{0}.{1}.{2}.{3}' -f $version.FileMajorPart, $version.FileMinorPart, $version.FileBuildPart, $version.FilePrivatePart
} | ConvertTo-Json -Compress
"#;

fn server_record() -> Result<Option<ServerRecord>, String> {
    let system = std::env::var_os("SystemRoot").ok_or("无法定位 Windows 系统工具。")?;
    let shell = PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut output = tempfile::tempfile().map_err(|_| "无法记录小狼毫进程核验结果。")?;
    let mut command = Command::new(shell);
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", SERVER_QUERY])
        .stdin(Stdio::null())
        .stdout(
            output
                .try_clone()
                .map_err(|_| "无法记录小狼毫进程核验结果。")?,
        )
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|_| "无法启动小狼毫进程核验。")?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("无法读取小狼毫进程身份，请确认当前账号有访问权限。".into()),
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                thread::sleep(Duration::from_millis(10));
            }
            status => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if matches!(status, Ok(None)) {
                    "小狼毫进程核验超时。".into()
                } else {
                    "无法读取小狼毫进程核验结果。".into()
                });
            }
        }
    }
    let mut bytes = Vec::new();
    output
        .seek(SeekFrom::Start(0))
        .and_then(|_| output.take(16_385).read_to_end(&mut bytes))
        .map_err(|_| "无法读取小狼毫进程核验结果。")?;
    if bytes.len() > 16_384 {
        return Err("小狼毫进程核验结果超限。".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "无法解析小狼毫进程核验结果。".into())
}

pub(super) fn compile_failure_in_log(log: &str) -> bool {
    log.lines().any(|line| {
        let Some((header, message)) = line.split_once("] ") else {
            return false;
        };
        let mut fields = header.split_whitespace();
        let (Some(severity), Some(_time), Some(thread), Some(site), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return false;
        };
        if !matches!(severity.len(), 5 | 9)
            || !severity.starts_with('E')
            || !severity.as_bytes()[1..].iter().all(u8::is_ascii_digit)
            || !thread.bytes().all(|byte| byte.is_ascii_digit())
        {
            return false;
        }
        let Some((source, number)) = site.rsplit_once(':') else {
            return false;
        };
        if number.parse::<u32>().is_err() {
            return false;
        }
        match source {
            "config_data.cc" => message.starts_with("Error parsing YAML"),
            "config_compiler.cc" => [
                "failed to merge tree: ",
                "invalid patch at ",
                "error applying patch to ",
            ]
            .iter()
            .any(|prefix| message.starts_with(prefix)),
            "deployment_tasks.cc" => {
                message.starts_with("invalid schema definition in ")
                    || (message.starts_with("dictionary '")
                        && message.ends_with(" failed to compile."))
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_server_requires_the_expected_image_and_user_directory() {
        let temp = tempfile::tempdir().unwrap();
        let expected = temp.path().join("WeaselServer.exe");
        let other = temp.path().join("other.exe");
        let user = temp.path().join("Rime");
        fs::write(&expected, b"server image").unwrap();
        fs::write(&other, b"other image").unwrap();
        fs::create_dir(&user).unwrap();
        let verify =
            |process_id, creation_ticks, executable: &Path, user_dir: &Path, version: &str| {
                verify_server(
                    ServerRecord {
                        process_id,
                        creation_ticks,
                        executable: executable.into(),
                        user_dir: user_dir.into(),
                        deployer_version: version.into(),
                    },
                    &expected,
                    &user,
                )
            };
        let version = "0.17.4.0";
        let original = verify(42, 100, &expected, &user, version).unwrap();
        assert_ne!(
            original,
            verify(42, 101, &expected, &user, version).unwrap()
        );
        assert_ne!(
            original,
            verify(43, 100, &expected, &user, version).unwrap()
        );
        assert!(verify(42, 0, &expected, &user, version).is_err());
        assert!(verify(42, 100, &other, &user, version).is_err());
        assert!(verify(42, 100, &expected, temp.path(), version).is_err());
        assert!(verify(42, 100, &expected, &user, "0.17.3.0").is_err());
        fs::remove_file(&expected).unwrap();
        assert!(verify(42, 100, &expected, &user, version).is_err());
    }

    #[test]
    fn child_log_requires_a_known_compiler_error() {
        assert!(compile_failure_in_log(
            "I20261228 10:00:00.000000  4321 weasel_deployer.cpp:100] reporting\r\nE20261228 10:00:01.000000  4321 config_data.cc:42] Error parsing YAML: unexpected token\r\n"
        ));
        assert!(compile_failure_in_log(
            "E1228 10:00:01.000000 4321 deployment_tasks.cc:357] dictionary 'sample' failed to compile."
        ));
        for line in [
            "W1228 10:00:01.000000 4321 config_data.cc:42] Error parsing YAML: unexpected token",
            "E1228 10:00:01.000000 4321 different.cc:42] Error parsing YAML: unexpected token",
            "E1228 10:00:01.000000 4321 config_data.cc:42] unrelated text mentions Error parsing YAML",
            "E1228 10:00:01.000000 4321 config_data.cc:42] Error opening file 'optional.yaml'.",
            "E1228 10:00:01.000000 4321 config_data.cc:bad] Error parsing YAML: unexpected token",
            "Error parsing YAML: unexpected token",
        ] {
            assert!(!compile_failure_in_log(line), "{line}");
        }
    }
}
