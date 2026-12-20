//! 자식 프로세스: 묶어 띄우기 · 트리째 끝내기 · 종료 신호.

use std::time::Duration;

#[cfg(windows)]
use tting_task_manager_base::AppError;
use tting_task_manager_base::AppResult;

/// 자식 프로세스를 띄우기 전에 부른다.
/// Unix 는 새 프로세스 그룹(트리째 끝낼 수 있게), Windows 는 콘솔 창을 띄우지 않는다.
pub fn prepare_command(cmd: &mut std::process::Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

/// 이 프로세스 대신 `program` 을 돌린다 (Unix 는 exec, Windows 는 기다렸다 같은 종료 코드로 끝낸다). 돌아오면 띄우지 못한 것이다.
pub fn run_in_place(
    program: &std::path::Path,
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> std::io::Error {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.exec()
    }
    #[cfg(windows)]
    {
        match cmd.status() {
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(e) => e,
        }
    }
}

pub fn prepare_tokio_command(cmd: &mut tokio::process::Command) {
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

/// 프로세스와 그 자식들을 끝낸다. Unix 는 그룹에 SIGTERM → `grace` 뒤 SIGKILL, Windows 는 `taskkill /T /F`.
pub fn kill_tree(pid: u32, grace: Duration) -> AppResult<()> {
    #[cfg(unix)]
    {
        let pgid = -(pid as i32);
        // SAFETY: kill(2) 는 신호만 보낸다. 없는 그룹이면 ESRCH 를 돌려줄 뿐이다.
        unsafe {
            libc::kill(pgid, libc::SIGTERM);
        }
        let until = std::time::Instant::now() + grace;
        while std::time::Instant::now() < until {
            // SAFETY: 신호 0 은 존재 여부만 본다.
            if unsafe { libc::kill(pgid, 0) } != 0 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // SAFETY: 위와 같다.
        unsafe {
            libc::kill(pgid, libc::SIGKILL);
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let _ = grace;
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        prepare_command(&mut cmd);
        let st = cmd.status().map_err(AppError::internal)?;
        if st.success() || st.code() == Some(128) {
            Ok(())
        } else {
            Err(AppError::internal(format!("taskkill failed: {st}")))
        }
    }
}

/// 터미널 세션에 든 프로세스를 모두 끝낸다. 셸은 작업마다 프로세스 그룹을 따로 만들어 [`kill_tree`] 로는 남는다.
/// SIGHUP → `grace` 뒤 SIGKILL. 스스로 세션을 떠난 데몬은 건드리지 않는다.
#[cfg(feature = "pty")]
pub(crate) fn kill_session(leader: u32, grace: Duration) {
    #[cfg(unix)]
    {
        let signal = |sig: i32| {
            for pid in session_members(leader) {
                // SAFETY: kill(2) 는 신호만 보낸다.
                unsafe { libc::kill(pid, sig) };
            }
        };
        signal(libc::SIGHUP);
        // 멈춰 둔 작업(Ctrl+Z)은 깨어나야 SIGHUP 을 받는다.
        signal(libc::SIGCONT);
        let started = std::time::Instant::now();
        while !session_members(leader).is_empty() && started.elapsed() < grace * 2 {
            if started.elapsed() >= grace {
                signal(libc::SIGKILL);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    #[cfg(windows)]
    {
        let _ = kill_tree(leader, grace);
    }
}

#[cfg(all(unix, feature = "pty"))]
fn session_members(leader: u32) -> Vec<i32> {
    let leader = leader as i32;
    let mut pids = all_pids();
    // SAFETY: getsid(2) 는 읽기만 한다. 없는 프로세스면 -1 이다.
    pids.retain(|p| *p > 1 && unsafe { libc::getsid(*p) } == leader);
    pids
}

#[cfg(all(target_os = "macos", feature = "pty"))]
fn all_pids() -> Vec<i32> {
    let mut pids = vec![0i32; 16 * 1024];
    let bytes = std::mem::size_of_val(pids.as_slice()) as i32;
    // SAFETY: 버퍼의 실제 크기를 함께 넘긴다.
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(n.max(0) as usize);
    pids
}

#[cfg(all(unix, not(target_os = "macos"), feature = "pty"))]
fn all_pids() -> Vec<i32> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

pub async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

/// 자식 프로세스가 끝난 까닭 한 줄. 종료 코드는 16진수도 적는다: Windows 에서 뜨다 실패하면 NTSTATUS(0xC0000xxx)다.
pub fn describe_exit(status: &std::process::ExitStatus) -> String {
    match status.code() {
        Some(c) => format!("exit code {c} / {:#x}", c as u32),
        None => status.to_string(),
    }
}

/// 프로세스가 돌고 있는가. 끝났지만 부모가 아직 거두지 않은 좀비는 돌지 않는 것으로 본다.
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: 신호 0 은 존재 여부만 본다.
        unsafe { libc::kill(pid as i32, 0) == 0 && !is_zombie(pid) }
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]);
        prepare_command(&mut cmd);
        cmd.output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
            .unwrap_or(false)
    }
}

/// `/proc/<pid>/stat` 의 상태 글자. 이름(`comm`)에 괄호 · 빈칸이 들 수 있어 마지막 `)` 뒤를 읽는다.
#[cfg(target_os = "linux")]
fn is_zombie(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| Some(s.rsplit_once(')')?.1.trim_start().starts_with('Z')))
        .unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn is_zombie(_pid: u32) -> bool {
    false
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_zombie_is_not_alive() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !is_zombie(pid) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!pid_alive(pid));
        child.wait().unwrap();
        assert!(!pid_alive(pid));
    }

    #[test]
    fn a_running_process_is_alive() {
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        assert!(pid_alive(child.id()));
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

#[cfg(test)]
mod exit_tests {
    use super::describe_exit;

    #[test]
    fn exit_codes_read_in_decimal_and_hex() {
        #[cfg(windows)]
        let status = std::process::Command::new("cmd")
            .args(["/c", "exit 3"])
            .status()
            .unwrap();
        #[cfg(not(windows))]
        let status = std::process::Command::new("sh")
            .args(["-c", "exit 3"])
            .status()
            .unwrap();
        assert_eq!(describe_exit(&status), "exit code 3 / 0x3");
    }
}
