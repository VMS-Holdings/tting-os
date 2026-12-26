//! 플러그인 프로세스 — stdin/stdout 줄 단위 JSON-RPC 2.0.
//! 호스트 요청 id 는 정수, 플러그인 역요청 id 는 `"p:<n>"` 문자열.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};
use tting_task_manager_base::{AppError, AppResult};

/// 사용자에게 그대로 보여 줄 오류 코드.
pub const USER_ERROR: i64 = -32000;

pub type ReverseFuture = Pin<Box<dyn Future<Output = Result<Value, (i64, String)>> + Send>>;
/// 역요청 처리기 (`host.*`).
pub type Reverse = Arc<dyn Fn(String, Value) -> ReverseFuture + Send + Sync>;

pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub log: PathBuf,
    pub sandbox: tting_task_manager_platform::sandbox::Sandbox,
}

type Pending = Mutex<HashMap<u64, oneshot::Sender<Result<Value, (i64, String)>>>>;

pub struct Proc {
    id: String,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    pending: Arc<Pending>,
    next: AtomicU64,
    child: Mutex<Option<Child>>,
    alive: Arc<AtomicBool>,
}

async fn write_line(stdin: &Mutex<Option<ChildStdin>>, v: &Value) -> bool {
    let mut g = stdin.lock().await;
    let Some(w) = g.as_mut() else { return false };
    let line = format!("{v}\n");
    w.write_all(line.as_bytes()).await.is_ok() && w.flush().await.is_ok()
}

/// 자식에게 물려줄 환경변수. 앱 서버 환경의 DB 비밀번호 같은 값이 새지 않게 허용 목록만 넘긴다.
const INHERIT_ENV: [&str; 17] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "TMPDIR",
    "TMP",
    "TEMP",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "SystemRoot",
    "windir",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PATHEXT",
];

pub fn inherited_env() -> Vec<(String, String)> {
    INHERIT_ENV
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
        .collect()
}

/// `dispose` 응답을 기다리는 시간. 플러그인은 이 안에 하던 일을 끝내거나 이어서 할 수 있게 저장한다.
const DISPOSE_GRACE: Duration = Duration::from_secs(30);

impl Proc {
    pub fn spawn(id: &str, spec: SpawnSpec, reverse: Reverse) -> AppResult<Arc<Self>> {
        if let Some(d) = spec.log.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&spec.log)
            .map_err(AppError::internal)?;
        let mut cmd = Command::from(
            tting_task_manager_platform::sandbox::command(&spec.program, &spec.sandbox)
                .map_err(|e| AppError::unavailable(format!("plugin {id} sandbox: {e}")))?,
        );
        tting_task_manager_platform::prepare_tokio_command(&mut cmd);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .env_clear()
            .kill_on_drop(true);
        for (k, v) in inherited_env().into_iter().chain(spec.env.iter().cloned()) {
            cmd.env(k, v);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::unavailable(format!("plugin {id} failed to start: {e}")))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take()));
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::internal("no stdout"))?;
        let pending: Arc<Pending> = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let p = Arc::new(Self {
            id: id.to_string(),
            stdin: stdin.clone(),
            pending: pending.clone(),
            next: AtomicU64::new(1),
            child: Mutex::new(Some(child)),
            alive: alive.clone(),
        });
        let pid = id.to_string();
        let me = Arc::downgrade(&p);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(line) else {
                    tracing::warn!(plugin = %pid, "non-JSON output: {}", loggable(line));
                    continue;
                };
                if let Some(method) = msg.get("method").and_then(Value::as_str) {
                    // id 없는 알림은 무시한다.
                    let Some(rid) = msg.get("id").cloned() else {
                        continue;
                    };
                    let method = method.to_string();
                    let params = msg.get("params").cloned().unwrap_or(Value::Null);
                    let rev = reverse.clone();
                    let stdin = stdin.clone();
                    tokio::spawn(async move {
                        let resp = match rev(method, params).await {
                            Ok(r) => json!({"jsonrpc": "2.0", "id": rid, "result": r}),
                            Err((code, message)) => {
                                json!({"jsonrpc": "2.0", "id": rid, "error": {"code": code, "message": message}})
                            }
                        };
                        write_line(&stdin, &resp).await;
                    });
                    continue;
                }
                let Some(id) = msg.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let Some(tx) = pending.lock().await.remove(&id) else {
                    continue;
                };
                let r = match msg.get("error") {
                    Some(e) if !e.is_null() => Err((
                        e["code"].as_i64().unwrap_or(-32603),
                        e["message"].as_str().unwrap_or("error").to_string(),
                    )),
                    _ => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = tx.send(r);
            }
            alive.store(false, Ordering::SeqCst);
            let status = match me.upgrade() {
                Some(p) => p.exit_status().await,
                None => None,
            };
            let why = match &status {
                Some(s) => format!(
                    "plugin process exited ({})",
                    tting_task_manager_platform::describe_exit(s)
                ),
                None => "plugin process exited".to_string(),
            };
            if status.is_some_and(|s| !s.success()) {
                tracing::warn!(plugin = %pid, "{why}");
            }
            for (_, tx) in pending.lock().await.drain() {
                let _ = tx.send(Err((-32603, why.clone())));
            }
        });
        Ok(p)
    }

    /// stdout 이 닫힌 뒤 끝난 프로세스의 종료 상태. 끄는 중(`shutdown`)이라 이미 가져갔거나 2초 안에 안 끝나면 `None`.
    async fn exit_status(&self) -> Option<std::process::ExitStatus> {
        tokio::time::timeout(Duration::from_secs(2), async {
            let mut g = self.child.lock().await;
            g.as_mut()?.wait().await.ok()
        })
        .await
        .ok()
        .flatten()
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> AppResult<Value> {
        if !self.is_alive() {
            return Err(not_running(&self.id));
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if !write_line(&self.stdin, &msg).await {
            self.pending.lock().await.remove(&id);
            return Err(not_running(&self.id));
        }
        match tokio::time::timeout(timeout, rx).await {
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(AppError::unavailable(format!(
                    "plugin {} {method} timed out ({}s)",
                    self.id,
                    timeout.as_secs()
                ))
                .with_key(
                    "server.error.plugin_timeout",
                    tting_task_manager_base::vars(&[("id", &self.id), ("method", method)]),
                ))
            }
            Ok(Err(_)) => Err(not_running(&self.id)),
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err((code, m)))) if code == USER_ERROR => Err(AppError::invalid(m)),
            Ok(Ok(Err((-32601, m)))) => Err(AppError::not_found(format!("{}: {m}", self.id))),
            Ok(Ok(Err((_, m)))) => Err(AppError::internal(format!("plugin {}: {m}", self.id))),
        }
    }

    /// 답을 받지 않는 JSON-RPC 알림 (`id` 없음).
    pub async fn notify(&self, method: &str, params: Value, timeout: Duration) {
        if !self.is_alive() {
            return;
        }
        let msg = json!({"jsonrpc": "2.0", "method": method, "params": params});
        let _ = tokio::time::timeout(timeout, write_line(&self.stdin, &msg)).await;
    }

    /// `dispose` (최대 30초) → stdin 닫기 → 5초 안에 안 끝나면 프로세스 트리째 끝낸다.
    pub async fn shutdown(&self) {
        if self.is_alive() {
            let _ = self.request("dispose", json!({}), DISPOSE_GRACE).await;
        }
        self.stdin.lock().await.take();
        if let Some(mut c) = self.child.lock().await.take()
            && tokio::time::timeout(Duration::from_secs(5), c.wait())
                .await
                .is_err()
        {
            if let Some(pid) = c.id() {
                let _ = tokio::task::spawn_blocking(move || {
                    tting_task_manager_platform::kill_tree(pid, Duration::from_secs(1))
                })
                .await;
            }
            let _ = c.kill().await;
        }
        self.alive.store(false, Ordering::SeqCst);
    }
}

/// 깨진 요청에는 `host.set_secret` 의 값이 들어 있을 수 있어 길이만 남긴다.
fn loggable(line: &str) -> String {
    if line.contains(['"', '{']) {
        format!("a broken message of {} bytes", line.len())
    } else {
        tting_task_manager_scrub::scrubbed_line(line, 200)
    }
}

fn not_running(id: &str) -> AppError {
    AppError::unavailable(format!("plugin {id} is not running")).with_key(
        "server.error.plugin_not_running",
        tting_task_manager_base::vars(&[("id", id)]),
    )
}

#[cfg(test)]
mod tests {
    use super::loggable;

    #[test]
    fn a_broken_message_is_logged_without_its_content() {
        let cut = r#"{"method":"host.set_secret","params":{"key":"inlet.a.key","value":"hunter2"#;
        for line in [cut, r#"  "value": "hunter2""#] {
            assert!(!loggable(line).contains("hunter2"), "{line}");
        }
        assert_eq!(loggable("starting up"), "starting up");
    }
}
