//! 사용자의 로그인 셸을 띄우는 터미널(PTY).

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use tting_task_manager_base::{AppError, AppResult};

use crate::process::kill_session;

/// 셸과 그 자식이 스스로 끝나기를 기다리는 시간.
const GRACE: Duration = Duration::from_secs(1);

/// 치던 글을 지우는 키. 명령을 대신 넣기 전에 보낸다.
/// Windows 는 Ctrl+End · Ctrl+Home 이다. Esc 는 바로 뒤의 글자와 합쳐져 Alt 단축키가 된다 (`agy` → Alt+A, `gy`).
pub const CLEAR_LINE: &str = if cfg!(windows) {
    "\x1b[1;5F\x1b[1;5H"
} else {
    "\x05\x15"
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// 사용자의 로그인 셸. Unix 는 계정에 적힌 셸을 로그인 셸로, Windows 는 PowerShell.
pub fn default_shell() -> Shell {
    #[cfg(unix)]
    {
        let program = login_shell()
            .or_else(|| std::env::var_os("SHELL").map(PathBuf::from))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("/bin/sh"));
        Shell {
            program,
            args: vec!["-l".into()],
        }
    }
    #[cfg(windows)]
    {
        let pwsh = crate::resolve_bin("pwsh");
        Shell {
            program: if pwsh.is_absolute() {
                pwsh
            } else {
                crate::resolve_bin("powershell")
            },
            args: vec!["-NoLogo".into()],
        }
    }
}

#[cfg(unix)]
fn login_shell() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let mut found = std::ptr::null_mut();
    // SAFETY: passwd 는 정수와 포인터뿐이라 0 으로 채워도 되고, 글은 `buf` 안에 있어 이 함수가 끝날 때까지 산다.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let rc = libc::getpwuid_r(
            libc::getuid(),
            &mut pw,
            buf.as_mut_ptr(),
            buf.len(),
            &mut found,
        );
        if rc != 0 || found.is_null() || pw.pw_shell.is_null() {
            return None;
        }
        let shell = std::ffi::CStr::from_ptr(pw.pw_shell);
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(shell.to_bytes())))
    }
}

/// GUI 로 띄운 앱은 로케일을 받지 못해 셸이 한글을 바이트로 깨뜨린다. 없을 때만 UTF-8 로케일을 준다.
fn missing_locale() -> Option<String> {
    let set = |k| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if cfg!(windows) || ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(set) {
        return None;
    }
    let own = crate::system_locale()
        .map(|l| format!("{}.UTF-8", l.replace('-', "_")))
        .filter(|l| Path::new("/usr/share/locale").join(l).is_dir());
    let common = if cfg!(target_os = "macos") {
        "en_US.UTF-8"
    } else {
        "C.UTF-8"
    };
    Some(own.unwrap_or_else(|| common.into()))
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub struct Pty {
    master: Mutex<Box<dyn MasterPty + Send>>,
    input: mpsc::Sender<Vec<u8>>,
    pid: u32,
}

pub type Output = Box<dyn Read + Send>;
/// 셸이 끝날 때까지 기다린 뒤 남은 자식을 끝내고 종료 코드를 돌려준다. 신호로 끝났으면 `None`.
pub type Wait = Box<dyn FnOnce() -> Option<i32> + Send>;

impl Pty {
    pub fn open(
        shell: &Shell,
        cwd: &Path,
        env: &[(&str, OsString)],
        cols: u16,
        rows: u16,
    ) -> AppResult<(Self, Output, Wait)> {
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(AppError::internal)?;
        let mut cmd = CommandBuilder::new(&shell.program);
        cmd.args(&shell.args);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if let Some(l) = missing_locale() {
            cmd.env("LANG", l);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = pair.slave.spawn_command(cmd).map_err(AppError::internal)?;
        // 이쪽이 쥔 slave 를 닫아야 셸이 끝났을 때 읽기가 끝난다.
        drop(pair.slave);
        let pid = child
            .process_id()
            .ok_or_else(|| AppError::internal("the shell has no process id"))?;
        let output = pair.master.try_clone_reader().map_err(AppError::internal)?;
        let mut writer = pair.master.take_writer().map_err(AppError::internal)?;

        // 받는 쪽이 읽지 않으면 쓰기가 멈춘다. 부르는 쪽이 멈추지 않게 따로 쓴다.
        let (input, queue) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for bytes in queue {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
        });
        let wait = Box::new(move || {
            let status = child.wait().ok();
            kill_session(pid, GRACE);
            status
                .filter(|s| s.signal().is_none())
                .map(|s| s.exit_code() as i32)
        });
        let pty = Self {
            master: Mutex::new(pair.master),
            input,
            pid,
        };
        Ok((pty, output, wait))
    }

    /// 셸이 끝났으면 버린다.
    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        let _ = self.input.send(bytes.into());
    }

    pub fn resize(&self, cols: u16, rows: u16) -> AppResult<()> {
        self.master
            .lock()
            .expect("pty lock")
            .resize(size(cols, rows))
            .map_err(AppError::internal)
    }

    /// 셸이 입력을 기다리는가. 다른 프로그램이 앞에 떠 있으면 거짓이다. Windows 는 알 수 없어 늘 참이다.
    pub fn at_prompt(&self) -> bool {
        #[cfg(unix)]
        {
            let front = self.master.lock().expect("pty lock").process_group_leader();
            front == Some(self.pid as i32)
        }
        #[cfg(windows)]
        true
    }

    /// 셸과 그 자식을 모두 끝낸다.
    pub fn close(&self) {
        kill_session(self.pid, GRACE);
    }
}
