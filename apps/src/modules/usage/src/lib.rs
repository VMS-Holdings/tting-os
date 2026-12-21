//! 사용 정보: 사람이 연 화면과 누른 기능을 tting.ai 를 거쳐 GA4 로 보낸다 (설정 `telemetry.usage`).
//! 「공개」를 고르기 전과 「비공개」에서는 모으지도 보내지도 않는다. 사람이 쓴 글 · 이름 · 파일 · id 는 싣지 않는다.

mod actions;
mod log;
mod send;

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{Observer, Rpc, require_screen};

use crate::actions::Action;
use crate::log::Log;

/// 설치본이 아니어도 보낸다 (개발 중에 가짜 서버로 확인할 때).
const SEND_ENV: &str = "TTING_TASK_MANAGER_USAGE";
const FLUSH_EVERY: Duration = Duration::from_secs(60);
/// 앱을 끌 때 남은 이벤트를 보내려고 기다리는 시간.
const LAST_FLUSH: Duration = Duration::from_secs(2);

/// 통합 시험이 주기를 기다리지 않고 보낸다.
#[cfg(feature = "testing")]
pub mod testing {
    pub async fn flush(ctx: &std::sync::Arc<tting_task_manager_runtime::Ctx>) {
        crate::service(ctx).flush().await
    }
}

struct Service {
    ctx: Arc<Ctx>,
    log: Mutex<Log>,
    sender: tokio::sync::Mutex<send::Sender>,
}

static SERVICES: OnceLock<Mutex<Vec<(usize, Arc<Service>)>>> = OnceLock::new();

fn service(ctx: &Arc<Ctx>) -> Arc<Service> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = SERVICES
        .get_or_init(Default::default)
        .lock()
        .expect("usage services lock");
    if let Some((_, s)) = all.iter().find(|(k, _)| *k == key) {
        return s.clone();
    }
    let s = Arc::new(Service {
        ctx: ctx.clone(),
        log: Mutex::default(),
        sender: Default::default(),
    });
    all.push((key, s.clone()));
    s
}

impl Service {
    fn shared(&self) -> bool {
        self.ctx.config().telemetry.usage == Some(true)
    }

    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().expect("usage log lock")
    }

    fn act(&self, a: Action) {
        if self.shared() {
            self.log().act(a, Utc::now());
        }
    }

    async fn flush(&self) {
        let mut sender = self.sender.lock().await;
        if self.shared() {
            self.log().settle(Utc::now());
            sender.send(&self.ctx, &self.log).await;
        } else {
            self.log().clear();
            sender.forget(&self.ctx);
        }
    }
}

#[derive(Deserialize)]
struct ViewArgs {
    path: String,
}

#[derive(Deserialize)]
struct FrontArgs {
    on: bool,
}

#[derive(Deserialize)]
struct TrackArgs {
    name: String,
}

/// 화면이 스스로 알리는 것. 나머지 기능은 [`observer`] 가 RPC 에서 센다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    // 화면을 새로 열었다. 경로는 화면이 만들고 id 를 싣지 않는다.
    r.handle(&ctx, "usage.view", |c, a: ViewArgs| async move {
        require_screen()?;
        if !log::is_path(&a.path) {
            return Err(AppError::invalid("not a screen path"));
        }
        let s = service(&c);
        // 켜기 전에 연 화면도 기억해 둔다: 「공개」를 고른 순간 보고 있던 화면부터 센다.
        s.log().view(a.path, Utc::now(), s.shared());
        Ok(json!({"ok": true}))
    });
    // 창이 앞에 있는지. 뒤로 가 있는 동안은 보고 있는 것으로 세지 않는다.
    r.handle(&ctx, "usage.front", |c, a: FrontArgs| async move {
        require_screen()?;
        let s = service(&c);
        s.log().front(a.on, Utc::now(), s.shared());
        Ok(json!({"ok": true}))
    });
    // 다른 RPC 를 부르지 않는 기능.
    r.handle(&ctx, "usage.track", |c, a: TrackArgs| async move {
        require_screen()?;
        let action = actions::from_screen(&a.name)
            .ok_or_else(|| AppError::invalid(format!("unknown event: {}", a.name)))?;
        service(&c).act(action);
        Ok(json!({"ok": true}))
    });
    r
}

/// 화면에서 온 RPC 가 끝까지 되면 그 기능을 쓴 것으로 센다. AI · 플러그인 · 리모트가 부른 것은 화면 요청이 아니라 오지 않는다.
pub fn observer(ctx: Arc<Ctx>) -> Observer {
    Arc::new(move |method, args| {
        let action = actions::of(method, args)?;
        let ctx = ctx.clone();
        Some(Box::new(move || {
            let s = service(&ctx);
            s.act(action);
            // 「공개」로 바꾼 순간 보고 있던 화면부터 센다.
            if s.shared() {
                s.log().resume(Utc::now());
            }
        }))
    })
}

fn sends() -> bool {
    let installed = tting_task_manager_base::RELEASE && !tting_task_manager_platform::is_dev_home();
    installed || std::env::var_os(SEND_ENV).is_some_and(|v| !v.is_empty())
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    if !sends() {
        return;
    }
    let s = service(&ctx);
    tting_task_manager_runtime::every("usage.flush", FLUSH_EVERY, move || {
        let s = s.clone();
        async move {
            s.flush().await;
            AppResult::Ok(())
        }
    });
}

/// 앱을 끌 때 남은 이벤트를 보낸다.
pub async fn shutdown(ctx: &Arc<Ctx>) {
    if !sends() {
        return;
    }
    let s = service(ctx);
    s.log().front(false, Utc::now(), s.shared());
    if tokio::time::timeout(LAST_FLUSH, s.flush()).await.is_err() {
        tracing::debug!("usage events left unsent");
    }
}
