//! Windows 의 터미널: 앱이 대신 넣는 명령이 PowerShell 에 그대로 들어간다.
#![cfg(windows)]

use std::ffi::OsString;
use std::io::Read;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use tting_task_manager_platform::pty::{CLEAR_LINE, Pty, Shell, default_shell};
use tting_task_manager_platform::resolve_bin;

const CURSOR_AT_HOME: &str = "\x1b[1;1R";

fn wait_for(rx: &Receiver<Vec<u8>>, want: &str) {
    let end = Instant::now() + Duration::from_secs(60);
    let mut text = String::new();
    while !text.contains(want) {
        let left = end.saturating_duration_since(Instant::now());
        let b = rx
            .recv_timeout(left)
            .unwrap_or_else(|_| panic!("no {want:?} in {text:?}"));
        text.push_str(&String::from_utf8_lossy(&b));
    }
}

fn types_the_whole_command(shell: &Shell) {
    let home = tempfile::tempdir().unwrap();
    let env: [(&str, OsString); 0] = [];
    let (pty, mut out, _wait) = Pty::open(shell, home.path(), &env, 120, 30).unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut b = [0u8; 4096];
        while let Ok(n @ 1..) = out.read(&mut b) {
            if tx.send(b[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    // ConPTY 는 커서 자리를 묻고 답을 받아야 셸을 띄운다. 앱에서는 xterm 이 답한다
    pty.write(CURSOR_AT_HOME);
    wait_for(&rx, "PS ");
    pty.write("function agy { 'signed' + '-in' }; 'defi' + 'ned'\r");
    wait_for(&rx, "defined");
    pty.write("half 'typed");
    pty.write(format!("{CLEAR_LINE}agy login\r"));
    wait_for(&rx, "signed-in");
    pty.close();
}

#[test]
fn a_command_replaces_a_half_typed_line_in_the_default_shell() {
    types_the_whole_command(&default_shell());
}

#[test]
fn a_command_replaces_a_half_typed_line_in_windows_powershell() {
    types_the_whole_command(&Shell {
        program: resolve_bin("powershell"),
        args: vec!["-NoLogo".into()],
    });
}
