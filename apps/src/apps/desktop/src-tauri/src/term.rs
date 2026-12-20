//! 설정 → 명령줄의 터미널. 셸은 하나이고 화면을 옮겨도 산다.
//! 오간 글은 메모리에만 두고 로그 · 파일에 남기지 않는다.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody, Response};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::pty::{CLEAR_LINE, Output, Pty, Shell, Wait, default_shell};

/// 창이 다시 떴을 때 되돌려 줄 최근 출력.
const RECENT_BYTES: usize = 256 * 1024;
/// 화면이 아직 그리지 못한 출력이 이만큼 쌓이면 셸의 출력을 멈춰 세운다.
const UNREAD_BYTES: usize = 512 * 1024;
/// 창이 가려져 화면이 잠들면 셸을 오래 세우지 않고 놓아준다. 화면이 깨면 최근 출력부터 다시 보낸다.
const ASLEEP: Duration = Duration::from_secs(3);
/// 터미널을 비우고 처음 상태로 돌리는 제어 문자.
const RESET: &[u8] = b"\x1bc";
/// 잘게 나온 출력을 모아 보내는 간격.
const FRAME: Duration = Duration::from_millis(8);
/// 셸이 끝난 뒤 남은 출력을 기다리는 시간.
const DRAIN: Duration = Duration::from_millis(500);
/// 출력이 이만큼 잠잠하면 셸이 준비된 것으로 본다. 시작 파일이 입력을 읽어 명령을 삼키지 않게 한다.
const QUIET: Duration = Duration::from_millis(300);
const READY_LIMIT: Duration = Duration::from_secs(5);

enum Out {
    Data(Vec<u8>),
    Exit(Option<i32>),
}

type Sink = Arc<dyn Fn(Out) + Send + Sync>;

#[derive(Default)]
struct Buf {
    recent: VecDeque<u8>,
    /// 앞이 잘렸다. 잘린 줄과 제어 문자 조각은 되돌려 주지 않는다.
    cut: bool,
    pending: Vec<u8>,
    unread: usize,
    /// 없으면(화면이 떠났으면) 보낼 것을 모으지 않는다.
    sink: Option<Sink>,
    /// 잠들어 놓아준 화면.
    asleep: Option<Sink>,
    last_output: Option<Instant>,
    drained: bool,
    /// 셸이 끝났으면 종료 코드.
    exit: Option<Option<i32>>,
}

impl Buf {
    fn push(&mut self, bytes: &[u8]) {
        self.recent.extend(bytes);
        let over = self.recent.len().saturating_sub(RECENT_BYTES);
        self.recent.drain(..over);
        self.cut |= over > 0;
        if self.sink.is_some() {
            self.pending.extend_from_slice(bytes);
        }
        self.last_output = Some(Instant::now());
    }

    fn attach(&mut self, sink: Option<Sink>) -> Vec<u8> {
        self.sink = sink;
        self.asleep = None;
        self.pending.clear();
        self.unread = 0;
        let skip = if self.cut {
            self.recent
                .iter()
                .position(|b| *b == b'\n')
                .map_or(0, |i| i + 1)
        } else {
            0
        };
        self.recent.iter().skip(skip).copied().collect()
    }

    fn fall_asleep(&mut self) {
        self.asleep = self.sink.take();
        self.pending.clear();
    }

    fn wake(&mut self) {
        if let Some(sink) = self.asleep.take() {
            let recent = self.attach(Some(sink));
            self.pending = [RESET, &recent].concat();
        }
    }
}

#[derive(Default)]
struct Shared {
    buf: Mutex<Buf>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Buf> {
        self.buf.lock().expect("terminal lock")
    }

    fn update<T>(&self, f: impl FnOnce(&mut Buf) -> T) -> T {
        let r = f(&mut self.lock());
        self.changed.notify_all();
        r
    }

    fn wait_while(&self, busy: impl FnMut(&mut Buf) -> bool) -> MutexGuard<'_, Buf> {
        self.changed
            .wait_while(self.lock(), busy)
            .expect("terminal lock")
    }

    /// 셸의 출력을 받는다. 화면이 밀려 있으면 읽지 않아 셸이 쓰기에서 멈춘다.
    fn read(&self, mut output: Output) {
        let mut b = [0u8; 16 * 1024];
        while let Ok(n @ 1..) = output.read(&mut b) {
            self.update(|s| s.push(&b[..n]));
            drop(self.wait_while(|s| s.pending.len() >= UNREAD_BYTES));
        }
        self.update(|s| s.drained = true);
    }

    /// 모인 출력을 화면으로 보낸다. 끝은 남은 출력을 다 보낸 뒤에 알린다.
    fn pump(&self) {
        loop {
            let (mut s, waited) = self
                .changed
                .wait_timeout_while(self.lock(), ASLEEP, |s| match s.pending.is_empty() {
                    true => s.exit.is_none(),
                    false => s.unread >= UNREAD_BYTES,
                })
                .expect("terminal lock");
            if waited.timed_out() {
                if !s.pending.is_empty() {
                    s.fall_asleep();
                    drop(s);
                    self.changed.notify_all();
                }
                continue;
            }
            let data = std::mem::take(&mut s.pending);
            s.unread += data.len();
            let (sink, exit) = (s.sink.clone(), s.exit);
            drop(s);
            self.changed.notify_all();
            let done = data.is_empty();
            if let Some(sink) = sink {
                match exit.filter(|_| done) {
                    Some(code) => sink(Out::Exit(code)),
                    None => sink(Out::Data(data)),
                }
            }
            if done {
                return;
            }
            std::thread::sleep(FRAME);
        }
    }

    fn end(&self, wait: Wait) {
        let code = wait();
        let s = self.lock();
        let (s, _) = self
            .changed
            .wait_timeout_while(s, DRAIN, |s| !s.drained)
            .expect("terminal lock");
        drop(s);
        self.update(|s| {
            s.exit = Some(code);
            s.wake();
        });
    }
}

struct Session {
    pty: Pty,
    shared: Arc<Shared>,
}

impl Session {
    fn open(
        shell: &Shell,
        cwd: &Path,
        env: &[(&str, OsString)],
        (cols, rows): (u16, u16),
        sink: Sink,
    ) -> AppResult<Self> {
        let (pty, output, wait) = Pty::open(shell, cwd, env, cols, rows)?;
        let shared = Arc::new(Shared::default());
        shared.lock().sink = Some(sink);
        let s = shared.clone();
        std::thread::spawn(move || s.read(output));
        let s = shared.clone();
        std::thread::spawn(move || s.pump());
        let s = shared.clone();
        std::thread::spawn(move || s.end(wait));
        Ok(Self { pty, shared })
    }

    fn ended(&self) -> bool {
        self.shared.lock().exit.is_some()
    }

    /// 셸이 입력을 기다릴 때만 명령을 넣는다. 다른 프로그램이 앞에 있으면 거짓.
    async fn run(&self, line: &str) -> bool {
        let t = Instant::now();
        let ready = || {
            let last = self.shared.lock().last_output;
            last.is_some_and(|l| l.elapsed() >= QUIET)
        };
        while !ready() && t.elapsed() < READY_LIMIT {
            tokio::time::sleep(FRAME).await;
        }
        let free = !self.ended() && self.pty.at_prompt();
        if free {
            self.pty.write(format!("{CLEAR_LINE}{line}\r"));
        }
        free
    }
}

#[derive(Clone, Default)]
pub(crate) struct Term(Arc<Mutex<Option<Arc<Session>>>>);

impl Term {
    fn current(&self) -> Option<Arc<Session>> {
        self.0.lock().expect("terminal lock").clone()
    }

    /// 살아 있는 셸이 있으면 이어 보고 최근 출력을 돌려준다. 없으면 새로 연다.
    fn open(
        &self,
        size: (u16, u16),
        sink: Sink,
        fresh: impl FnOnce(Sink) -> AppResult<Session>,
    ) -> AppResult<Vec<u8>> {
        let mut cur = self.0.lock().expect("terminal lock");
        if let Some(s) = cur.as_ref().filter(|s| !s.ended()) {
            let recent = s.shared.update(|b| b.attach(Some(sink)));
            s.pty.resize(size.0, size.1)?;
            return Ok(recent);
        }
        if let Some(old) = cur.take() {
            old.shared.update(|b| b.attach(None));
        }
        *cur = Some(Arc::new(fresh(sink)?));
        Ok(Vec::new())
    }

    /// 앱을 끝낼 때 셸과 그 자식을 끝낸다.
    pub(crate) fn shutdown(&self) {
        if let Some(s) = self.current() {
            s.pty.close();
        }
    }
}

/// 앱에 묶인 `tting-task-manager` 가 먼저 잡히는 PATH.
fn path_with_cli() -> OsString {
    let path = tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref());
    let bin = crate::watchdog::find_binary("tting-task-manager");
    let dir = bin.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    std::env::join_paths(dir.into_iter().chain(std::env::split_paths(&path))).unwrap_or(path)
}

/// 출력은 바이트 그대로, 끝은 `{ "exit": 코드 }` 로 부른 화면에만 보낸다.
#[tauri::command]
pub(crate) async fn term_open(
    term: State<'_, Term>,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
) -> AppResult<Response> {
    let sink: Sink = Arc::new(move |o| {
        let _ = output.send(match o {
            Out::Data(b) => InvokeResponseBody::Raw(b),
            Out::Exit(code) => InvokeResponseBody::Json(json!({ "exit": code }).to_string()),
        });
    });
    let home = tting_task_manager_platform::user_home();
    let env = [
        ("PATH", path_with_cli()),
        ("TERM_PROGRAM", "tting-task-manager".into()),
    ];
    term.open((cols, rows), sink, |sink| {
        Session::open(&default_shell(), &home, &env, (cols, rows), sink)
    })
    .map(Response::new)
}

#[tauri::command]
pub(crate) async fn term_write(term: State<'_, Term>, data: String) -> Result<(), ()> {
    if let Some(s) = term.current() {
        s.pty.write(data);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn term_ack(term: State<'_, Term>, bytes: usize) -> Result<(), ()> {
    if let Some(s) = term.current() {
        s.shared.update(|b| {
            b.unread = b.unread.saturating_sub(bytes);
            b.wake();
        });
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn term_resize(term: State<'_, Term>, cols: u16, rows: u16) -> AppResult<()> {
    match term.current().filter(|s| !s.ended()) {
        Some(s) => s.pty.resize(cols, rows),
        None => Ok(()),
    }
}

/// 명령 한 줄을 셸에서 돌린다. 셸이 다른 일을 하고 있으면 넣지 않고 거짓을 돌려준다.
#[tauri::command]
pub(crate) async fn term_run(term: State<'_, Term>, line: String) -> AppResult<bool> {
    if line.chars().any(char::is_control) {
        return Err(AppError::invalid("one line only"));
    }
    match term.current() {
        Some(s) => Ok(s.run(&line).await),
        None => Ok(false),
    }
}

#[tauri::command]
pub(crate) async fn term_close(term: State<'_, Term>) -> Result<(), ()> {
    let term = term.inner().clone();
    let _ = tokio::task::spawn_blocking(move || term.shutdown()).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    struct Screen {
        text: String,
        exit: Option<Option<i32>>,
        rx: mpsc::Receiver<Out>,
    }

    impl Screen {
        fn new() -> (Sink, Self) {
            let (tx, rx) = mpsc::channel();
            let tx = Mutex::new(tx);
            let sink: Sink = Arc::new(move |o| {
                let _ = tx.lock().unwrap().send(o);
            });
            let screen = Self {
                text: String::new(),
                exit: None,
                rx,
            };
            (sink, screen)
        }

        fn until(&mut self, done: impl Fn(&Self) -> bool) {
            let end = Instant::now() + Duration::from_secs(10);
            while !done(self) {
                let left = end.saturating_duration_since(Instant::now());
                match self.rx.recv_timeout(left) {
                    Ok(Out::Data(b)) => self.text.push_str(&String::from_utf8_lossy(&b)),
                    Ok(Out::Exit(c)) => self.exit = Some(c),
                    Err(_) => panic!("timed out: {:?}", self.text),
                }
            }
        }

        fn until_text(&mut self, want: &str) {
            self.until(|s| s.text.contains(want));
        }
    }

    /// 사용자의 셸 설정을 읽지 않게 임시 홈에서 띄운다.
    fn open(term: &Term, home: &Path) -> (Vec<u8>, Screen) {
        let (sink, screen) = Screen::new();
        let sh = Shell {
            program: "/bin/sh".into(),
            args: vec![],
        };
        let env = [
            ("HOME", home.as_os_str().to_owned()),
            ("PS1", "ready> ".into()),
            ("ENV", "".into()),
            ("PATH", path_with_cli()),
        ];
        let recent = term
            .open((80, 24), sink, |sink| {
                Session::open(&sh, home, &env, (80, 24), sink)
            })
            .unwrap();
        (recent, screen)
    }

    #[tokio::test]
    async fn the_shell_outlives_the_screen_and_its_last_output_comes_back() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let term = Term::default();
        let (recent, mut s) = open(&term, home.path());
        assert!(recent.is_empty());
        assert!(term.current().unwrap().run("echo one-$((1+1))").await);
        s.until_text("one-2");
        drop(s);
        let (recent, mut s) = open(&term, home.path());
        assert!(String::from_utf8_lossy(&recent).contains("one-2"));
        assert!(
            term.current()
                .unwrap()
                .run("echo two-$((1+2)); exit 4")
                .await
        );
        s.until(|s| s.exit.is_some());
        assert!(s.text.contains("two-3") && !s.text.contains("one-2"));
        assert_eq!(s.exit, Some(Some(4)));
        // 끝난 셸에는 넣지 않고, 다시 열면 새 셸이다
        assert!(!term.current().unwrap().run("echo no").await);
        let (recent, mut s) = open(&term, home.path());
        assert!(recent.is_empty());
        s.until_text("ready> ");
        term.shutdown();
    }

    #[tokio::test]
    async fn a_command_is_not_typed_into_another_program() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let term = Term::default();
        let (_, mut s) = open(&term, home.path());
        let shell = term.current().unwrap();
        assert!(shell.run("echo started; cat").await);
        s.until_text("\nstarted");
        assert!(!shell.run("echo typed").await);
        shell.pty.write("\x03");
        let end = Instant::now() + Duration::from_secs(5);
        while !shell.pty.at_prompt() && Instant::now() < end {
            tokio::time::sleep(FRAME).await;
        }
        assert!(shell.run("echo again").await);
        s.until_text("\nagain");
        assert!(!s.text.contains("typed"));
        term.shutdown();
        s.until(|s| s.exit == Some(None));
    }

    #[test]
    fn a_slow_screen_holds_the_shell_back_and_recent_output_has_a_limit() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let term = Term::default();
        let (_, mut s) = open(&term, home.path());
        s.until_text("ready> ");
        let shell = term.current().unwrap();
        shell
            .pty
            .write("while :; do echo 0123456789abcdef0123456789abcdef; done\r");
        s.until(|s| s.text.len() >= UNREAD_BYTES);
        std::thread::sleep(Duration::from_millis(300));
        let held = {
            let b = shell.shared.lock();
            assert!(b.unread >= UNREAD_BYTES);
            assert!(b.pending.len() < UNREAD_BYTES * 2);
            assert_eq!(b.recent.len(), RECENT_BYTES);
            b.unread
        };
        shell.shared.update(|b| b.unread = 0);
        s.until(|s| s.text.len() > held + 1000);
        // 이어 볼 때 잘린 첫 줄은 빼고 준다
        let recent = shell.shared.update(|b| b.attach(None));
        assert!(recent.starts_with(b"0123456789abcdef"));
        // 보는 화면이 없으면 셸을 세우지 않는다
        std::thread::sleep(Duration::from_millis(100));
        assert!(shell.shared.lock().pending.is_empty());
        term.shutdown();
    }

    #[test]
    fn a_sleeping_screen_does_not_stop_the_work_and_catches_up_when_it_wakes() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let term = Term::default();
        let (_, mut s) = open(&term, home.path());
        s.until_text("ready> ");
        let shell = term.current().unwrap();
        // 받았다는 답이 없는 화면에 한도보다 많이 보낸다
        let line = "yes 0123456789abcdef | head -c 3000000; echo all-done; touch done\r";
        shell.pty.write(line);
        let end = Instant::now() + ASLEEP + Duration::from_secs(20);
        while !home.path().join("done").exists() {
            assert!(Instant::now() < end, "the shell is still held back");
            std::thread::sleep(Duration::from_millis(50));
        }
        shell.shared.update(|b| b.wake());
        s.until_text("\x1bc");
        s.until(|s| s.text.ends_with("ready> "));
        assert!(s.text.contains("all-done\r"));
        term.shutdown();
        s.until(|s| s.exit.is_some());
    }

    #[test]
    fn the_bundled_cli_comes_first_in_path() {
        let path = path_with_cli();
        let dirs: Vec<_> = std::env::split_paths(&path).collect();
        if let Some(bin) = crate::watchdog::find_binary("tting-task-manager") {
            assert_eq!(dirs.first().map(|d| d.as_path()), bin.parent());
        }
        assert!(dirs.len() > 1);
    }
}
