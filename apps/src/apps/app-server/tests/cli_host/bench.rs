//! 앱 서버 하나와 그 홈. 데스크톱이 하는 대로 띄우고 끈다.

use std::io::Write;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_db::rusqlite::{Connection, OpenFlags, params};
use tting_task_manager_platform::{describe_exit, kill_tree, pid_alive, process_mark};
use tting_task_manager_server_kit::AgentClient;

use crate::fake;

pub const CLAUDE: &str = "claude-haiku-5-5";
pub const AGY: &str = "agy:gemini-4-neon-high";
const WAIT: Duration = Duration::from_secs(60);
const HOST_BIN: &str = env!("CARGO_BIN_EXE_tting-task-manager-cli-host");

/// 앱 서버가 끝나는 방법.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// 업데이트 · 다시 시작: 데스크톱이 서버 트리에 종료를 알린다
    Graceful,
    Killed,
    /// 출력이 쏟아지는 가운데 죽는다
    MidLine,
    /// 트레이의 「끝내기」
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostNow {
    SameBuild,
    OldBuild,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    Output,
    Approval,
    TurnEnd,
    CliExit,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Queued {
    None,
    #[serde(rename = "queued_prompt")]
    Waiting,
    #[serde(rename = "undelivered_prompt")]
    Undelivered,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Case {
    pub app_end: End,
    pub engine: String,
    pub kind: String,
    pub gap_event: Gap,
    pub host: HostNow,
    pub queued: Queued,
}

/// 프로세스 하나. 끝난 프로세스의 PID 는 다른 프로세스가 물려받으므로(Windows 는 곧바로) 시작한 때까지 같아야 그 프로세스다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    mark: Option<String>,
}

impl Proc {
    /// 지금 그 PID 로 도는 프로세스. 쥔 쪽이 있어 PID 가 아직 그 프로세스의 것일 때 부른다.
    pub fn now(pid: u32) -> Self {
        let mark = process_mark(pid);
        Self { pid, mark }
    }

    /// 프로세스가 스스로 적은 PID(`key`)와 시작한 때.
    fn written(v: &Value, key: &str) -> Option<Self> {
        let pid = v[key].as_u64()? as u32;
        let mark = v["mark"].as_str().map(String::from);
        Some(Self { pid, mark })
    }

    pub fn alive(&self) -> bool {
        pid_alive(self.pid) && self.mark.is_some() && process_mark(self.pid) == self.mark
    }

    /// 정리할 틈을 주지 않고 이 프로세스 하나만 끝낸다.
    fn kill_hard(&self) {
        if !self.alive() {
            return;
        }
        let pid = self.pid.to_string();
        let mut cmd = if windows() {
            let mut c = Command::new("taskkill");
            c.args(["/F", "/PID", &pid]);
            c
        } else {
            let mut c = Command::new("kill");
            c.args(["-9", &pid]);
            c
        };
        let _ = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

fn windows() -> bool {
    std::env::consts::OS == "windows"
}

/// 같이 도는 시험끼리 같은 빈 포트를 고르지 않게 한 번 준 것은 다시 주지 않는다.
fn free_port() -> u16 {
    static GIVEN: Mutex<Vec<u16>> = Mutex::new(Vec::new());
    let mut given = GIVEN.lock().unwrap();
    loop {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        if !given.contains(&port) {
            given.push(port);
            return port;
        }
    }
}

pub struct Bench {
    home: tempfile::TempDir,
    port: u16,
    server: Option<Child>,
    host_bin: PathBuf,
    events: Option<TcpStream>,
    rt: tokio::runtime::Runtime,
}

impl Drop for Bench {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let log = self.home.path().join("home/logs");
            for f in std::fs::read_dir(log).into_iter().flatten().flatten() {
                let text = std::fs::read_to_string(f.path()).unwrap_or_default();
                let tail: Vec<&str> = text.lines().rev().take(25).collect();
                eprintln!("--- {}", f.path().display());
                tail.iter().rev().for_each(|l| eprintln!("{l}"));
            }
        }
        if std::thread::panicking()
            && let Some(Ok(Some(s))) = self.server.as_mut().map(|c| c.try_wait())
        {
            eprintln!("--- the app server ended by itself: {}", describe_exit(&s));
        }
        self.end(End::Quit);
        for p in self.clis().into_iter().chain(self.children()) {
            p.kill_hard();
        }
    }
}

impl Bench {
    pub fn start() -> Self {
        let port = free_port();
        let mut b = Self {
            home: tempfile::tempdir().unwrap(),
            port,
            server: None,
            host_bin: HOST_BIN.into(),
            events: None,
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        };
        // 이 컴퓨터의 다른 프로그램이 그새 그 포트를 잡았으면 서버가 바로 끝난다
        while !b.try_boot() {
            b.port = free_port();
        }
        b
    }

    fn tting_home(&self) -> PathBuf {
        self.home.path().join("home")
    }

    fn hosts_dir(&self) -> PathBuf {
        tting_task_manager_cli_host::hosts_dir(&self.tting_home().join("data/runtime"))
    }

    fn log_file(&self) -> PathBuf {
        self.home.path().join("cli.log")
    }

    pub fn boot(&mut self) {
        assert!(self.try_boot(), "the server ended at once");
    }

    /// 뜨자마자 끝났으면 `false`.
    fn try_boot(&mut self) -> bool {
        let me = std::env::current_exe().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tting-task-manager-app-server"));
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("TTING") {
                cmd.env_remove(k);
            }
        }
        cmd.env("TTING_HOME", self.tting_home())
            .env(
                "TTING_TASK_MANAGER_AGENT_HOME",
                self.home.path().join("agents"),
            )
            .env("TTING_TASK_MANAGER_APP_PORT", self.port.to_string())
            .env("TTING_TASK_MANAGER_NO_LOOPS", "1")
            .env("TTING_TASK_MANAGER_CLAUDE_BIN", &me)
            .env("TTING_TASK_MANAGER_AGY_BIN", &me)
            .env("TTING_TASK_MANAGER_CLI_HOST_BIN", &self.host_bin)
            .env("TTING_TASK_MANAGER_CLI_HOST_LINGER_SECS", "1")
            .env(fake::LOG_ENV, self.log_file())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        tting_task_manager_platform::prepare_command(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let t = Instant::now();
        while TcpStream::connect(("127.0.0.1", self.port)).is_err()
            || self.try_call("chat.processes", json!({})).is_none()
        {
            if child.try_wait().unwrap().is_some() {
                return false;
            }
            assert!(t.elapsed() < WAIT, "timed out: the server answers");
            std::thread::sleep(Duration::from_millis(50));
        }
        self.server = Some(child);
        // 데스크톱은 이벤트 흐름을 늘 열어 둔다
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(s, "GET /agent/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        self.events = Some(s);
        true
    }

    pub fn end(&mut self, how: End) {
        if let Some(mut c) = self.server.take() {
            match how {
                End::Graceful | End::Quit => {
                    let t = Instant::now();
                    // 거두지 않은 자식은 살아 있는 것으로 보여 끝까지 기다리게 된다
                    let pid = c.id();
                    let killer =
                        std::thread::spawn(move || kill_tree(pid, Duration::from_secs(20)));
                    let _ = c.wait();
                    let _ = killer.join();
                    if how == End::Graceful {
                        assert!(t.elapsed() < Duration::from_secs(15), "{:?}", t.elapsed());
                    }
                }
                End::Killed | End::MidLine => {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
        }
        if how == End::Quit {
            tting_task_manager_cli_host::end_all(&self.tting_home().join("data/runtime"));
        }
    }

    /// 새 판의 호스트: 하는 일은 같고 파일 내용이 다르다.
    pub fn update_host(&mut self) {
        let mut bytes = std::fs::read(HOST_BIN).unwrap();
        bytes.extend_from_slice(b"next build");
        let ext = std::env::consts::EXE_SUFFIX;
        let path = self.home.path().join(format!("next-host{ext}"));
        std::fs::write(&path, bytes).unwrap();
        tting_task_manager_platform::set_executable(&path).unwrap();
        self.host_bin = path;
    }

    pub fn until(&self, what: &str, check: impl Fn() -> bool) {
        let t = Instant::now();
        while !check() {
            // 쥐고 있는 자식의 PID 는 다른 프로세스가 물려받지 못한다
            let ended = self.server.as_ref().is_some_and(|c| !pid_alive(c.id()));
            assert!(!ended, "the app server ended by itself: {what}");
            assert!(t.elapsed() < WAIT, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn try_call(&self, method: &str, args: Value) -> Option<Value> {
        let base = format!("http://127.0.0.1:{}", self.port);
        let c = AgentClient::new(&base, Duration::from_secs(30));
        self.rt.block_on(c.call(None, method, args)).ok()
    }

    pub fn call(&self, method: &str, args: Value) -> Value {
        let base = format!("http://127.0.0.1:{}", self.port);
        let c = AgentClient::new(&base, Duration::from_secs(60));
        self.rt
            .block_on(c.call(None, method, args.clone()))
            .unwrap_or_else(|e| panic!("{method} {args}: {e}"))
    }

    pub fn room(&self, model: &str) -> String {
        let r = self.call("chat.create", json!({"model": model}));
        r["id"].as_str().unwrap().to_string()
    }

    /// 다른 스레드에서 보낸다.
    pub fn send_apart(base: String, room: &str, text: &str) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let c = AgentClient::new(&base, Duration::from_secs(60));
        rt.block_on(c.call(None, "chat.send", json!({"session": room, "text": text})))
            .unwrap();
    }

    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn send(&self, room: &str, text: &str) {
        self.call("chat.send", json!({"session": room, "text": text}));
    }

    /// Run 과 그 대화. CLI 가 일을 받을 때까지 기다린다.
    pub fn run(&self, model: &str, note: &str) -> (String, String) {
        let title = format!("work {model} {note}");
        let task = self.call(
            "app.capture",
            json!({"kind": "task", "status": "todo", "title": title}),
        );
        let run = self.call(
            "runs.start",
            json!({"task": task["ref"], "note": note, "model": model}),
        );
        let run = run["id"].as_str().unwrap().to_string();
        self.until("the run started", || {
            self.session_of(&run).is_some_and(|s| self.heard(&s) > 0)
        });
        let session = self.session_of(&run).unwrap();
        (run, session)
    }

    fn db(&self) -> Connection {
        let file = self.tting_home().join("data/app.sqlite");
        let c = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        c.busy_timeout(Duration::from_secs(10)).unwrap();
        c
    }

    fn one<T: tting_task_manager_db::rusqlite::types::FromSql>(&self, sql: &str, id: &str) -> T {
        self.db().query_row(sql, [id], |r| r.get(0)).unwrap()
    }

    fn session_of(&self, run: &str) -> Option<String> {
        self.one("SELECT session_id FROM runs WHERE id = ?1", run)
    }

    pub fn resumes(&self, run: &str) -> i64 {
        self.one("SELECT resumes FROM runs WHERE id = ?1", run)
    }

    fn process(&self, room: &str) -> Option<Value> {
        let all = self.call("chat.processes", json!({}));
        let all = all["items"].as_array().unwrap();
        let mine: Vec<&Value> = all.iter().filter(|p| p["session"] == room).collect();
        assert!(mine.len() < 2, "{mine:?}");
        mine.first().map(|p| (*p).clone())
    }

    /// 이 대화의 CLI. 그 CLI 가 스스로 적은 것으로 알아보므로, 뜨고 나서 적기 전에는 없다.
    pub fn cli(&self, room: &str) -> Option<Proc> {
        let pid = self.process(room)?["pid"].as_u64()? as u32;
        self.clis().into_iter().rfind(|c| c.pid == pid)
    }

    pub fn busy(&self, room: &str) -> bool {
        self.process(room).is_some_and(|p| p["busy"] == true)
    }

    pub fn approvals(&self, room: &str) -> Vec<String> {
        self.process(room)
            .and_then(|p| p["approvals"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|a| a["request_id"].as_str().unwrap().to_string())
            .collect()
    }

    pub fn is_closed(&self, room: &str) -> bool {
        self.one(
            "SELECT turn_started_at IS NULL FROM chat_sessions WHERE id = ?1",
            room,
        )
    }

    pub fn turns(&self, room: &str) -> i64 {
        self.one("SELECT turns FROM chat_sessions WHERE id = ?1", room)
    }

    pub fn cost(&self, room: &str) -> f64 {
        self.one("SELECT cost_usd FROM chat_sessions WHERE id = ?1", room)
    }

    pub fn tokens(&self, room: &str) -> i64 {
        self.one(
            "SELECT tokens_input + tokens_output + tokens_cache_write + tokens_cache_read FROM chat_sessions WHERE id = ?1",
            room,
        )
    }

    fn messages(&self, room: &str) -> Vec<Value> {
        let r = self.call("chat.messages", json!({"session": room, "limit": 1000}));
        r["items"].as_array().unwrap().clone()
    }

    fn said_by(&self, room: &str, role: &str) -> Vec<String> {
        self.messages(room)
            .iter()
            .filter(|m| m["role"] == role)
            .map(|m| m["text"].as_str().unwrap_or("").to_string())
            .collect()
    }

    pub fn texts(&self, room: &str) -> Vec<String> {
        self.said_by(room, "assistant")
    }

    /// 사람과 AI 의 말을 기록된 차례대로. (누가, 글)
    pub fn talk(&self, room: &str) -> Vec<(String, String)> {
        let of = |m: &Value, k: &str| m[k].as_str().unwrap_or("").to_string();
        self.messages(room)
            .iter()
            .map(|m| (of(m, "role"), of(m, "text")))
            .filter(|(role, _)| role == "user" || role == "assistant")
            .collect()
    }

    /// 앱이 스스로 보낸 말의 종류.
    pub fn autos(&self, room: &str) -> Vec<String> {
        self.messages(room)
            .iter()
            .filter_map(|m| m["meta"]["auto"].as_str().map(String::from))
            .collect()
    }

    fn log(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.log_file()).unwrap_or_default();
        text.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    pub fn clis(&self) -> Vec<Proc> {
        let started = |v: &Value| Proc::written(v, "pid").filter(|_| v["agy"].is_boolean());
        self.log().iter().filter_map(started).collect()
    }

    pub fn children(&self) -> Vec<Proc> {
        let log = self.log();
        log.iter()
            .filter_map(|v| Proc::written(v, "child"))
            .collect()
    }

    pub fn allowed(&self) -> Vec<bool> {
        self.log()
            .iter()
            .filter_map(|v| v["allowed"].as_bool())
            .collect()
    }

    /// 이 대화의 CLI 가 받은 말의 수.
    pub fn heard(&self, room: &str) -> usize {
        let Some(cli) = self.cli(room) else { return 0 };
        let said =
            |v: &&Value| v["said"].is_string() && Proc::written(v, "pid").as_ref() == Some(&cli);
        self.log().iter().filter(said).count()
    }

    /// `gate` 가 붙은 일은 여기서부터 한다: 앱 서버가 꺼진 동안에 일어나게 한다.
    pub fn open_gate(&self) {
        std::fs::write(fake::gate(&self.log_file()), "").unwrap();
    }

    pub fn hosts(&self) -> Vec<Proc> {
        let dirs = std::fs::read_dir(self.hosts_dir())
            .into_iter()
            .flatten()
            .flatten();
        dirs.filter_map(|d| std::fs::read(d.path().join("host.json")).ok())
            .filter_map(|b| Proc::written(&serde_json::from_slice(&b).ok()?, "pid"))
            .collect()
    }

    pub fn kill_hosts(&self) {
        let all = self.hosts();
        assert!(!all.is_empty());
        for h in all {
            h.kill_hard();
        }
    }

    /// `turn` 번째 답의 줄이 1부터 `n` 까지 한 번씩 차례로 있다.
    pub fn assert_whole(&self, room: &str, turn: usize, n: usize) {
        let all = self.texts(room).join("\n");
        let head = format!("turn {turn} line ");
        let got: Vec<usize> = all
            .match_indices(&head)
            .map(|(i, _)| {
                let rest = &all[i + head.len()..];
                let end = rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(rest.len());
                rest[..end].parse().unwrap()
            })
            .collect();
        assert_eq!(got, (1..=n).collect::<Vec<_>>(), "turn {turn}");
    }

    /// 앱이 이어 가라는 말을 보내지 않았고, 끊겼다고 적지도 않았다.
    pub fn assert_untouched(&self, room: &str, prompts: &[&str]) {
        assert_eq!(self.said_by(room, "user"), prompts);
        let sql = "SELECT resumes + (interrupted_at IS NOT NULL) FROM chat_sessions WHERE id = ?1";
        assert_eq!(self.one::<i64>(sql, room), 0);
        assert!(self.said_by(room, "system").is_empty());
    }

    /// 조합 하나를 시작해 끄기 바로 전까지 끌고 간다. (대화, Run)
    pub fn begin(&self, c: &Case) -> (String, Option<String>) {
        let model = if c.engine == "agy" { AGY } else { CLAUDE };
        let work = match c.gap_event {
            Gap::Output => "@@lines 80 50",
            Gap::Approval => "@@ask 0 gate",
            Gap::TurnEnd => "@@lines 20 30 gate",
            Gap::CliExit => "@@exit 12 60 gate",
            Gap::Nothing => "@@lines 1 0",
        };
        let (room, run) = if c.kind == "run" {
            let (run, room) = self.run(model, work);
            (room, Some(run))
        } else {
            let room = self.room(model);
            self.send(&room, work);
            self.until("heard", || self.heard(&room) > 0);
            (room, None)
        };
        if c.gap_event == Gap::Nothing && run.is_none() {
            self.until("answered", || self.turns(&room) == 1);
        }
        if c.queued == Queued::Waiting {
            self.send(&room, "@@lines 2 500");
        }
        (room, run)
    }

    /// 말을 저장하고 CLI 에 건네기 전에 앱 서버가 죽은 것으로 만든다.
    pub fn leave_undelivered(&self, c: &Case, (room, _): &(String, Option<String>)) {
        if c.queued != Queued::Undelivered {
            return;
        }
        let db = self.db();
        db.execute(
            "INSERT INTO chat_messages (session_id, seq, role, text, meta, at)
             SELECT ?1, max(seq) + 1, 'user', '@@lines 2 0', '{}', 1766300000000 FROM chat_messages WHERE session_id = ?1",
            params![room],
        )
        .unwrap();
        db.execute(
            "UPDATE chat_sessions SET turn_started_at = COALESCE(turn_started_at, 1766300000000),
               turn_seq = COALESCE(turn_seq, (SELECT max(seq) FROM chat_messages WHERE session_id = ?1)) WHERE id = ?1",
            params![room],
        )
        .unwrap();
    }

    pub fn check(&self, c: &Case, (room, run): &(String, Option<String>)) {
        let started = |b: &Self| b.autos(room).iter().filter(|a| *a == "resume").count();
        if c.host == HostNow::Dead {
            // 정상 종료는 하던 요청을 잠깐 기다려, 그 사이 턴이 끝났으면 이어 갈 것이 없다
            let sql = "SELECT turn_started_at IS NULL FROM chat_sessions WHERE id = ?1";
            let more = i64::from(c.queued != Queued::None);
            let ended = || self.one::<bool>(sql, room) && self.turns(room) > more;
            self.until(&format!("resumed: {c:?}"), || started(self) == 1 || ended());
            if let Some(run) = run {
                assert_eq!(self.resumes(run), 1, "{c:?}");
            }
            return;
        }
        if c.gap_event == Gap::CliExit {
            // CLI 가 스스로 죽은 것은 앱이 켜져 있을 때와 똑같이 알린다
            let told = || {
                self.said_by(room, "system")
                    .iter()
                    .any(|t| t.contains("exit code 3"))
            };
            self.until(&format!("the exit is told: {c:?}"), told);
            assert_eq!(started(self), 0, "{c:?}");
            return;
        }
        if c.gap_event == Gap::Approval {
            self.until(&format!("asked: {c:?}"), || self.approvals(room).len() == 1);
            let id = &self.approvals(room)[0];
            self.call(
                "chat.approve",
                json!({"session": room, "request_id": id, "allow": true}),
            );
        }
        let more = i64::from(c.queued != Queued::None);
        self.until(&format!("all turns ended: {c:?}"), || {
            self.turns(room) > more
        });
        match c.gap_event {
            Gap::Output => self.assert_whole(room, 1, 80),
            Gap::TurnEnd => self.assert_whole(room, 1, 20),
            Gap::Nothing => self.assert_whole(room, 1, 1),
            Gap::Approval | Gap::CliExit => {}
        }
        if more == 1 {
            // Run 은 결과 없이 턴이 끝나면 앱이 재촉하는 말을 보내 순번이 밀릴 수 있다
            let turn = (2..5).find(|t| {
                self.texts(room)
                    .join("")
                    .contains(&format!("turn {t} line 1"))
            });
            self.assert_whole(room, turn.unwrap_or(2), 2);
        }
        assert_eq!(started(self), 0, "{c:?}");
    }
}
