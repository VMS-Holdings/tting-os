//! OS 차이를 한곳에 가둔다. 다른 크레이트는 `cfg(target_os)` · `cfg(unix)` · `cfg(windows)` 를 쓰지 않는다.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use tting_task_manager_base::{AppError, AppResult};

#[cfg(feature = "ax")]
pub mod ax;
mod desktop_app;
mod display;
mod focus;
mod keys;
mod local;
mod machine;
#[cfg(feature = "mic")]
mod mic;
mod process;
#[cfg(feature = "pty")]
pub mod pty;
pub mod sandbox;
mod teams;

pub use desktop_app::{DesktopApp, has_desktop_app};
pub use display::prefer_x11_on_wayland;
pub use focus::{FIXED_WINDOW_RESIZES, activate_app, front_app, is_front};
#[cfg(target_os = "macos")]
pub use focus::{set_window_height, window_seen};
pub use keys::{HoldKeys, escape_down, hold_keys};
pub use local::{LocalListener, LocalStream, connect_local, local_endpoint};
pub use machine::{Machine, computer_name, device_id, machine};
#[cfg(feature = "mic")]
pub use mic::mic_allowed;
pub use process::{
    KILL_IS_ABRUPT, describe_exit, kill_tree, pid_alive, prepare_command, prepare_tokio_command,
    process_mark, shutdown_signal, spawn_detached,
};
pub use teams::{TEAMS_DIR_ENV, open_teams, teams_dir, teams_dir_override};

/// 앱 식별자. 키 저장소 service · 자동 시작 항목 · URL 스킴이 이 이름을 쓴다.
pub const APP_ID: &str = "ai.tting.task-manager";

pub const HOME_ENV: &str = "TTING_HOME";

/// 키 저장소 항목 하나에 담을 수 있는 값 길이(UTF-16 단위). Windows Credential Manager 는 2560바이트를 UTF-16 으로 센다.
#[cfg(target_os = "windows")]
pub const CREDENTIAL_MAX_UTF16: Option<usize> = Some(1280);
#[cfg(not(target_os = "windows"))]
pub const CREDENTIAL_MAX_UTF16: Option<usize> = None;

/// 비밀 묶음을 OS 키 저장소 대신 `~/.tting/data` 의 암호화 파일에 둔다.
/// macOS 는 Team ID 없는 앱의 키체인 항목을 빌드의 cdhash 에 묶어 릴리스마다 허락 창을 띄운다.
pub const SECRETS_IN_FILE: bool = cfg!(target_os = "macos");

/// 업데이트를 설치하려면 앱이 먼저 끝나야 하는가. Windows 는 돌고 있는 실행 파일을 바꿀 수 없다.
pub const UPDATE_ENDS_THE_APP: bool = cfg!(windows);

/// 셋업 폴더 `~/.tting` (Windows `%USERPROFILE%\.tting`).
pub fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(h);
    }
    user_home().join(".tting")
}

/// 사용자의 홈 폴더.
pub fn user_home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// OS 의 다운로드 폴더. 폴더가 없으면 `None`.
pub fn downloads_dir() -> Option<PathBuf> {
    dirs::download_dir().filter(|d| d.is_dir())
}

/// 에이전트 CLI 들의 홈을 시험 홈으로 바꾼다.
pub const AGENT_HOME_ENV: &str = "TTING_TASK_MANAGER_AGENT_HOME";

/// 시험 홈(`TTING_TASK_MANAGER_AGENT_HOME`)이 있으면 그 폴더.
pub fn agent_home_override() -> Option<PathBuf> {
    std::env::var_os(AGENT_HOME_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Claude Code 의 설정 폴더와 `.claude.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeHome {
    pub dir: PathBuf,
    pub json: PathBuf,
    /// `CLAUDE_CONFIG_DIR` 로 옮긴 폴더. Claude Code 는 이때 키체인 항목 이름에도 폴더 해시를 붙인다.
    pub custom: bool,
}

impl ClaudeHome {
    /// Claude Code 는 `CLAUDE_CONFIG_DIR` 이 있으면 설정 폴더와 `.claude.json` 을 둘 다 그 안에 둔다.
    pub fn at(home: &Path, config_dir: Option<PathBuf>) -> Self {
        match config_dir {
            Some(dir) => Self {
                json: dir.join(".claude.json"),
                dir,
                custom: true,
            },
            None => Self {
                dir: home.join(".claude"),
                json: home.join(".claude.json"),
                custom: false,
            },
        }
    }

    /// 이 프로세스의 것. 시험 홈이 있으면 그 아래만 본다.
    pub fn from_env() -> Self {
        if let Some(home) = agent_home_override() {
            return Self::at(&home, None);
        }
        let config_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Self::at(&user_home(), config_dir)
    }
}

pub fn is_dev_home() -> bool {
    std::env::var_os(HOME_ENV).is_some_and(|v| !v.is_empty())
}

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
            .join("tting-task-manager")
            .join("run")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        dirs::runtime_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("tting-task-manager")
    }
}

/// OS 언어 (BCP 47 그대로). 7개 언어로 맞추는 일은 i18n 이 한다.
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

pub fn open_url(url: &url::Url) -> AppResult<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::invalid(format!(
            "only http(s) URLs can be opened: {}",
            url.scheme()
        )));
    }
    open::that_detached(url.as_str()).map_err(AppError::internal)
}

pub fn reveal_in_file_manager(p: &Path) -> AppResult<()> {
    let target = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    open::that_detached(&target).map_err(AppError::internal)
}

/// `.js` 를 기본 앱으로 열면 스크립트가 돈다 (Windows Script Host).
pub const OPENING_JS_RUNS_IT: bool = cfg!(windows);

/// 실행 권한이 있는 보통 파일인가. Windows 는 권한 비트가 없어 확장자로만 가린다(`false`).
pub fn is_executable_file(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// 파일을 가리키는 심볼릭 링크를 만든다.
pub fn symlink_file(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// OS 의 폴더 고르기 창을 띄운다. 고르지 않고 닫으면 `None`. 창이 없는 환경(Linux 에 zenity 없음)도 `None`.
pub fn pick_folder() -> Option<PathBuf> {
    let (bin, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        (
            "/usr/bin/osascript",
            &["-e", "POSIX path of (choose folder)"],
        )
    } else if cfg!(windows) {
        (
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }",
            ],
        )
    } else {
        ("zenity", &["--file-selection", "--directory"])
    };
    let out = std::process::Command::new(bin).args(args).output().ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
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

/// 플러그인 `server.bin` 의 실제 파일 (Windows 는 `.exe` 를 붙인다).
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

/// GUI 로 띄운 앱은 사용자 셸의 PATH 를 못 받는다. OS 별 흔한 위치를 **뒤에** 붙인다.
pub fn user_path(existing: Option<&OsStr>) -> OsString {
    let mut parts: Vec<PathBuf> = match existing {
        Some(p) => std::env::split_paths(p).collect(),
        None => default_system_path(),
    };
    for d in extra_bin_dirs(dirs::home_dir().as_deref()) {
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

fn extra_bin_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = dirs::data_local_dir() {
            v.push(
                local
                    .join("Programs")
                    .join("tting-task-manager")
                    .join("bin"),
            );
            v.push(local.join("Microsoft").join("WindowsApps"));
            v.push(local.join("Microsoft").join("WinGet").join("Links"));
            v.push(local.join("agy").join("bin"));
            v.push(local.join("pnpm"));
        }
        if let Some(roaming) = dirs::config_dir() {
            v.push(roaming.join("npm"));
        }
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        v.push(pf.join("Git").join("cmd"));
        if let Some(h) = home {
            v.push(h.join(".local").join("bin"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(h) = home {
            v.push(h.join(".local").join("bin"));
        }
        v.push(PathBuf::from("/opt/homebrew/bin"));
        v.push(PathBuf::from("/usr/local/bin"));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(h) = home {
            v.push(h.join(".local").join("bin"));
        }
        v.push(PathBuf::from("/usr/local/bin"));
        v.push(PathBuf::from("/snap/bin"));
        v.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
    }
    // CLI 를 깔 때 셸 설정에만 PATH 를 더하는 자리
    if let Some(h) = home {
        v.push(h.join(".grok").join("bin"));
        v.push(h.join(".bun").join("bin"));
    }
    #[cfg(unix)]
    if let Some(h) = home {
        v.push(h.join(".npm-global/bin"));
        let pnpm = h.join(if cfg!(target_os = "macos") {
            "Library/pnpm"
        } else {
            ".local/share/pnpm"
        });
        v.push(pnpm.join("bin"));
        v.push(pnpm);
        v.extend(node_bins(&h.join(".nvm/versions/node")));
    }
    // mise · asdf 는 셸 설정에서만 PATH 에 든다. 같은 이름의 shim 이 다른 설치를 가리지 않게 맨 뒤에 둔다.
    #[cfg(unix)]
    if let Some(h) = home {
        v.push(h.join(".local/share/mise/shims"));
        v.push(h.join(".asdf/shims"));
        v.extend(node_bins(&h.join(".local/share/mise/installs/node")));
    }
    v
}

/// mise · nvm 으로 깐 node 마다의 `bin`, 새 버전부터. mise 의 shim 은 전역 버전이 없으면 프로젝트 폴더 밖에서 실패하지만,
/// 뒤에 이 폴더들이 있으면 여기서 찾는다. 프로젝트가 정한 버전은 앞에 있는 shim 이 그대로 고른다.
#[cfg(unix)]
fn node_bins(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        // `22` · `lts` 같은 이름은 실제 버전을 가리키는 링크다
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name();
            let name = name.to_str()?;
            let numbers = name.strip_prefix('v').unwrap_or(name).split('.');
            let version: Result<Vec<u32>, _> = numbers.map(str::parse).collect();
            Some((version.ok()?, e.path().join("bin")))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, bin)| bin).collect()
}

fn is_shim_dir(dir: &Path) -> bool {
    dir.ends_with("mise/shims") || dir.ends_with(".asdf/shims")
}

fn is_mise_node_bin(dir: &Path) -> bool {
    dir.ends_with("bin")
        && dir
            .ancestors()
            .nth(2)
            .is_some_and(|d| d.ends_with("mise/installs/node"))
}

/// 홈 폴더에서 mise 가 이 도구의 버전을 고를 수 있는가 (전역 버전이 있다).
fn mise_picks(shim: &Path) -> bool {
    let (Ok(mise), Some(name)) = (std::fs::canonicalize(shim), shim.file_name()) else {
        return false;
    };
    let mut cmd = std::process::Command::new(mise);
    cmd.arg("which").arg(name);
    if let Some(home) = dirs::home_dir() {
        cmd.current_dir(home);
    }
    cmd.output().is_ok_and(|o| o.status.success())
}

/// PATH 에서 실행 파일을 찾는다. 못 찾으면 이름 그대로.
/// Windows 는 `.exe` · `.cmd` 를 먼저 본다: npm 은 같은 폴더에 확장자 없는 sh 스크립트도 두는데 Windows 는 그것을 실행하지 못한다.
/// shim 은 다른 설치가 없을 때만 쓴다. mise 가 전역 버전을 모르면 shim 이 실패하므로 node 폴더의 실물을 바로 쓴다.
pub fn resolve_bin(name: &str) -> PathBuf {
    find_bin(name, &user_path(std::env::var_os("PATH").as_deref()))
}

fn find_bin(name: &str, path: &OsStr) -> PathBuf {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ""]
    } else {
        &[""]
    };
    let (shims, rest): (Vec<PathBuf>, Vec<PathBuf>) =
        std::env::split_paths(path).partition(|d| is_shim_dir(d));
    let (node_bins, dirs): (Vec<PathBuf>, Vec<PathBuf>) =
        rest.into_iter().partition(|d| is_mise_node_bin(d));
    let first = |dirs: &[PathBuf]| {
        dirs.iter()
            .flat_map(|d| exts.iter().map(move |ext| d.join(format!("{name}{ext}"))))
            .find(|p| p.is_file())
    };
    first(&dirs)
        .or_else(|| match (first(&shims), first(&node_bins)) {
            (Some(shim), Some(real)) => Some(if mise_picks(&shim) { shim } else { real }),
            (shim, real) => shim.or(real),
        })
        .unwrap_or_else(|| PathBuf::from(name))
}

/// 이 폴더에 쓸 수 있는가. Windows 는 권한 비트로 알 수 없어 `true` 로 둔다.
pub fn can_write(dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::CString::new(dir.as_os_str().as_bytes())
            .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK) } == 0)
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        true
    }
}

/// 다른 앱의 설정에 적어 두는 명령 한 줄. 앱을 지운 뒤에는 조용히 아무 일도 하지 않는다.
pub fn shell_command(bin: &Path, args: &str) -> String {
    let bin = bin.to_string_lossy();
    if cfg!(windows) {
        return format!("\"{bin}\" {args}");
    }
    let quoted = format!("'{}'", bin.replace('\'', r"'\''"));
    format!("[ ! -x {quoted} ] || {quoted} {args}")
}

/// `std::fs::canonicalize` 와 같되 Windows 의 `\\?\C:\…` 를 `C:\…` 로 돌려준다. git 같은 다른 프로그램은 `\\?\` 경로를 못 읽는다.
/// 260자를 넘는 경로와 네트워크 경로(`\\?\UNC\…`)는 그대로 둔다.
pub fn canonicalize(p: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(p).map(|real| without_verbatim_prefix(real, cfg!(windows)))
}

fn without_verbatim_prefix(p: PathBuf, windows: bool) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if windows && rest.len() < 260 && rest.as_bytes().get(1) == Some(&b':') => {
            PathBuf::from(rest)
        }
        _ => p,
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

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

/// 코딩 에이전트 계정 사본을 OS 키체인(`security`)에 둘 수 있는가. 다른 OS 는 아직 정하지 않았다.
pub fn has_security_cli() -> bool {
    cfg!(target_os = "macos")
}

/// `#!` 스크립트를 바로 실행할 수 있는가. 가짜 엔진(셸 · 파이썬 스크립트)으로 도는 시험이 본다.
pub fn runs_shebang_scripts() -> bool {
    cfg!(unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_config_dir_holds_both_the_folder_and_the_json() {
        let home = Path::new("/u/jin");
        let plain = ClaudeHome::at(home, None);
        assert_eq!(
            (plain.dir.as_path(), plain.json.as_path(), plain.custom),
            (
                Path::new("/u/jin/.claude"),
                Path::new("/u/jin/.claude.json"),
                false
            )
        );
        let moved = ClaudeHome::at(home, Some(PathBuf::from("/w/claude")));
        assert_eq!(
            (moved.dir.as_path(), moved.json.as_path(), moved.custom),
            (
                Path::new("/w/claude"),
                Path::new("/w/claude/.claude.json"),
                true
            )
        );
    }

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

    #[cfg(unix)]
    #[test]
    fn tools_installed_with_mise_or_asdf_are_found_after_other_installs() {
        let home = tempfile::tempdir().unwrap();
        let fake = |dir: &str, name: &str| {
            let d = home.path().join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(name), "#!/bin/sh\n").unwrap();
            set_executable(&d.join(name)).unwrap();
            d.join(name)
        };
        let mise_gh = fake(".local/share/mise/shims", "shimmed-gh");
        let asdf_codex = fake(".asdf/shims", "shimmed-codex");
        let path = std::env::join_paths(extra_bin_dirs(Some(home.path()))).unwrap();
        assert_eq!(find_bin("shimmed-gh", &path), mise_gh);
        assert_eq!(find_bin("shimmed-codex", &path), asdf_codex);
        assert_eq!(
            find_bin("shimmed-none", &path),
            PathBuf::from("shimmed-none")
        );

        let own_gh = fake(".local/bin", "shimmed-gh");
        assert_eq!(find_bin("shimmed-gh", &path), own_gh);
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_under_mise_node_is_used_directly_from_the_newest_version_that_has_it() {
        let home = tempfile::tempdir().unwrap();
        let node = home.path().join(".local/share/mise/installs/node");
        let shims = home.path().join(".local/share/mise/shims");
        let put = |dir: PathBuf, name: &str| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), "").unwrap();
            dir.join(name)
        };
        let shim = put(shims.clone(), "tool-x");
        let path = || std::env::join_paths(extra_bin_dirs(Some(home.path()))).unwrap();
        assert_eq!(find_bin("tool-x", &path()), shim);

        put(node.join("9.11.0/bin"), "tool-x");
        let newest_with_it = put(node.join("20.19.0/bin"), "tool-x");
        put(node.join("22.23.1/bin"), "node");
        std::os::unix::fs::symlink(node.join("9.11.0"), node.join("lts")).unwrap();
        assert_eq!(find_bin("tool-x", &path()), newest_with_it);

        // 전역 버전이 있으면 mise 가 고르는 대로 shim 을 쓴다
        std::fs::write(
            &shim,
            "#!/bin/sh\n[ \"$1\" = which ] && [ \"$2\" = tool-x ]\n",
        )
        .unwrap();
        set_executable(&shim).unwrap();
        assert_eq!(find_bin("tool-x", &path()), shim);

        let dirs = extra_bin_dirs(Some(home.path()));
        let at = |d: PathBuf| dirs.iter().position(|x| *x == d).unwrap();
        assert!(at(shims) < at(node.join("22.23.1/bin")));
        assert!(at(node.join("22.23.1/bin")) < at(node.join("20.19.0/bin")));
        assert!(!dirs.contains(&node.join("lts/bin")));
    }

    #[cfg(unix)]
    #[test]
    fn clis_whose_folder_is_only_in_the_shell_settings_are_found() {
        let home = tempfile::tempdir().unwrap();
        let put = |dir: &str, name: &str| {
            let d = home.path().join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(name), "").unwrap();
            d.join(name)
        };
        let path = || std::env::join_paths(extra_bin_dirs(Some(home.path()))).unwrap();
        for dir in [".grok/bin", ".bun/bin", ".npm-global/bin"] {
            let name = format!("tool-in{}", dir.replace(['.', '/'], "-"));
            let at = put(dir, &name);
            assert_eq!(find_bin(&name, &path()), at);
        }
        put(".nvm/versions/node/v9.11.0/bin", "tool-y");
        let newest = put(".nvm/versions/node/v22.3.0/bin", "tool-y");
        assert_eq!(find_bin("tool-y", &path()), newest);
        let shim = put(".local/share/mise/shims", "tool-z");
        assert_eq!(find_bin("tool-z", &path()), shim);
        let own = put(".nvm/versions/node/v9.11.0/bin", "tool-z");
        assert_eq!(find_bin("tool-z", &path()), own);
    }

    #[cfg(windows)]
    #[test]
    fn npm_shims_are_run_through_their_cmd_file() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["tool-w", "tool-w.cmd", "tool-w.ps1"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let path = std::env::join_paths([dir.path()]).unwrap();
        let cmd = dir.path().join("tool-w.cmd");
        assert_eq!(find_bin("tool-w", &path), cmd);
        assert_eq!(find_bin(cmd.to_str().unwrap(), &path), cmd);
    }

    #[test]
    fn verbatim_drive_paths_lose_the_prefix_on_windows() {
        let strip = |s: &str, w| without_verbatim_prefix(PathBuf::from(s), w);
        assert_eq!(
            strip(r"\\?\C:\Users\a\code", true),
            PathBuf::from(r"C:\Users\a\code")
        );
        assert_eq!(
            strip(r"\\?\UNC\host\share", true),
            PathBuf::from(r"\\?\UNC\host\share")
        );
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(strip(&long, true), PathBuf::from(&long));
        assert_eq!(strip("/home/a/code", false), PathBuf::from("/home/a/code"));
        assert_eq!(strip(r"\\?\C:\x", false), PathBuf::from(r"\\?\C:\x"));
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
