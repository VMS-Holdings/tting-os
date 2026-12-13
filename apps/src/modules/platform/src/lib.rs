//! OS 차이를 한곳에 가둔다 (설계서 07 §2). 다른 크레이트는 `cfg(target_os)` · `cfg(unix)` · `cfg(windows)` 를 쓰지 않는다.
//!
//! 경로 · 언어 · URL 열기 · 파일 권한 · PATH 보강 · 프로세스 트리 종료 · 종료 신호를 여기서만 다룬다.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tting_os_base::{AppError, AppResult};

mod process;

pub use process::{kill_tree, pid_alive, prepare_command, prepare_tokio_command, shutdown_signal};

/// 앱 식별자. 키 저장소 service · 자동 시작 항목 · URL 스킴이 이 이름을 쓴다.
pub const APP_ID: &str = "ai.tting.os";

/// `TTING_HOME` 은 개발 · 시험 전용 덮어쓰기다 (설계서 02 §1).
pub const HOME_ENV: &str = "TTING_HOME";

/// 셋업 폴더 `~/.tting` (Windows `%USERPROFILE%\.tting`).
pub fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(h);
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".tting")
}

/// `TTING_HOME` 으로 띄웠는가 (화면에 "개발 모드" 띠를 띄운다).
pub fn is_dev_home() -> bool {
    std::env::var_os(HOME_ENV).is_some_and(|v| !v.is_empty())
}

/// 소켓 · 잠금 파일 폴더.
pub fn runtime_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_ID)
            .join("run")
    }
    #[cfg(target_os = "windows")]
    {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("tting-os")
            .join("run")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        dirs::runtime_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("tting-os")
    }
}

/// OS 언어 (BCP 47 그대로). 7개 언어로 맞추는 일은 i18n 이 한다.
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// 기본 브라우저로 연다. http(s) 만 받는다.
pub fn open_url(url: &url::Url) -> AppResult<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::invalid(format!(
            "열 수 없는 주소입니다: {}",
            url.scheme()
        )));
    }
    open::that_detached(url.as_str()).map_err(AppError::internal)
}

/// 파일 관리자에서 연다 (Finder · 탐색기 · 파일 관리자).
pub fn reveal_in_file_manager(p: &Path) -> AppResult<()> {
    let target = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    open::that_detached(&target).map_err(AppError::internal)
}

/// 현재 사용자만 읽고 쓰게 한다. Unix 는 파일 0600 · 폴더 0700.
/// Windows 는 사용자 프로필 아래 파일이 기본으로 그 사용자에게만 열려 있어 따로 바꾸지 않는다.
pub fn set_private_permissions(p: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if p.is_dir() { 0o700 } else { 0o600 };
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
            .map_err(AppError::internal)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        Ok(())
    }
}

/// 실행 파일로 표시한다 (Unix 0755). Windows 는 확장자로 실행 여부가 정해진다.
pub fn set_executable(p: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))
            .map_err(AppError::internal)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        Ok(())
    }
}

/// 플러그인 `server.bin` 의 실제 파일 (Windows 는 `.exe` 를 붙인다, 04 §3).
pub fn plugin_bin(dir: &Path, bin: &str) -> PathBuf {
    let p = dir.join(bin);
    if cfg!(windows) && p.extension().is_none() {
        p.with_extension("exe")
    } else {
        p
    }
}

/// 경로 구분자 (플러그인 `host.paths_sep`).
pub const PATH_SEPARATOR: &str = if cfg!(windows) { "\\" } else { "/" };

/// PATH 구분자.
pub const PATH_SEP: char = if cfg!(windows) { ';' } else { ':' };

/// GUI 로 띄운 앱은 사용자 셸의 PATH 를 못 받는다. OS 별 흔한 위치를 **뒤에** 붙인다 (07 §6).
pub fn user_path(existing: Option<&OsStr>) -> OsString {
    let mut parts: Vec<PathBuf> = match existing {
        Some(p) => std::env::split_paths(p).collect(),
        None => default_system_path(),
    };
    for d in extra_bin_dirs() {
        if !parts.iter().any(|x| same_path(x, &d)) {
            parts.push(d);
        }
    }
    std::env::join_paths(parts).unwrap_or_default()
}

fn default_system_path() -> Vec<PathBuf> {
    if cfg!(windows) {
        vec![
            PathBuf::from(r"C:\Windows\System32"),
            PathBuf::from(r"C:\Windows"),
        ]
    } else {
        vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")]
    }
}

fn extra_bin_dirs() -> Vec<PathBuf> {
    let home = dirs::home_dir();
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = dirs::data_local_dir() {
            v.push(local.join("Programs").join("tting-os").join("bin"));
            v.push(local.join("Microsoft").join("WindowsApps"));
        }
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        v.push(pf.join("Git").join("cmd"));
        if let Some(h) = &home {
            v.push(h.join(".local").join("bin"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(h) = &home {
            v.push(h.join(".local").join("bin"));
        }
        v.push(PathBuf::from("/opt/homebrew/bin"));
        v.push(PathBuf::from("/usr/local/bin"));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(h) = &home {
            v.push(h.join(".local").join("bin"));
        }
        v.push(PathBuf::from("/usr/local/bin"));
        v.push(PathBuf::from("/snap/bin"));
    }
    v
}

/// PATH 에서 실행 파일을 찾는다 (Windows 는 `.exe` · `.cmd` 도 본다). 못 찾으면 이름 그대로.
pub fn resolve_bin(name: &str) -> PathBuf {
    let path = user_path(std::env::var_os("PATH").as_deref());
    let exts: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd"]
    } else {
        &[""]
    };
    for dir in std::env::split_paths(&path) {
        for ext in exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from(name)
}

/// 경로가 같은가. macOS · Windows 는 대소문자를 가리지 않는다.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// 이 컴퓨터의 플랫폼 이름 (플러그인 묶음 · 릴리스 자산 이름에 쓴다).
pub fn platform_name() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("linux", _) => "linux-x64",
        _ => "unknown",
    }
}

/// 코딩 에이전트 계정 사본을 OS 키체인(`security`)에 둘 수 있는가. 다른 OS 는 아직 정하지 않았다 (09 B3).
pub fn has_security_cli() -> bool {
    cfg!(target_os = "macos")
}

/// `#!` 스크립트를 바로 실행할 수 있는가. 가짜 엔진(셸 · 파이썬 스크립트)으로 도는 시험이 본다.
pub fn runs_shebang_scripts() -> bool {
    cfg!(unix)
}

/// 내장 Postgres 의 `LC_CTYPE` — 유니코드 글자를 글자로 분류하는 이 OS 의 로캘 이름.
pub fn pg_utf8_ctype() -> &'static str {
    if cfg!(windows) { "en-US" } else { "C.UTF-8" }
}

/// 사용자 터미널 안내용 셸 이름. 앱 내부 실행은 셸을 쓰지 않는다.
pub fn default_shell() -> &'static str {
    if cfg!(windows) { "powershell" } else { "sh" }
}

/// 종료 신호를 보낸 뒤 기다리는 시간의 기본값.
pub const DEFAULT_GRACE: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_path_appends_without_duplicates() {
        let first = default_system_path();
        let joined = std::env::join_paths(&first).unwrap();
        let out = user_path(Some(&joined));
        let parts: Vec<PathBuf> = std::env::split_paths(&out).collect();
        assert_eq!(&parts[..first.len()], &first[..]);
        let again = user_path(Some(&out));
        assert_eq!(out, again);
    }

    #[test]
    fn open_url_rejects_non_http() {
        let u = url::Url::parse("file:///etc/passwd").unwrap();
        assert!(open_url(&u).is_err());
    }

    #[test]
    fn platform_name_is_known() {
        assert_ne!(platform_name(), "unknown");
    }

    #[test]
    fn private_permissions_apply() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("s");
        std::fs::write(&f, "x").unwrap();
        set_private_permissions(&f).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(&f).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600);
        }
    }
}
