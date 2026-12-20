//! 리모트: 켜 두면 tting 으로 WebSocket 을 열어, 폰 · 웹이 보낸 명령을 허용 목록 안에서 실행하고 대화가 나아가는 것을 올린다.
//! 꺼져 있으면 tting 으로 아무 연결도 열지 않는다.

mod allow;
mod calls;
mod events;
mod link;
mod wire;

/// 통합 시험이 연결 루프를 짧은 시간값으로 바로 돌리는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub use crate::link::Timing;

    pub async fn run(
        ctx: std::sync::Arc<tting_task_manager_runtime::Ctx>,
        rpc: std::sync::Arc<tting_task_manager_server_kit::Rpc>,
        timing: Timing,
    ) {
        crate::link::run(crate::service(&ctx), rpc, timing).await
    }
}

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

const SCOPE: &str = "remote";
const WATCH_FOR: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Off,
    LoginRequired,
    Connecting,
    Online,
    Unavailable,
}

#[derive(Serialize)]
struct Status {
    enabled: bool,
    state: State,
    name: Option<String>,
}

/// 연결을 열어도 되는가.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    Off,
    SignedOut,
    Open,
}

struct Service {
    ctx: Arc<Ctx>,
    link: Mutex<State>,
    /// 방 → 자세한 이벤트를 올리는 끝 시각.
    watching: Mutex<HashMap<String, Instant>>,
}

static SERVICES: OnceLock<Mutex<Vec<(usize, Arc<Service>)>>> = OnceLock::new();

fn service(ctx: &Arc<Ctx>) -> Arc<Service> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = SERVICES
        .get_or_init(Default::default)
        .lock()
        .expect("remote services lock");
    if let Some((_, s)) = all.iter().find(|(k, _)| *k == key) {
        return s.clone();
    }
    let s = Arc::new(Service {
        ctx: ctx.clone(),
        link: Mutex::new(State::Off),
        watching: Mutex::default(),
    });
    all.push((key, s.clone()));
    s
}

impl Service {
    async fn gate(&self) -> Gate {
        if !self.ctx.config().remote.enabled {
            Gate::Off
        } else if !tting_task_manager_tting::signed_in(&self.ctx).await {
            Gate::SignedOut
        } else {
            Gate::Open
        }
    }

    fn link(&self) -> State {
        *self.link.lock().expect("remote link lock")
    }

    fn set(&self, state: State) {
        let old = std::mem::replace(&mut *self.link.lock().expect("remote link lock"), state);
        if old != state {
            tracing::info!(?state, "remote link");
            self.ctx.events.changed(SCOPE);
        }
    }

    /// 설정과 로그인은 지금 값으로 답한다. 연결 루프가 바뀐 설정을 아직 못 보았어도 화면이 옛 상태를 보지 않는다.
    async fn status(&self) -> Status {
        let gate = self.gate().await;
        let state = match gate {
            Gate::Off => State::Off,
            Gate::SignedOut => State::LoginRequired,
            Gate::Open => match self.link() {
                State::Off | State::Connecting => State::Connecting,
                s => s,
            },
        };
        Status {
            enabled: gate != Gate::Off,
            state,
            name: computer_name().await,
        }
    }

    fn watch(&self, session: &str) -> Duration {
        let now = Instant::now();
        let mut w = self.watching.lock().expect("remote watching lock");
        w.retain(|_, until| *until > now);
        w.insert(session.to_string(), now + WATCH_FOR);
        WATCH_FOR
    }

    fn watched(&self, session: &str) -> bool {
        let w = self.watching.lock().expect("remote watching lock");
        w.get(session).is_some_and(|until| *until > Instant::now())
    }
}

async fn computer_name() -> Option<String> {
    let name = tokio::task::spawn_blocking(tting_task_manager_platform::computer_name).await;
    name.ok().flatten()
}

/// 허용 목록 가운데 앱 RPC 로 넘기는 명령.
pub fn app_methods() -> impl Iterator<Item = &'static str> {
    allow::methods().filter(|m| ![allow::HELLO, allow::WATCH].contains(m))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "remote.status", |c, _: NoArgs| async move {
        Ok(service(&c).status().await)
    });
    r
}

/// `rpc` 는 app-server 가 다 만든 앱 RPC 다. 폰 · 웹이 보낸 명령을 그것으로 부른다.
pub fn spawn_loops(ctx: Arc<Ctx>, rpc: Arc<Rpc>) {
    if tting_task_manager_runtime::loops_disabled() {
        return;
    }
    tokio::spawn(link::run(service(&ctx), rpc, link::Timing::default()));
}
