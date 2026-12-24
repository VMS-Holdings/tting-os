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
        tree::made(pid).map(|t| t.to_string())
    }
}

/// [`kill_tree`] 가 프로세스에 마무리할 틈을 주지 않는가.
pub const KILL_IS_ABRUPT: bool = cfg!(windows);

/// 프로세스와 그 자식들을 끝낸다. Unix 는 그룹에 SIGTERM → `grace` 뒤 SIGKILL, Windows 는 바로 끝낸다.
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
        tree::kill(pid)
    }
}

/// 프로세스 하나: PID · 부모 PID · 시작한 때.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Proc {
    pid: u32,
    parent: u32,
    made: u64,
}

/// `known` 의 자식 가운데 아직 `known` 에 없는 것. 부모가 먼저 끝난 프로세스에는 옛 부모의 PID 가 그대로 남고,
/// 그 PID 는 다른 프로세스가 물려받는다. 부모보다 먼저 시작한 것은 진짜 자식이 아니다.
#[cfg(any(windows, test))]
fn new_children(known: &[Proc], all: &[Proc]) -> Vec<Proc> {
    let is_child = |p: &&Proc| {
        known
            .iter()
            .any(|k| k.pid == p.parent && k.made <= p.made && k.pid != p.pid)
    };
    all.iter()
        .filter(is_child)
        .filter(|p| !known.iter().any(|k| k.pid == p.pid))
        .copied()
        .collect()
}

/// `taskkill /T` 는 부모 PID 만 보고 남의 프로세스까지 끝낼 수 있어 쓰지 않는다.
#[cfg(windows)]
mod tree {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    use super::{AppError, AppResult, Proc, new_children};

    /// 끝내는 사이에 새로 뜬 자식을 다시 찾는 횟수
    const ROUNDS: usize = 5;
    const END_WITHIN_MS: u32 = 5_000;

    /// 쥐고 있는 동안에는 그 PID 를 다른 프로세스가 물려받지 못한다.
    struct Handle(HANDLE);

    impl Handle {
        fn open(pid: u32, access: u32) -> std::io::Result<Self> {
            // SAFETY: 실패하면 널이고, 얻은 핸들은 Drop 이 닫는다.
            let h = unsafe { OpenProcess(access, 0, pid) };
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self(h))
        }

        fn made(&self) -> Option<u64> {
            let zero = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut made, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
            // SAFETY: 살아 있는 핸들과 지역 값만 넘긴다.
            let ok =
                unsafe { GetProcessTimes(self.0, &mut made, &mut ended, &mut kernel, &mut user) };
            (ok != 0).then(|| u64::from(made.dwHighDateTime) << 32 | u64::from(made.dwLowDateTime))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: 이 값만 쥔 핸들이다.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub(super) fn made(pid: u32) -> Option<u64> {
        Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)
            .ok()?
            .made()
    }

    fn all() -> Vec<Proc> {
        let mut found = Vec::new();
        // SAFETY: 스냅숏 핸들은 여기서 닫고, 항목의 크기를 적어 넘긴다.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut e) != 0;
            while more {
                found.push((e.th32ProcessID, e.th32ParentProcessID));
                more = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        found
            .into_iter()
            .filter_map(|(pid, parent)| {
                let made = made(pid)?;
                Some(Proc { pid, parent, made })
            })
            .collect()
    }

    pub(super) fn kill(pid: u32) -> AppResult<()> {
        const ACCESS: u32 =
            PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        let root = match Handle::open(pid, ACCESS) {
            Ok(h) => h,
            // 이미 없다
            Err(e) if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) => return Ok(()),
            Err(e) => return Err(AppError::internal(e)),
        };
        let mut known = vec![Proc {
            pid,
            parent: 0,
            made: root.made().unwrap_or(u64::MAX),
        }];
        let mut held = vec![root];
        let mut ended = 0;
        for _ in 0..ROUNDS {
            // 부모를 끝내기 전에 자식을 찾는다
            let found = new_children(&known, &all());
            for h in &held[ended..] {
                // SAFETY: 살아 있는 핸들이다. 이미 끝났으면 실패할 뿐이다.
                unsafe { TerminateProcess(h.0, 1) };
            }
            ended = held.len();
            if found.is_empty() {
                break;
            }
            for p in found {
                if let Ok(h) = Handle::open(p.pid, ACCESS)
                    && h.made() == Some(p.made)
                {
                    held.push(h);
                    known.push(p);
                }
            }
        }
        for h in &held {
            // SAFETY: 위와 같다. 마지막 회차에 찾은 것까지 끝낸다.
            unsafe {
                TerminateProcess(h.0, 1);
                WaitForSingleObject(h.0, END_WITHIN_MS);
            }
        }
        Ok(())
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
    use super::{Proc, describe_exit, new_children, pid_alive, process_mark};

    #[test]
    fn a_process_older_than_its_parent_id_is_not_a_child() {
        let p = |pid, parent, made| Proc { pid, parent, made };
        let root = p(10, 1, 100);
        let (child, grandchild) = (p(11, 10, 101), p(12, 11, 102));
        // 부모가 끝난 뒤 그 PID(10)를 root 가 물려받았다
        let stranger = p(13, 10, 50);
        let all = [root, child, grandchild, stranger, p(0, 0, 0)];
        assert_eq!(new_children(&[root], &all), [child]);
        assert_eq!(new_children(&[root, child], &all), [grandchild]);
        assert!(new_children(&[root, child, grandchild], &all).is_empty());
    }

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
