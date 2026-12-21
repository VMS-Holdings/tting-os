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

/// 부르는 쪽이 어떻게 끝나도 함께 끝나지 않게 띄운다. Unix 는 새 세션이라 터미널 · 그룹 신호를 받지 않는다.
/// Windows 는 작업 개체(Job)에서도 떼어 보고, 허락되지 않으면 그 안에 둔다.
pub fn spawn_detached(cmd: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid(2) 는 fork 와 exec 사이에 불러도 되는 함수다.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd.spawn()
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        let base = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
        cmd.creation_flags(base | CREATE_BREAKAWAY_FROM_JOB);
        cmd.spawn().or_else(|_| {
            cmd.creation_flags(base);
            cmd.spawn()
        })
    }
}

/// 그 PID 의 프로세스가 시작한 때. 적어 둔 값과 같으면 같은 프로세스다 (PID 는 다시 쓰인다).
pub fn process_mark(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        // 22번째 칸 starttime. 이름(2번째 칸)에 빈칸이 들 수 있어 마지막 `)` 뒤에서 센다
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let start = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?;
        Some(start.to_string())
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let out = std::process::Command::new("/bin/ps")
            .args(["-o", "lstart=", "-p", &pid.to_string()])
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .output()
            .ok()?;
        let at = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!at.is_empty()).then_some(at)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut made, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: 얻은 핸들만 쓰고 바로 닫는다. 시각 넷은 이 함수의 지역 값이다.
        let ok = unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let ok = GetProcessTimes(h, &mut made, &mut ended, &mut kernel, &mut user);
            CloseHandle(h);
            ok
        };
        (ok != 0).then(|| format!("{}:{}", made.dwHighDateTime, made.dwLowDateTime))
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
        unsafe { libc::kill(pid as i32, 0) == 0 && !has_ended(pid) }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, GetLastError, WAIT_TIMEOUT,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: 얻은 핸들만 쓰고 바로 닫는다. 기다리는 시간은 0 이다.
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                // 열 권한이 없을 뿐 돌고 있다
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            // 끝난 프로세스도 누가 핸들을 쥐고 있으면 열린다. 끝났으면 곧바로 신호가 온다
            let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
            CloseHandle(h);
            running
        }
    }
}

/// 좀비이거나, 신호 0 으로 본 뒤 거둬져 `/proc/<pid>/stat` 이 없다.
/// 이름(`comm`)에 괄호 · 빈칸이 들 수 있어 상태 글자는 마지막 `)` 뒤에서 읽는다.
#[cfg(target_os = "linux")]
fn has_ended(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| Some(s.rsplit_once(')')?.1.trim_start().starts_with(['Z', 'X'])))
        .unwrap_or(true)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn has_ended(_pid: u32) -> bool {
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
        while !has_ended(pid) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!pid_alive(pid));
        child.wait().unwrap();
        assert!(!pid_alive(pid));
        assert!(has_ended(pid), "신호 0 으로 본 바로 뒤에 거둬진 때");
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
    use super::{describe_exit, pid_alive, process_mark};

    /// 핸들(`child`)을 쥐고 있어도 끝난 프로세스는 살아 있지 않다.
    #[test]
    fn an_ended_process_is_not_alive() {
        assert!(pid_alive(std::process::id()));
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        child.wait().unwrap();
        assert!(!pid_alive(child.id()));
    }

    #[test]
    fn a_process_keeps_its_mark_and_a_missing_one_has_none() {
        let me = std::process::id();
        let mark = process_mark(me);
        assert!(mark.is_some());
        assert_eq!(process_mark(me), mark);
        assert_eq!(process_mark(u32::MAX / 2), None);
    }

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
