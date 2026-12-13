//! 자식 프로세스: 묶어 띄우기 · 트리째 끝내기 · 종료 신호.

use std::time::Duration;

#[cfg(windows)]
use tting_os_base::AppError;
use tting_os_base::AppResult;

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

/// `tokio::process::Command` 판.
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
            Err(AppError::internal(format!("taskkill 실패: {st}")))
        }
    }
}

/// Ctrl-C 또는 (Unix) SIGTERM 을 기다린다.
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

/// 그 PID 의 프로세스가 살아 있는가.
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: 신호 0 은 존재 여부만 본다.
        unsafe { libc::kill(pid as i32, 0) == 0 }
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
