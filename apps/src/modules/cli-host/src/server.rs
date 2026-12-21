//! 호스트: CLI 를 띄우고 그 입출력을 쥔다. 붙는 앱 서버는 한 번에 하나이고, 새로 온 쪽이 이긴다.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, BufWriter};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{Notify, mpsc, watch};
use tting_task_manager_platform::{LocalListener, LocalStream, describe_exit, kill_tree};

use crate::hosts::{CliFile, HostFile};
use crate::journal::Journal;
use crate::proto::{
    Entry, EntryKind, Event, Exit, Joined, MIN_PROTO, Op, PROTO, SessionInfo, SpawnOp, Why, agree,
};

/// 처리하지 않은 출력을 CLI 하나에 이만큼까지 든다. 넘으면 버리지 않고 CLI 의 출력을 읽지 않는다:
/// 파이프가 차서 CLI 가 기다리고, 앱 서버가 따라잡으면 이어서 읽는다.
const KEEP_BYTES: usize = 32 * 1024 * 1024;
/// 맡은 CLI 도 붙은 앱도 없이 이만큼 지나면 끝난다.
const LINGER: Duration = Duration::from_secs(10);
/// 막 떠서 아직 아무도 붙지 않았을 때는 이만큼은 기다린다: 느린 컴퓨터에서 띄운 앱 서버가 붙기 전에 끝나지 않게.
const FIRST_GUEST: Duration = Duration::from_secs(60);
const LINGER_ENV: &str = "TTING_TASK_MANAGER_CLI_HOST_LINGER_SECS";
/// 앱이 이만큼 돌아오지 않고 CLI 도 그동안 말이 없으면 끝낸다.
const ABANDONED: Duration = Duration::from_secs(12 * 60 * 60);
/// 앱이 없는 동안 CLI 가 끝났으면 그 마지막 출력을 이만큼 들고 기다린다. 업데이트는 이 안에 끝난다.
const KEEP_ENDED: Duration = Duration::from_secs(10 * 60);
const TICK: Duration = Duration::from_millis(500);
const STDERR_LINES: usize = 20;
/// CLI 는 끝났는데 남은 자식이 출력을 쥐고 있을 때 더 기다리는 시간
const DRAIN: Duration = Duration::from_secs(5);
const BATCH: usize = 64;
const SIGNAL_GRACE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct HostOptions {
    pub id: String,
    pub build: String,
    /// 자기를 적어 두는 폴더. 앱 서버 안에서 도는 호스트는 없다.
    pub dir: Option<PathBuf>,
    pub keep_bytes: usize,
    pub linger: Duration,
    pub abandoned: Duration,
    pub keep_ended: Duration,
}

impl Default for HostOptions {
    fn default() -> Self {
        let linger = std::env::var(LINGER_ENV).ok().and_then(|v| v.parse().ok());
        Self {
            id: String::new(),
            build: String::new(),
            dir: None,
            keep_bytes: KEEP_BYTES,
            linger: linger.map_or(LINGER, Duration::from_secs),
            abandoned: ABANDONED,
            keep_ended: KEEP_ENDED,
        }
    }
}

struct Cli {
    id: String,
    pid: u32,
    mark: Option<String>,
    started: Instant,
    info: Value,
    temp: Option<String>,
    stdin: mpsc::UnboundedSender<String>,
    journal: Mutex<Journal>,
    /// 앱 서버가 처리해 자리가 났다
    room: Notify,
    why: Mutex<Option<Why>>,
    spoke: Mutex<Instant>,
    /// 끝난 줄의 번호
    ended: watch::Sender<Option<u64>>,
}

impl Cli {
    fn joined(&self) -> Joined {
        let j = self.journal.lock().expect("journal");
        Joined {
            pid: self.pid,
            age_ms: self.started.elapsed().as_millis() as u64,
            info: self.info.clone(),
            state: j.state().clone(),
            acked: j.acked(),
            head: j.last(),
        }
    }

    fn bytes(&self) -> usize {
        self.journal.lock().expect("journal").bytes()
    }

    fn end(&self, grace: Duration, why: Why) {
        {
            // 옮기던 것을 사용자가 멈추면 멈춘 것이다
            let mut w = self.why.lock().expect("why");
            if w.is_none() || why == Why::Stop {
                *w = Some(why);
            }
        }
        if self.ended.borrow().is_some() {
            return;
        }
        let pid = self.pid;
        tokio::task::spawn_blocking(move || {
            if let Err(e) = kill_tree(pid, grace) {
                tracing::warn!(pid, error = %e, "cli not ended");
            }
        });
    }
}

enum Ctl {
    Send(Event),
    Join { req: u64, id: String },
    Taken,
}

#[derive(Clone)]
struct Guest {
    epoch: u64,
    ctl: mpsc::UnboundedSender<Ctl>,
    news: Arc<Notify>,
}

struct Inner {
    clis: HashMap<String, Arc<Cli>>,
    guest: Option<Guest>,
    epoch: u64,
    alone_since: Instant,
    ending: bool,
}

pub(crate) struct Host {
    opt: HostOptions,
    inner: Mutex<Inner>,
    /// `clis.json` 은 한 번에 하나씩 쓴다
    file: Mutex<()>,
    over: watch::Sender<bool>,
}

impl Host {
    pub(crate) fn new(opt: HostOptions) -> Arc<Self> {
        Arc::new(Self {
            opt,
            inner: Mutex::new(Inner {
                clis: HashMap::new(),
                guest: None,
                epoch: 0,
                alone_since: Instant::now(),
                ending: false,
            }),
            file: Mutex::new(()),
            over: watch::channel(false).0,
        })
    }

    fn cli(&self, id: &str) -> Option<Arc<Cli>> {
        self.inner.lock().expect("host").clis.get(id).cloned()
    }

    fn all(&self) -> Vec<Arc<Cli>> {
        let inner = self.inner.lock().expect("host");
        inner.clis.values().cloned().collect()
    }

    fn wake(&self) {
        if let Some(g) = &self.inner.lock().expect("host").guest {
            g.news.notify_one();
        }
    }

    fn forget(&self, cli: &Arc<Cli>) {
        let mut inner = self.inner.lock().expect("host");
        if inner.clis.get(&cli.id).is_some_and(|c| Arc::ptr_eq(c, cli)) {
            inner.clis.remove(&cli.id);
        }
        drop(inner);
        self.write_clis();
    }

    /// 호스트가 갑자기 죽었을 때 남은 CLI 를 치울 수 있게 적어 둔다.
    fn write_clis(&self) {
        let Some(dir) = &self.opt.dir else { return };
        let _one = self.file.lock().expect("clis file");
        let all: Vec<CliFile> = self
            .all()
            .iter()
            .filter(|c| c.ended.borrow().is_none())
            .map(|c| CliFile {
                pid: c.pid,
                mark: c.mark.clone(),
            })
            .collect();
        if let Err(e) = crate::hosts::write_json(&dir.join(crate::hosts::CLIS_FILE), &all) {
            tracing::warn!(error = %e, "running CLIs not written down");
        }
    }

    async fn spawn(self: &Arc<Self>, op: SpawnOp) -> Result<(), String> {
        {
            let inner = self.inner.lock().expect("host");
            if inner.ending {
                return Err("the CLI host is ending".into());
            }
            if inner.clis.contains_key(&op.id) {
                return Err(format!("{} already has a CLI", op.id));
            }
        }
        let mut cmd = tokio::process::Command::new(&op.program);
        tting_task_manager_platform::prepare_tokio_command(&mut cmd);
        let mut child = cmd
            .args(&op.args)
            .env_clear()
            .envs(op.env)
            .current_dir(&op.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| e.to_string())?;
        let pid = child.id().ok_or("the CLI ended at once")?;
        let (tx, rx) = mpsc::unbounded_channel();
        let stdin = child.stdin.take().expect("stdin");
        let mark =
            tokio::task::spawn_blocking(move || tting_task_manager_platform::process_mark(pid))
                .await
                .ok()
                .flatten();
        let cli = Arc::new(Cli {
            id: op.id.clone(),
            pid,
            mark,
            started: Instant::now(),
            info: op.info,
            temp: op.temp,
            stdin: tx,
            journal: Mutex::new(Journal::new(op.state)),
            room: Notify::new(),
            why: Mutex::new(None),
            spoke: Mutex::new(Instant::now()),
            ended: watch::channel(None).0,
        });
        self.inner
            .lock()
            .expect("host")
            .clis
            .insert(op.id, cli.clone());
        self.write_clis();
        tokio::spawn(feed(stdin, rx));
        tokio::spawn(self.clone().watch(cli, child));
        Ok(())
    }

    /// CLI 하나를 끝까지 지켜본다: 나온 줄을 적고, 끝나면 마지막 줄로 그 까닭을 적는다.
    async fn watch(self: Arc<Self>, cli: Arc<Cli>, mut child: Child) {
        let stdout = child.stdout.take().expect("stdout");
        let stderr = child.stderr.take().expect("stderr");
        let (me, c) = (self.clone(), cli.clone());
        let mut reading = tokio::spawn(async move { me.read(c, stdout).await });
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let t = tail.clone();
        let mut reading_err = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let mut t = t.lock().expect("stderr");
                t.push_back(l);
                while t.len() > STDERR_LINES {
                    t.pop_front();
                }
            }
        });
        let status = child.wait().await.ok();
        loop {
            let before = cli.journal.lock().expect("journal").last();
            if tokio::time::timeout(DRAIN, &mut reading).await.is_ok() {
                break;
            }
            // 자리가 없어 기다리는 것이면 앱 서버가 올 때까지 둔다
            let (now, full) = {
                let j = cli.journal.lock().expect("journal");
                (j.last(), j.bytes() >= self.opt.keep_bytes)
            };
            if now == before && !full {
                reading.abort();
                break;
            }
        }
        if tokio::time::timeout(Duration::from_secs(1), &mut reading_err)
            .await
            .is_err()
        {
            reading_err.abort();
        }
        let stderr = tail.lock().expect("stderr").drain(..).collect();
        if let Some(t) = &cli.temp {
            let _ = std::fs::remove_dir_all(t);
        }
        let why = *cli.why.lock().expect("why");
        let status = status.filter(|_| why.is_none()).map(|s| describe_exit(&s));
        tracing::info!(session = %cli.id, pid = cli.pid, ?why, status, "cli ended");
        let exit = EntryKind::Exit(Exit {
            status,
            why,
            stderr,
        });
        let n = cli.journal.lock().expect("journal").push(exit);
        *cli.spoke.lock().expect("spoke") = Instant::now();
        cli.ended.send_replace(Some(n));
        self.write_clis();
        self.wake();
    }

    async fn read(self: Arc<Self>, cli: Arc<Cli>, out: impl AsyncRead + Unpin) {
        let mut out = BufReader::new(out);
        let mut buf = Vec::new();
        loop {
            while cli.bytes() >= self.opt.keep_bytes {
                cli.room.notified().await;
            }
            buf.clear();
            match out.read_until(b'\n', &mut buf).await {
                Ok(n) if n > 0 => {}
                _ => return,
            }
            let line = String::from_utf8_lossy(&buf);
            let line = line.trim_end_matches(['\n', '\r']).to_string();
            cli.journal
                .lock()
                .expect("journal")
                .push(EntryKind::Out { line });
            *cli.spoke.lock().expect("spoke") = Instant::now();
            self.wake();
        }
    }

    /// 모두 끝내고 기다린다.
    async fn end_all(&self, grace: Duration) {
        self.inner.lock().expect("host").ending = true;
        let all = self.all();
        for c in &all {
            c.end(grace, Why::Stop);
        }
        let until = tokio::time::Instant::now() + grace + DRAIN + Duration::from_secs(2);
        for c in &all {
            let mut ended = c.ended.subscribe();
            let _ = tokio::time::timeout_at(until, ended.wait_for(|e| e.is_some())).await;
        }
    }

    fn come(&self) -> (Guest, mpsc::UnboundedReceiver<Ctl>) {
        let (ctl, rx) = mpsc::unbounded_channel();
        let mut inner = self.inner.lock().expect("host");
        inner.epoch += 1;
        let guest = Guest {
            epoch: inner.epoch,
            ctl,
            news: Arc::new(Notify::new()),
        };
        if let Some(old) = inner.guest.replace(guest.clone()) {
            let _ = old.ctl.send(Ctl::Taken);
        }
        (guest, rx)
    }

    fn leave(&self, epoch: u64) {
        let mut inner = self.inner.lock().expect("host");
        if inner.guest.as_ref().is_some_and(|g| g.epoch == epoch) {
            inner.guest = None;
            inner.alone_since = Instant::now();
        }
    }

    fn is_guest(&self, epoch: u64) -> bool {
        let inner = self.inner.lock().expect("host");
        inner.guest.as_ref().is_some_and(|g| g.epoch == epoch)
    }

    /// 붙은 앱이 없을 때 할 일. 호스트가 끝나도 되면 `true`.
    pub(crate) fn tidy(&self) -> bool {
        let (alone, clis, met) = {
            let inner = self.inner.lock().expect("host");
            if inner.guest.is_some() {
                return false;
            }
            (
                inner.alone_since.elapsed(),
                inner.clis.len(),
                inner.epoch > 0,
            )
        };
        if clis == 0 {
            let linger = if met {
                self.opt.linger
            } else {
                self.opt.linger.max(FIRST_GUEST)
            };
            return alone >= linger;
        }
        for c in self.all() {
            let quiet = alone.min(c.spoke.lock().expect("spoke").elapsed());
            if c.ended.borrow().is_some() {
                if quiet >= self.opt.keep_ended {
                    self.forget(&c);
                }
            } else if quiet >= self.opt.abandoned && c.why.lock().expect("why").is_none() {
                c.end(SIGNAL_GRACE, Why::Stop);
            }
        }
        false
    }

    async fn handle(self: &Arc<Self>, op: Op, guest: &Guest) {
        let reply = |req, r: Result<Value, String>| {
            let (ok, error) = match r {
                Ok(v) => (v, None),
                Err(e) => (Value::Null, Some(e)),
            };
            let _ = guest.ctl.send(Ctl::Send(Event::Reply { req, ok, error }));
        };
        match op {
            Op::Hello { .. } | Op::Unknown => {}
            Op::List { req } => {
                let all: Vec<SessionInfo> = self
                    .all()
                    .iter()
                    .map(|c| SessionInfo {
                        id: c.id.clone(),
                        pid: c.pid,
                        ended: c.ended.borrow().is_some(),
                        age_ms: c.started.elapsed().as_millis() as u64,
                        info: c.info.clone(),
                    })
                    .collect();
                reply(req, Ok(json!(all)));
            }
            Op::Spawn { req, spawn } => {
                let id = spawn.id.clone();
                match self.spawn(*spawn).await {
                    Ok(()) => drop(guest.ctl.send(Ctl::Join { req, id })),
                    Err(e) => reply(req, Err(e)),
                }
            }
            Op::Attach { req, id } => match self.cli(&id) {
                Some(_) => drop(guest.ctl.send(Ctl::Join { req, id })),
                None => reply(req, Err(format!("no CLI for {id}"))),
            },
            Op::Write { id, line, tag } => {
                if let Some(c) = self.cli(&id) {
                    // CLI 가 이 줄에 답한 줄보다 먼저 적는다
                    let mut j = c.journal.lock().expect("journal");
                    j.push(EntryKind::In { tag });
                    let _ = c.stdin.send(line);
                }
            }
            Op::Ack { id, n, state } => {
                if let Some(c) = self.cli(&id) {
                    c.journal.lock().expect("journal").ack(n, state);
                    c.room.notify_one();
                    let ended = *c.ended.borrow();
                    if ended.is_some_and(|e| n >= e) {
                        self.forget(&c);
                    }
                }
            }
            Op::Kill { id, grace_ms, why } => {
                if let Some(c) = self.cli(&id) {
                    c.end(Duration::from_millis(grace_ms), why);
                }
            }
            Op::End { req, grace_ms } => {
                let (me, guest) = (self.clone(), guest.clone());
                tokio::spawn(async move {
                    me.end_all(Duration::from_millis(grace_ms)).await;
                    let _ = guest.ctl.send(Ctl::Send(Event::Reply {
                        req,
                        ok: Value::Null,
                        error: None,
                    }));
                    // 답이 나갈 틈
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    me.over.send_replace(true);
                });
            }
        }
    }
}

async fn feed(mut stdin: ChildStdin, mut rx: mpsc::UnboundedReceiver<String>) {
    while let Some(line) = rx.recv().await {
        if stdin.write_all(line.as_bytes()).await.is_err()
            || stdin.write_all(b"\n").await.is_err()
            || stdin.flush().await.is_err()
        {
            break;
        }
    }
}

async fn put(w: &mut (impl AsyncWrite + Unpin), ev: &Event) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(ev)?;
    line.push(b'\n');
    w.write_all(&line).await
}

/// 붙은 앱 서버 하나에게 답과 줄을 보낸다. 받는 쪽이 느리면 여기서 기다리고, 줄은 기록에 남아 있다.
async fn pump(
    host: Arc<Host>,
    guest: Guest,
    mut ctl: mpsc::UnboundedReceiver<Ctl>,
    w: impl AsyncWrite + Unpin,
) -> std::io::Result<()> {
    struct Out {
        cli: Arc<Cli>,
        sent: u64,
        /// 붙은 때의 마지막 번호. 그 뒤의 `In` 은 이 앱 서버가 보낸 것이라 돌려주지 않는다
        head: u64,
    }
    let mut w = BufWriter::new(w);
    let mut out: HashMap<String, Out> = HashMap::new();
    let mut next = None;
    loop {
        while let Some(c) = next.take().or_else(|| ctl.try_recv().ok()) {
            match c {
                Ctl::Send(ev) => put(&mut w, &ev).await?,
                Ctl::Taken => {
                    put(&mut w, &Event::Taken).await?;
                    return w.flush().await;
                }
                Ctl::Join { req, id } => {
                    let Some(cli) = host.cli(&id) else {
                        let error = Some(format!("no CLI for {id}"));
                        put(
                            &mut w,
                            &Event::Reply {
                                req,
                                ok: Value::Null,
                                error,
                            },
                        )
                        .await?;
                        continue;
                    };
                    let j = cli.joined();
                    put(
                        &mut w,
                        &Event::Reply {
                            req,
                            ok: json!(j),
                            error: None,
                        },
                    )
                    .await?;
                    out.insert(
                        id,
                        Out {
                            cli,
                            sent: j.acked,
                            head: j.head,
                        },
                    );
                }
            }
        }
        let mut batch: Vec<(String, Entry)> = Vec::new();
        out.retain(|id, o| {
            let j = o.cli.journal.lock().expect("journal");
            for e in j.after(o.sent, BATCH) {
                o.sent = e.n;
                if !matches!(e.kind, EntryKind::In { .. }) || e.n <= o.head {
                    batch.push((id.clone(), e.clone()));
                }
            }
            // 끝난 줄까지 보냈으면 더 보낼 것이 없다
            o.cli.ended.borrow().is_none_or(|n| o.sent < n)
        });
        if !batch.is_empty() {
            for (id, entry) in batch {
                put(&mut w, &Event::Entry { id, entry }).await?;
            }
            continue;
        }
        w.flush().await?;
        tokio::select! {
            () = guest.news.notified() => {}
            c = ctl.recv() => next = c,
        }
    }
}

/// 손님 하나가 떠날 때까지 말을 나눈다.
pub(crate) async fn serve_stream(host: Arc<Host>, stream: LocalStream) -> std::io::Result<()> {
    let (r, mut w) = stream.split();
    let mut lines = BufReader::new(r).lines();
    let Some(first) = lines.next_line().await? else {
        return Ok(());
    };
    let Ok(Op::Hello { min, max }) = serde_json::from_str(&first) else {
        return Ok(());
    };
    let proto = agree((MIN_PROTO, PROTO), (min, max));
    let hello = Event::Hello {
        proto,
        id: host.opt.id.clone(),
        pid: std::process::id(),
        build: host.opt.build.clone(),
    };
    put(&mut w, &hello).await?;
    w.flush().await?;
    if proto.is_none() {
        return Ok(());
    }
    let (guest, ctl) = host.come();
    let mut sending = tokio::spawn(pump(host.clone(), guest.clone(), ctl, w));
    loop {
        let line = tokio::select! {
            l = lines.next_line() => l,
            _ = &mut sending => break,
        };
        let Ok(Some(line)) = line else { break };
        // 밀려난 앱 서버의 말은 듣지 않는다: 한 CLI 를 둘이 움직이지 않게
        if !host.is_guest(guest.epoch) {
            break;
        }
        match serde_json::from_str::<Op>(&line) {
            Ok(op) => host.handle(op, &guest).await,
            Err(e) => tracing::warn!(error = %e, "unreadable request"),
        }
    }
    host.leave(guest.epoch);
    if !sending.is_finished() {
        // 「밀려났다」는 말이 나갈 틈을 준다
        let _ = tokio::time::timeout(Duration::from_secs(1), &mut sending).await;
        sending.abort();
    }
    Ok(())
}

async fn serve(opt: HostOptions, dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let endpoint = tting_task_manager_platform::local_endpoint(dir, &opt.id)?;
    let mut listener = LocalListener::bind(&endpoint)?;
    let pid = std::process::id();
    let mark = tokio::task::spawn_blocking(move || tting_task_manager_platform::process_mark(pid))
        .await
        .ok()
        .flatten();
    let me = HostFile {
        pid,
        mark,
        build: opt.build.clone(),
        endpoint,
    };
    // 다 준비된 뒤에 적는다: 이 파일이 보이면 붙을 수 있다
    crate::hosts::write_json(&dir.join(crate::hosts::HOST_FILE), &me)?;
    tracing::info!(id = %opt.id, build = %opt.build, pid, "cli host ready");
    let host = Host::new(opt);
    let mut over = host.over.subscribe();
    let mut tick = tokio::time::interval(TICK);
    let signal = tting_task_manager_platform::shutdown_signal();
    tokio::pin!(signal);
    loop {
        tokio::select! {
            s = listener.accept() => match s {
                Ok(s) => {
                    let host = host.clone();
                    tokio::spawn(async move {
                        if let Err(e) = serve_stream(host, s).await {
                            tracing::info!(error = %e, "app server left");
                        }
                    });
                }
                Err(e) => {
                    tracing::warn!(error = %e, "accept failed");
                    tokio::time::sleep(TICK).await;
                }
            },
            _ = tick.tick() => if host.tidy() { break },
            _ = over.wait_for(|o| *o) => break,
            () = &mut signal => {
                host.end_all(SIGNAL_GRACE).await;
                break;
            }
        }
    }
    tracing::info!("cli host ends");
    drop(listener);
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

/// 호스트 실행 파일의 본체. `launch` 는 `serve` 를 떼어 띄우고 바로 끝난다:
/// 부른 쪽의 자식으로 남지 않아 Windows 의 트리째 끝내기에도 걸리지 않는다.
pub fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, dir, id, build] = args.as_slice() else {
        eprintln!("this program is started by the tting-task-manager app server");
        return ExitCode::from(2);
    };
    let dir = PathBuf::from(dir);
    if mode == "launch" {
        let Ok(me) = std::env::current_exe() else {
            return ExitCode::FAILURE;
        };
        let mut cmd = std::process::Command::new(me);
        cmd.arg("serve")
            .args([dir.as_os_str(), id.as_ref(), build.as_ref()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        return match tting_task_manager_platform::spawn_detached(&mut cmd) {
            Ok(_) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let opt = HostOptions {
        id: id.clone(),
        build: build.clone(),
        dir: Some(dir.clone()),
        ..HostOptions::default()
    };
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return ExitCode::FAILURE,
    };
    let r = rt.block_on(serve(opt, &dir));
    rt.shutdown_background();
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "cli host failed");
            ExitCode::FAILURE
        }
    }
}
