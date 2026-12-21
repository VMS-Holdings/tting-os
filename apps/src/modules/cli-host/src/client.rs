//! 앱 서버가 호스트 하나에 붙은 통로.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::LocalStream;

use crate::proto::{Entry, Event, Joined, MIN_PROTO, Op, PROTO, SessionInfo, SpawnOp, Why};

const REPLY_WITHIN: Duration = Duration::from_secs(20);
const HELLO_WITHIN: Duration = Duration::from_secs(5);

/// 띄울 CLI.
#[derive(Debug, Clone, Default)]
pub struct Spawn {
    /// 대화 id. 한 호스트에서 대화 하나에 CLI 하나다.
    pub id: String,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub temp: Option<String>,
    pub info: Value,
    pub state: Value,
}

/// 붙은 CLI. 통로가 끊기면 `entries` 가 끝 줄(`Exit`) 없이 닫힌다.
#[derive(Debug)]
pub struct Attached {
    pub pid: u32,
    pub age: Duration,
    pub info: Value,
    pub state: Value,
    pub acked: u64,
    pub head: u64,
    pub entries: mpsc::UnboundedReceiver<Entry>,
}

type Waiter = oneshot::Sender<Result<Value, String>>;

#[derive(Default)]
struct Shared {
    waiters: Mutex<HashMap<u64, Waiter>>,
    subs: Mutex<HashMap<String, mpsc::UnboundedSender<Entry>>>,
    /// 다른 앱 서버가 이 호스트를 가져갔다
    taken: AtomicBool,
}

pub struct Conn {
    pub id: String,
    pub pid: u32,
    pub build: String,
    pub proto: u32,
    tx: Mutex<Option<mpsc::UnboundedSender<Op>>>,
    next: AtomicU64,
    shared: Arc<Shared>,
    closed: watch::Receiver<bool>,
}

fn gone() -> AppError {
    AppError::unavailable("the CLI host is gone")
}

impl Conn {
    pub async fn open(stream: LocalStream) -> AppResult<Arc<Self>> {
        Self::open_as(stream, MIN_PROTO, PROTO).await
    }

    /// 규격 범위를 정해 붙는다 (시험이 뒷날의 앱 서버가 되어 본다).
    pub async fn open_as(stream: LocalStream, min: u32, max: u32) -> AppResult<Arc<Self>> {
        let (r, mut w) = stream.split();
        let mut lines = BufReader::new(r).lines();
        let mut hello = serde_json::to_vec(&Op::Hello { min, max }).map_err(AppError::internal)?;
        hello.push(b'\n');
        let first = async {
            w.write_all(&hello).await?;
            w.flush().await?;
            lines.next_line().await
        };
        let first = tokio::time::timeout(HELLO_WITHIN, first)
            .await
            .map_err(|_| AppError::unavailable("the CLI host does not answer"))?
            .map_err(AppError::internal)?
            .ok_or_else(gone)?;
        let Ok(Event::Hello {
            proto,
            id,
            pid,
            build,
        }) = serde_json::from_str(&first)
        else {
            return Err(AppError::unavailable("not a CLI host"));
        };
        let proto = proto.ok_or_else(|| {
            AppError::unavailable(format!("CLI host {id} speaks no common version"))
        })?;
        let (tx, mut rx) = mpsc::unbounded_channel::<Op>();
        let (closed_tx, closed) = watch::channel(false);
        let shared = Arc::new(Shared::default());
        let mut sending = tokio::spawn(async move {
            while let Some(op) = rx.recv().await {
                let Ok(mut line) = serde_json::to_vec(&op) else {
                    continue;
                };
                line.push(b'\n');
                if w.write_all(&line).await.is_err() || w.flush().await.is_err() {
                    break;
                }
            }
            let _ = w.shutdown().await;
        });
        let (s, host) = (shared.clone(), id.clone());
        tokio::spawn(async move {
            loop {
                // 보내는 쪽을 닫으면 받는 쪽도 놓는다: 이름 있는 파이프는 양쪽을 다 놓아야 끊긴다
                let line = tokio::select! {
                    l = lines.next_line() => l,
                    _ = &mut sending => {
                        tracing::info!(host = %host, "cli host channel closed from this side");
                        break;
                    }
                };
                let line = match line {
                    Ok(Some(l)) => l,
                    end => {
                        tracing::info!(host = %host, error = ?end.err(), "cli host channel ended");
                        break;
                    }
                };
                match serde_json::from_str(&line) {
                    Ok(Event::Reply { req, ok, error }) => {
                        let waiter = s.waiters.lock().expect("waiters").remove(&req);
                        if let Some(t) = waiter {
                            let _ = t.send(error.map_or(Ok(ok), Err));
                        }
                    }
                    Ok(Event::Entry { id, entry }) => {
                        if let Some(t) = s.subs.lock().expect("subs").get(&id) {
                            let _ = t.send(entry);
                        }
                    }
                    Ok(Event::Taken) => s.taken.store(true, Ordering::SeqCst),
                    Ok(Event::Hello { .. } | Event::Unknown) => {}
                    Err(e) => tracing::warn!(error = %e, "unreadable line from the CLI host"),
                }
            }
            sending.abort();
            closed_tx.send_replace(true);
            s.waiters.lock().expect("waiters").clear();
            s.subs.lock().expect("subs").clear();
        });
        Ok(Arc::new(Self {
            id,
            pid,
            build,
            proto,
            tx: Mutex::new(Some(tx)),
            next: AtomicU64::new(1),
            shared,
            closed,
        }))
    }

    fn post(&self, op: Op) -> bool {
        let tx = self.tx.lock().expect("tx");
        tx.as_ref().is_some_and(|t| t.send(op).is_ok())
    }

    async fn ask(&self, within: Duration, op: impl FnOnce(u64) -> Op) -> AppResult<Value> {
        let req = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.shared.waiters.lock().expect("waiters").insert(req, tx);
        // 넣은 뒤에 본다: 끊기며 비운 다음에 넣었으면 답이 오지 않는다
        if self.is_closed() || !self.post(op(req)) {
            self.shared.waiters.lock().expect("waiters").remove(&req);
            return Err(gone());
        }
        match tokio::time::timeout(within, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(AppError::unavailable(e)),
            Ok(Err(_)) => Err(gone()),
            Err(_) => {
                self.shared.waiters.lock().expect("waiters").remove(&req);
                Err(AppError::unavailable("the CLI host does not answer"))
            }
        }
    }

    async fn join(&self, id: &str, op: impl FnOnce(u64) -> Op) -> AppResult<Attached> {
        let (tx, entries) = mpsc::unbounded_channel();
        // 답 바로 뒤에 줄이 오므로 받을 자리를 먼저 만든다
        self.shared
            .subs
            .lock()
            .expect("subs")
            .insert(id.to_string(), tx);
        let joined = self
            .ask(REPLY_WITHIN, op)
            .await
            .and_then(|v| serde_json::from_value::<Joined>(v).map_err(AppError::internal));
        match joined {
            Ok(j) => Ok(Attached {
                pid: j.pid,
                age: Duration::from_millis(j.age_ms),
                info: j.info,
                state: j.state,
                acked: j.acked,
                head: j.head,
                entries,
            }),
            Err(e) => {
                self.shared.subs.lock().expect("subs").remove(id);
                Err(e)
            }
        }
    }

    pub async fn list(&self) -> AppResult<Vec<SessionInfo>> {
        let v = self.ask(REPLY_WITHIN, |req| Op::List { req }).await?;
        serde_json::from_value(v).map_err(AppError::internal)
    }

    pub async fn spawn(&self, s: Spawn) -> AppResult<Attached> {
        let id = s.id.clone();
        // 호스트도 거절하지만, 물어보는 것만으로 듣던 자리를 덮지 않게 먼저 본다
        if self.shared.subs.lock().expect("subs").contains_key(&id) {
            return Err(AppError::unavailable(format!("{id} already has a CLI")));
        }
        let spawn = Box::new(SpawnOp {
            id: s.id,
            program: s.program,
            args: s.args,
            env: s.env,
            cwd: s.cwd,
            temp: s.temp,
            info: s.info,
            state: s.state,
        });
        self.join(&id, |req| Op::Spawn { req, spawn }).await
    }

    pub async fn attach(&self, id: &str) -> AppResult<Attached> {
        let to = id.to_string();
        self.join(id, |req| Op::Attach { req, id: to }).await
    }

    /// CLI 에 한 줄. `tag` 는 다시 붙은 앱 서버가 [`crate::EntryKind::In`] 으로 돌려받는다.
    pub fn write(&self, id: &str, line: String, tag: Value) {
        self.post(Op::Write {
            id: id.into(),
            line,
            tag,
        });
    }

    /// `n` 까지 처리했고 그때의 상태는 `state` 다.
    pub fn ack(&self, id: &str, n: u64, state: Value) {
        self.post(Op::Ack {
            id: id.into(),
            n,
            state,
        });
    }

    /// 끝 줄까지 처리했다: 호스트가 그 CLI 를 잊는다.
    pub fn finish(&self, id: &str, n: u64) {
        self.shared.subs.lock().expect("subs").remove(id);
        self.ack(id, n, Value::Null);
    }

    pub fn kill(&self, id: &str, grace: Duration, why: Why) {
        self.post(Op::Kill {
            id: id.into(),
            grace_ms: grace.as_millis() as u64,
            why,
        });
    }

    /// 맡은 CLI 를 모두 끝내고 호스트도 끝낸다.
    pub async fn end(&self, grace: Duration) -> AppResult<()> {
        let within = grace + Duration::from_secs(10);
        let grace_ms = grace.as_millis() as u64;
        self.ask(within, |req| Op::End { req, grace_ms }).await?;
        Ok(())
    }

    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }

    pub fn is_taken(&self) -> bool {
        self.shared.taken.load(Ordering::SeqCst)
    }

    /// 이 통로로 줄을 받는 CLI 가 없다.
    pub fn is_idle(&self) -> bool {
        self.shared.subs.lock().expect("subs").is_empty()
    }

    /// 보내던 것까지 보내고 끊는다. 맡은 CLI 가 없으면 호스트는 곧 스스로 끝난다.
    pub fn close(&self) {
        self.tx.lock().expect("tx").take();
    }
}
