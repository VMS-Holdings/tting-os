//! 터미널. 사용자의 셸 설정을 읽지 않게 `/bin/sh` 를 임시 홈에서 띄운다.
#![cfg(unix)]

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use tting_task_manager_platform::pid_alive;
use tting_task_manager_platform::pty::{CLEAR_LINE, Output, Pty, Shell, Wait, default_shell};

fn open(home: &Path) -> (Pty, Screen, Wait) {
    let sh = Shell {
        program: "/bin/sh".into(),
        args: vec![],
    };
    let env = [
        ("HOME", home.as_os_str().to_owned()),
        ("PS1", "ready> ".into()),
        ("ENV", "".into()),
        ("LC_ALL", "en_US.UTF-8".into()),
    ];
    let (pty, out, wait) = Pty::open(&sh, home, &env, 80, 24).unwrap();
    let mut s = Screen::new(out);
    s.until("ready> ");
    (pty, s, wait)
}

struct Screen {
    text: String,
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
}

impl Screen {
    fn new(mut out: Output) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n @ 1..) = out.read(&mut b) {
                if tx.send(b[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            text: String::new(),
            rx,
        }
    }

    /// `want` 가 나올 때까지 읽고, 그때까지 나온 글을 돌려준다.
    fn until(&mut self, want: &str) -> String {
        let end = Instant::now() + Duration::from_secs(10);
        while !self.text.contains(want) {
            let left = end.saturating_duration_since(Instant::now());
            let b = self
                .rx
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("no {want:?} in {:?}", self.text));
            self.text.push_str(&String::from_utf8_lossy(&b));
        }
        std::mem::take(&mut self.text)
    }
}

/// 끊김 신호를 무시하는 작업을 뒤에서 돌린다. 작업마다 프로세스 그룹이 따로다.
fn background_job(pty: &Pty, s: &mut Screen) -> u32 {
    pty.write("set -m; nohup sleep 600 >/dev/null 2>&1 & J=$!\r");
    pty.write("echo \"job=$J.\"\r");
    let out = s.until(".\r");
    let pid = out
        .rsplit("job=")
        .next()
        .and_then(|t| t.split('.').next()?.parse().ok())
        .unwrap_or_else(|| panic!("{out}"));
    assert!(pid_alive(pid));
    pid
}

fn gone(pid: u32) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while pid_alive(pid) {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn runs_commands_in_the_given_folder_and_reports_the_exit_code() {
    let home = tempfile::tempdir().unwrap();
    let (pty, mut s, wait) = open(home.path());
    pty.write("echo \"[$TERM]\" '한글'; pwd\r");
    let out = s.until(home.path().file_name().unwrap().to_str().unwrap());
    assert!(out.contains("[xterm-256color] 한글"), "{out}");
    pty.write("exit 7\r");
    assert_eq!(wait(), Some(7));
}

#[test]
fn a_new_size_reaches_the_shell() {
    let home = tempfile::tempdir().unwrap();
    let (pty, mut s, _wait) = open(home.path());
    // 줄 편집 중인 셸은 1×1 로 바뀌었다는 신호를 받으면 앞의 크기로 되돌린다(바쁜 CI 에서 보임)
    pty.write("set +o emacs; set +o vi\r");
    s.until("ready> ");
    size_becomes(&pty, &mut s, "\n24 80\r");
    pty.resize(132, 43).unwrap();
    size_becomes(&pty, &mut s, "\n43 132\r");
    // 0 은 프로그램이 나누다 죽는 크기다
    pty.resize(0, 0).unwrap();
    size_becomes(&pty, &mut s, "\n1 1\r");
    pty.close();
}

/// `stty size` 가 `want` 를 말할 때까지 묻는다. 바쁜 CI 에서는 바꾼 크기가 바로 다음 명령에 보이지 않기도 했다.
/// 끝은 계산한 값으로 안다: 입력 메아리에는 없고, 한 칸 너비에서 글자마다 줄이 바뀌는 프롬프트와 달리 그대로 나온다.
fn size_becomes(pty: &Pty, s: &mut Screen, want: &str) {
    let mut seen = String::new();
    for _ in 0..20 {
        pty.write("stty size; echo \"=$((40 + 2))=\"\r");
        seen = s.until("=42=");
        if seen.contains(want) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the shell never saw {want:?}: {seen:?}");
}

#[test]
fn closing_ends_the_shell_and_jobs_that_ignore_hangup() {
    let home = tempfile::tempdir().unwrap();
    let (pty, mut s, wait) = open(home.path());
    let job = background_job(&pty, &mut s);
    let t = Instant::now();
    pty.close();
    assert!(gone(job), "job {job} is still running");
    assert_eq!(wait(), None);
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn jobs_left_behind_end_with_the_shell() {
    let home = tempfile::tempdir().unwrap();
    let (pty, mut s, wait) = open(home.path());
    let job = background_job(&pty, &mut s);
    pty.write("exit\r");
    assert_eq!(wait(), Some(0));
    assert!(gone(job), "job {job} is still running");
}

#[test]
fn knows_when_another_program_is_in_front_and_clears_a_half_typed_line() {
    let home = tempfile::tempdir().unwrap();
    let (pty, mut s, _wait) = open(home.path());
    assert!(pty.at_prompt());
    pty.write("echo half-typed");
    s.until("half-typed");
    pty.write(format!("{CLEAR_LINE}echo whole; sleep 30\r"));
    s.until("\nwhole\r");
    let end = Instant::now() + Duration::from_secs(5);
    while pty.at_prompt() {
        assert!(Instant::now() < end, "sleep never came to the front");
        std::thread::sleep(Duration::from_millis(20));
    }
    pty.write("\x03");
    s.until("ready> ");
    assert!(pty.at_prompt());
    pty.close();
}

#[test]
fn the_default_shell_is_a_real_program() {
    let sh = default_shell();
    assert!(sh.program.is_file(), "{sh:?}");
}
