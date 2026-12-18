//! 이 컴퓨터의 고유값과 이름 · 모델 · OS 버전.

use std::process::Command;
use std::sync::OnceLock;

use crate::prepare_command;

const CURRENT_VERSION: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// 읽지 못한 칸은 `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub platform: &'static str,
    pub name: Option<String>,
    pub model: Option<String>,
    pub os_version: Option<String>,
    pub arch: &'static str,
}

/// 이 기기의 고유값 (macOS IOPlatformUUID · Windows MachineGuid · Linux machine-id). 없으면 `None`.
pub fn device_id() -> Option<String> {
    if cfg!(target_os = "macos") {
        ioreg_uuid(&output(
            "/usr/sbin/ioreg",
            &["-rd1", "-c", "IOPlatformExpertDevice"],
        )?)
    } else if cfg!(windows) {
        reg_value(r"HKLM\SOFTWARE\Microsoft\Cryptography", "MachineGuid")
    } else {
        file("/etc/machine-id")
    }
}

/// 사용자가 붙인 이 컴퓨터의 이름. macOS 는 프로세스를 띄워 읽는다.
pub fn computer_name() -> Option<String> {
    if cfg!(target_os = "macos") {
        output("/usr/sbin/scutil", &["--get", "ComputerName"])
    } else if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok().and_then(filled)
    } else {
        file("/etc/machine-info")
            .and_then(|t| shell_var(&t, "PRETTY_HOSTNAME"))
            .or_else(|| file("/proc/sys/kernel/hostname"))
    }
}

/// 프로세스를 띄워 읽는다(모델은 처음 한 번만). 비동기 코드에서는 `spawn_blocking` 안에서 부른다.
pub fn machine() -> Machine {
    static MODEL: OnceLock<Option<String>> = OnceLock::new();
    let (platform, os_version) = if cfg!(target_os = "macos") {
        ("MACOS", output("/usr/bin/sw_vers", &["-productVersion"]))
    } else if cfg!(windows) {
        (
            "WINDOWS",
            windows_version(
                reg_value(CURRENT_VERSION, "DisplayVersion"),
                reg_value(CURRENT_VERSION, "CurrentBuild"),
            ),
        )
    } else {
        (
            "LINUX",
            file("/etc/os-release").and_then(|t| shell_var(&t, "PRETTY_NAME")),
        )
    };
    Machine {
        platform,
        name: computer_name(),
        model: MODEL.get_or_init(model).clone(),
        os_version,
        arch: match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x64",
            other => other,
        },
    }
}

fn model() -> Option<String> {
    if cfg!(target_os = "macos") {
        machine_name(&output(
            "/usr/sbin/system_profiler",
            &["-json", "SPHardwareDataType"],
        )?)
    } else if cfg!(windows) {
        reg_value(
            r"HKLM\HARDWARE\DESCRIPTION\System\BIOS",
            "SystemProductName",
        )
    } else {
        file("/sys/class/dmi/id/product_name")
    }
}

fn filled(s: String) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn file(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok().and_then(filled)
}

fn output(bin: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.args(args);
    prepare_command(&mut cmd);
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    filled(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn reg_value(key: &str, name: &str) -> Option<String> {
    let out = output("reg", &["query", key, "/v", name, "/reg:64"])?;
    reg_text(&out, name)
}

/// `reg query` 의 `    <이름>    REG_SZ    <값>` 줄.
fn reg_text(out: &str, name: &str) -> Option<String> {
    out.lines()
        .filter_map(|l| l.split_once("REG_SZ"))
        .find(|(n, _)| n.trim() == name)
        .and_then(|(_, v)| filled(v.into()))
}

fn ioreg_uuid(out: &str) -> Option<String> {
    out.lines()
        .find(|l| l.contains("IOPlatformUUID"))
        .and_then(|l| l.split('"').nth(3))
        .and_then(|v| filled(v.into()))
}

fn machine_name(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let name = v.pointer("/SPHardwareDataType/0/machine_name")?.as_str()?;
    filled(name.into())
}

fn windows_version(version: Option<String>, build: Option<String>) -> Option<String> {
    match (version, build) {
        (Some(v), Some(b)) => Some(format!("{v} ({b})")),
        (v, b) => v.or(b),
    }
}

/// `os-release` · `machine-info` 의 `KEY="값"` 줄.
fn shell_var(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .and_then(|(_, v)| filled(v.trim().trim_matches(['"', '\'']).into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_is_stable_where_secrets_use_it() {
        if crate::SECRETS_IN_FILE {
            let id = device_id().expect("device id");
            assert_eq!(device_id().as_deref(), Some(id.as_str()));
        }
    }

    #[test]
    fn this_machine_has_a_platform_and_an_arch() {
        let m = machine();
        assert!(["MACOS", "WINDOWS", "LINUX"].contains(&m.platform));
        assert!(!m.arch.is_empty());
        assert_eq!(m, machine());
    }

    #[test]
    fn macos_output() {
        let ioreg = "+-o J414cAP  <class IOPlatformExpertDevice>\n    {\n      \"IOPlatformSerialNumber\" = \"SERIAL\"\n      \"IOPlatformUUID\" = \"0000AAAA-0000-0000-0000-00000000BBBB\"\n    }\n";
        assert_eq!(
            ioreg_uuid(ioreg).as_deref(),
            Some("0000AAAA-0000-0000-0000-00000000BBBB")
        );
        let hw = r#"{"SPHardwareDataType": [{"_name": "hardware_overview", "machine_model": "Mac15,7", "machine_name": "MacBook Pro"}]}"#;
        assert_eq!(machine_name(hw).as_deref(), Some("MacBook Pro"));
        assert_eq!(machine_name("{}"), None);
    }

    #[test]
    fn windows_output() {
        let out = "\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\BIOS\r\n    SystemProductName    REG_SZ    XPS 13 9340\r\n\r\n";
        assert_eq!(
            reg_text(out, "SystemProductName").as_deref(),
            Some("XPS 13 9340")
        );
        assert_eq!(reg_text(out, "ProductName"), None);
        let s = |v: &str| Some(v.to_string());
        assert_eq!(
            windows_version(s("24H2"), s("26100")).as_deref(),
            Some("24H2 (26100)")
        );
        assert_eq!(windows_version(None, s("26100")).as_deref(), Some("26100"));
    }

    #[test]
    fn linux_files() {
        let os = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.3 LTS\"\nID=ubuntu\n";
        assert_eq!(
            shell_var(os, "PRETTY_NAME").as_deref(),
            Some("Ubuntu 24.04.3 LTS")
        );
        assert_eq!(shell_var("PRETTY_HOSTNAME=\"\"\n", "PRETTY_HOSTNAME"), None);
    }
}
