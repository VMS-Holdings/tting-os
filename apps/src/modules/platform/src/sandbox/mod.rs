//! 플러그인 프로세스를 OS 샌드박스로 띄운다: macOS Seatbelt · Linux Landlock · Windows AppContainer.
//! 정한 폴더 밖 파일과 (허용하지 않았으면) 네트워크에 닿지 못한다. 시스템 라이브러리 · 글꼴 · 시간대만 따로 읽힌다.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use tting_task_manager_base::{AppError, AppResult};

mod appcontainer;
mod landlock;
mod seatbelt;

/// 샌드박스 하나의 허용 범위. 목록에 없는 경로는 읽지도 쓰지도 못한다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sandbox {
    /// 로그 · Windows AppContainer 프로필 이름. `[A-Za-z0-9._-]` 만 남긴다.
    pub name: String,
    /// 실행 파일을 띄울 수 있는 폴더(읽기 포함). 여기 밖의 실행 파일은 띄우지 못한다.
    pub exec: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    /// 읽기 · 쓰기 · 만들기 · 지우기.
    pub write: Vec<PathBuf>,
    /// 바깥 네트워크. 끄면 루프백도 막힌다.
    pub network: bool,
}

impl Sandbox {
    /// 심볼릭 링크를 푼 실제 경로로 바꾼다. Seatbelt · Landlock 은 실제 경로로 비교한다(macOS `/var` → `/private/var`).
    /// 아직 없는 경로는 있는 조상까지 풀고 나머지를 붙인다.
    pub fn resolved(&self) -> Sandbox {
        let all = |v: &[PathBuf]| {
            let mut out: Vec<PathBuf> = v.iter().map(|p| real_path(p)).collect();
            out.sort();
            out.dedup();
            out
        };
        Sandbox {
            name: self
                .name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect(),
            exec: all(&self.exec),
            read: all(&self.read),
            write: all(&self.write),
            network: self.network,
        }
    }
}

pub(crate) fn real_path(p: &Path) -> PathBuf {
    if let Ok(r) = std::fs::canonicalize(p) {
        return r;
    }
    match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) if parent != p => real_path(parent).join(name),
        _ => p.to_path_buf(),
    }
}

/// `program` 을 샌드박스 안에서 띄우는 명령. 인자 · 환경 · 표준 입출력은 받은 쪽이 더한다.
/// 샌드박스를 걸 수 없는 OS(아주 오래된 Linux 커널 등)에서는 경고를 남기고 그냥 띄운다.
pub fn command(program: &Path, sb: &Sandbox) -> AppResult<Command> {
    let sb = sb.resolved();
    if !program.is_file() {
        return Err(AppError::not_found(format!(
            "sandboxed program {} does not exist",
            program.display()
        )));
    }
    let program = real_path(program);
    if !sb.exec.iter().any(|d| program.starts_with(d)) {
        return Err(AppError::invalid(format!(
            "{} is outside the sandbox exec folders",
            program.display()
        )));
    }
    platform_command(&program, &sb)
}

#[cfg(target_os = "macos")]
fn platform_command(program: &Path, sb: &Sandbox) -> AppResult<Command> {
    let (profile, params) = seatbelt::profile(sb);
    let mut cmd = Command::new(seatbelt::SANDBOX_EXEC);
    cmd.arg("-p").arg(profile);
    for (k, v) in params {
        let mut d = OsString::from(format!("{k}="));
        d.push(v.as_os_str());
        cmd.arg("-D").arg(d);
    }
    cmd.arg("--").arg(program);
    Ok(cmd)
}

#[cfg(target_os = "linux")]
fn platform_command(program: &Path, sb: &Sandbox) -> AppResult<Command> {
    let mut cmd = Command::new(program);
    landlock::apply_on_exec(&mut cmd, sb)?;
    Ok(cmd)
}

#[cfg(target_os = "windows")]
fn platform_command(program: &Path, sb: &Sandbox) -> AppResult<Command> {
    let exe = match LAUNCHER.get() {
        Some(exe) => exe.clone(),
        None => std::env::current_exe().map_err(AppError::internal)?,
    };
    let mut cmd = Command::new(exe);
    cmd.args(launcher_args(program, sb));
    Ok(cmd)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn platform_command(program: &Path, _sb: &Sandbox) -> AppResult<Command> {
    Ok(Command::new(program))
}

/// 네트워크를 연 샌드박스에서 루프백(127.0.0.1)에도 닿는가. Windows AppContainer 는 네트워크를 열어도 루프백을 막는다.
pub const NETWORK_REACHES_LOOPBACK: bool = !cfg!(target_os = "windows");

/// 이 컴퓨터에서 샌드박스가 실제로 걸리는가.
pub fn is_enforced() -> bool {
    if cfg!(target_os = "linux") {
        landlock::abi() > 0
    } else {
        cfg!(any(target_os = "macos", target_os = "windows"))
    }
}

/// Windows 는 표준 라이브러리로 AppContainer 프로세스를 띄울 수 없어, 앱 실행 파일이 이 인자로 자기 자신을
/// 다시 띄워 AppContainer 안에서 대상을 실행한다. 앱 · CLI 의 `main` 맨 앞에서 부른다. 다른 OS 에서는 아무것도 하지 않는다.
pub fn run_launcher_if_requested() {
    #[cfg(target_os = "windows")]
    {
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        if args.first().is_some_and(|a| a == LAUNCH_FLAG) {
            let code = match parse_launcher_args(&args) {
                Some((program, rest, sb)) => appcontainer::launch(&program, &rest, &sb),
                None => 2,
            };
            std::process::exit(code);
        }
    }
}

const LAUNCH_FLAG: &str = "--tting-task-manager-sandbox-launch";

static LAUNCHER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Windows 에서 AppContainer 를 띄워 줄 실행 파일을 정한다. 기본은 지금 실행 파일이다.
/// [`run_launcher_if_requested`] 를 부르지 않는 실행 파일(시험 등)에서 쓴다. 처음 정한 것만 남는다.
pub fn use_launcher(exe: PathBuf) {
    let _ = LAUNCHER.set(exe);
}

/// `LAUNCH_FLAG <name> <0|1> (exec|read|write <경로>)* -- <program>` 뒤에 호출한 쪽이 인자를 덧붙인다.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn launcher_args(program: &Path, sb: &Sandbox) -> Vec<OsString> {
    let mut v: Vec<OsString> = vec![
        LAUNCH_FLAG.into(),
        sb.name.clone().into(),
        if sb.network { "1" } else { "0" }.into(),
    ];
    for (kind, list) in [("exec", &sb.exec), ("read", &sb.read), ("write", &sb.write)] {
        for p in list {
            v.push(kind.into());
            v.push(p.clone().into_os_string());
        }
    }
    v.push("--".into());
    v.push(program.as_os_str().to_owned());
    v
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_launcher_args(args: &[OsString]) -> Option<(PathBuf, Vec<OsString>, Sandbox)> {
    let mut it = args.iter();
    if it.next()? != LAUNCH_FLAG {
        return None;
    }
    let mut sb = Sandbox {
        name: it.next()?.to_str()?.to_string(),
        network: it.next()? == "1",
        ..Default::default()
    };
    loop {
        let kind = it.next()?;
        if kind == "--" {
            break;
        }
        let path = PathBuf::from(it.next()?);
        match kind.to_str()? {
            "exec" => sb.exec.push(path),
            "read" => sb.read.push(path),
            "write" => sb.write.push(path),
            _ => return None,
        }
    }
    let program = PathBuf::from(it.next()?);
    Some((program, it.cloned().collect(), sb))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sandbox {
        Sandbox {
            name: "tting-task-manager.plugin.hello".into(),
            exec: vec![PathBuf::from("/a b/bundle")],
            read: vec![PathBuf::from("/r")],
            write: vec![PathBuf::from("/w1"), PathBuf::from("/w2")],
            network: true,
        }
    }

    #[test]
    fn launcher_args_round_trip() {
        let sb = sample();
        let mut args = launcher_args(Path::new("/a b/bundle/bin/hello"), &sb);
        args.push("mcp".into());
        let (program, rest, back) = parse_launcher_args(&args).unwrap();
        assert_eq!(program, PathBuf::from("/a b/bundle/bin/hello"));
        assert_eq!(rest, vec![OsString::from("mcp")]);
        assert_eq!(back, sb);
        assert!(parse_launcher_args(&args[1..]).is_none());
    }

    #[test]
    fn resolved_keeps_missing_tails_and_cleans_name() {
        let d = tempfile::tempdir().unwrap();
        let sb = Sandbox {
            name: "x/../y z".into(),
            write: vec![d.path().join("not/yet")],
            ..Default::default()
        };
        let r = sb.resolved();
        assert_eq!(r.name, "x..yz");
        assert_eq!(
            r.write,
            vec![std::fs::canonicalize(d.path()).unwrap().join("not/yet")]
        );
    }

    #[test]
    fn program_outside_exec_folders_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("tool");
        std::fs::write(&bin, "").unwrap();
        let sb = Sandbox {
            exec: vec![d.path().join("bundle")],
            ..Default::default()
        };
        assert!(command(&bin, &sb).is_err());
        assert!(command(&d.path().join("missing"), &sb).is_err());
    }
}
