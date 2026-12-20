//! ServerWatchdog — 앱 서버를 자식으로 띄우고 감시한다.
//! 10초 주기 · 3초 제한 · 2회 연속 실패 → 재기동 · 15초 쿨다운. 이미 떠 있는 서버는 건드리지 않는다.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tting_task_manager_server_kit::{SCREEN_ENV, SCREEN_STDIN};

const INTERVAL: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(3);
const COOLDOWN: Duration = Duration::from_secs(15);
const FAIL_LIMIT: u32 = 2;
/// 0.1.80 까지 따로 돌던 memory 서버의 기본 포트. 남아 있으면 같은 memory.sqlite 를 쓰므로 끈다.
const LEGACY_MEMORY_PORT: u16 = 7991;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Healthy,
    /// 앱을 켜고 처음 띄우는 중. 죽은 서버를 다시 띄우는 `Recovering` 과 달리 화면에 띠를 띄우지 않는다.
    Starting,
    Recovering,
    Down,
}

impl State {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            State::Healthy => "healthy",
            State::Starting => "starting",
            State::Recovering => "recovering",
            State::Down => "down",
        }
    }
}

struct Server {
    bin: &'static str,
    fails: u32,
    last_restart: Option<Instant>,
    child: Option<Child>,
    state: State,
}

impl Server {
    fn new(bin: &'static str) -> Self {
        Self {
            bin,
            fails: 0,
            last_restart: None,
            child: None,
            state: State::Healthy,
        }
    }

    fn begin_start(&mut self) {
        self.state = match self.last_restart {
            None => State::Starting,
            Some(_) => State::Recovering,
        };
        self.last_restart = Some(Instant::now());
    }
}

fn overall(servers: &[Server]) -> State {
    let any = |state| servers.iter().any(|s| s.state == state);
    [State::Recovering, State::Down, State::Starting]
        .into_iter()
        .find(|s| any(*s))
        .unwrap_or(State::Healthy)
}

#[derive(Clone)]
pub(crate) struct Watchdog {
    /// 앞서 남은 서버(옛 판일 수 있다)는 처음 한 번 갈아 띄운다.
    replace_strays: Arc<Mutex<bool>>,
    servers: Arc<Mutex<Vec<Server>>>,
    state: Arc<Mutex<State>>,
    poke: Arc<Notify>,
    /// 종료 중에는 죽어 가는 서버를 다시 띄우지 않는다 (띄우면 앱이 끝난 뒤에도 남는다).
    stopping: Arc<AtomicBool>,
    client: reqwest::Client,
    screen: Arc<str>,
}

impl Watchdog {
    /// `screen` 은 앱 서버가 화면의 요청을 알아보는 값.
    pub(crate) fn new(screen: &str) -> Self {
        Self {
            screen: screen.into(),
            replace_strays: Arc::new(Mutex::new(true)),
            servers: Arc::new(Mutex::new(vec![Server::new(
                "tting-task-manager-app-server",
            )])),
            state: Arc::new(Mutex::new(State::Healthy)),
            poke: Arc::new(Notify::new()),
            stopping: Arc::new(AtomicBool::new(false)),
            client: tting_task_manager_server_kit::loopback_client(Some(TIMEOUT)),
        }
    }

    pub(crate) fn state(&self) -> State {
        *self.state.lock().expect("state")
    }

    /// SSE 끊김 등에서 바로 점검한다.
    pub(crate) fn poke(&self) {
        self.poke.notify_one();
    }

    pub(crate) fn spawn(&self, app: AppHandle) {
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                me.tick(&app, false).await;
                tokio::select! {
                    _ = tokio::time::sleep(INTERVAL) => {}
                    _ = me.poke.notified() => {}
                }
            }
        });
    }

    /// 내가 띄운 서버는 다시 띄우고, 죽은 서버는 띄운다 (포트를 바꾼 뒤 · 트레이 메뉴).
    pub(crate) async fn restart_now(&self, app: &AppHandle) {
        self.tick(app, true).await;
    }

    async fn healthy(&self, base: &str) -> bool {
        self.health_pid(base).await.is_some()
    }

    /// health 가 tting-task-manager 서버로 답하면 그 PID.
    async fn health_pid(&self, base: &str) -> Option<u32> {
        let r = self
            .client
            .get(format!("{base}/api/v1/health"))
            .send()
            .await
            .ok()?;
        if !r.status().is_success() {
            return None;
        }
        let v: serde_json::Value = r.json().await.ok()?;
        (v["ok"] == true).then(|| v["pid"].as_u64().unwrap_or(0) as u32)
    }

    async fn tick(&self, app: &AppHandle, force: bool) {
        if self.stopping.load(Ordering::SeqCst) {
            return;
        }
        let ports = crate::rpc::ports();
        let app_base = ports.app_url();
        let n = self.servers.lock().expect("servers").len();
        let replace = std::mem::take(&mut *self.replace_strays.lock().expect("strays"));
        if replace {
            let legacy = format!(
                "http://{}:{LEGACY_MEMORY_PORT}",
                tting_task_manager_base::ports::HOST
            );
            for base in [&app_base, &legacy] {
                if let Some(pid) = self.health_pid(base).await.filter(|p| *p != 0) {
                    let ours = self
                        .servers
                        .lock()
                        .expect("servers")
                        .iter_mut()
                        .any(|s| s.child.as_ref().is_some_and(|c| c.id() == pid));
                    if !ours {
                        tracing::info!(pid, "replacing leftover server");
                        let _ = tting_task_manager_platform::kill_tree(pid, Duration::from_secs(5));
                    }
                }
            }
        }
        for i in 0..n {
            let base = &app_base;
            let ok = self.healthy(base).await;
            let need = {
                let mut s = self.servers.lock().expect("servers");
                let s = &mut s[i];
                let ours = s
                    .child
                    .as_mut()
                    .map(|c| matches!(c.try_wait(), Ok(None)))
                    .unwrap_or(false);
                if ok && !(force && ours) {
                    s.fails = 0;
                    s.state = State::Healthy;
                    false
                } else {
                    if !ok {
                        s.fails += 1;
                    }
                    let cooled = s
                        .last_restart
                        .map(|t| t.elapsed() >= COOLDOWN)
                        .unwrap_or(true);
                    // 처음 기동은 바로 띄운다
                    let first = s.last_restart.is_none() && s.child.is_none();
                    (force || first || s.fails >= FAIL_LIMIT) && (cooled || force)
                }
            };
            if need {
                self.restart(app, i, base).await;
            }
        }
        self.publish(app);
    }

    async fn restart(&self, app: &AppHandle, i: usize, base: &str) {
        let bin = {
            let mut s = self.servers.lock().expect("servers");
            if self.stopping.load(Ordering::SeqCst) {
                return;
            }
            let s = &mut s[i];
            s.begin_start();
            if let Some(mut c) = s.child.take() {
                let _ = tting_task_manager_platform::kill_tree(c.id(), Duration::from_secs(3));
                let _ = c.wait();
            }
            s.bin
        };
        self.publish(app);
        let spawned = match find_binary(bin) {
            Some(path) => {
                let mut cmd = Command::new(&path);
                // 서버 안의 다른 모듈(doctor · chat · runs)은 이 환경 변수로 서로를 찾는다
                let ports = crate::rpc::ports();
                cmd.env("TTING_TASK_MANAGER_APP_PORT", ports.app_port().to_string())
                    .env(SCREEN_ENV, SCREEN_STDIN)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                tting_task_manager_platform::prepare_command(&mut cmd);
                let mut servers = self.servers.lock().expect("servers");
                if self.stopping.load(Ordering::SeqCst) {
                    return;
                }
                match cmd.spawn() {
                    Ok(mut c) => {
                        if let Some(mut pipe) = c.stdin.take()
                            && let Err(e) = writeln!(pipe, "{}", self.screen)
                        {
                            tracing::error!(error = %e, "screen value not handed over");
                        }
                        tracing::info!(bin, path = %path.display(), "server started");
                        servers[i].child = Some(c);
                        true
                    }
                    Err(e) => {
                        tracing::error!(bin, error = %e, "server start failed");
                        false
                    }
                }
            }
            None => {
                tracing::error!(bin, "server binary not found");
                false
            }
        };
        let mut up = false;
        if spawned {
            for _ in 0..8 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if self.healthy(base).await {
                    up = true;
                    break;
                }
            }
        }
        let mut s = self.servers.lock().expect("servers");
        s[i].state = if up { State::Healthy } else { State::Down };
        if up {
            s[i].fails = 0;
        }
    }

    fn publish(&self, app: &AppHandle) {
        let next = overall(&self.servers.lock().expect("servers"));
        let mut cur = self.state.lock().expect("state");
        if *cur != next {
            *cur = next;
            let _ = app.emit("tting-task-manager://watchdog", next.as_str());
        }
    }

    /// 앱을 끝낼 때 내가 띄운 자식만 정리한다.
    pub(crate) fn shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        for s in self.servers.lock().expect("servers").iter_mut() {
            if let Some(mut c) = s.child.take() {
                let _ = tting_task_manager_platform::kill_tree(c.id(), Duration::from_secs(5));
                let _ = c.wait();
            }
        }
    }
}

/// 실행 파일 옆 → (macOS) 묶음 Resources → 개발 target/debug 순.
pub(crate) fn find_binary(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.to_path_buf());
        dirs.push(dir.join("../Resources"));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../target/debug"));
    dirs.into_iter()
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_start_is_not_reported_as_a_recovery() {
        let mut servers = vec![Server::new("app"), Server::new("other")];
        assert_eq!(overall(&servers), State::Healthy);

        servers[0].begin_start();
        assert_eq!(overall(&servers), State::Starting);
        assert_eq!(overall(&servers).as_str(), "starting");
        servers[0].state = State::Healthy;
        assert_eq!(overall(&servers), State::Healthy);

        servers[0].begin_start();
        servers[1].begin_start();
        assert_eq!(
            (servers[0].state, servers[1].state),
            (State::Recovering, State::Starting)
        );
        assert_eq!(overall(&servers), State::Recovering);

        servers[0].state = State::Down;
        assert_eq!(
            overall(&servers),
            State::Down,
            "처음 띄우다 못 띄운 것은 알린다"
        );
    }
}
