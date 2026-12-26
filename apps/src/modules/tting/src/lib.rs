//! tting 서비스 어댑터: 로그인 · 마켓 · 클라우드 실행 · 알림. 로그인 토큰은 accounts 의 계정 `tting` 으로 둔다
//! (키 저장소 `accounts/tting/oauth`, 갱신은 accounts 단일 갱신자).

mod country;
pub mod live;
mod notices;
pub mod paths;
pub mod port;

/// 통합 시험이 시각을 정해 바로 부르는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub use crate::notices::{NextPoll, tick};

    pub async fn country_at(
        cache: &crate::CountryCache,
        ctx: &std::sync::Arc<tting_task_manager_runtime::Ctx>,
        now: std::time::SystemTime,
    ) -> Option<String> {
        cache.get_at(ctx, now).await
    }
}

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_accounts::flow::{Request, Target};
use tting_task_manager_accounts::store::{self, Owner};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use country::CountryCache;
pub use live::LiveTting;
pub use notices::spawn_loops;
pub use port::TtingMarket;

pub const ACCOUNT: &str = tting_task_manager_accounts::providers::TTING;

pub fn signed_out() -> AppError {
    AppError::forbidden("tting sign-in required")
        .with_key("server.error.tting_signed_out", Default::default())
}

pub fn adapter(ctx: &Arc<Ctx>) -> LiveTting {
    let c = ctx.config();
    LiveTting {
        api_url: c.tting.api_url,
        mcp_url: c.tting.mcp_url,
        http: tting_task_manager_accounts::http(),
        tokens: Arc::new(tting_task_manager_accounts::CtxTokens(ctx.clone())),
    }
}

/// 설정의 주소로 만든 실제 어댑터.
pub fn live(ctx: &Arc<Ctx>) -> Arc<dyn TtingMarket> {
    Arc::new(adapter(ctx))
}

pub async fn signed_in(ctx: &Ctx) -> bool {
    matches!(store::load_bundle(ctx.secrets.as_ref(), &Owner::account(ACCOUNT)).await, Ok(Some(b)) if !b.needs_reauth)
}

/// 로그인한 사람의 (id, 표시 이름).
fn identity(c: &Config) -> (Option<String>, Option<String>) {
    store::identity_of(
        c.accounts
            .get(ACCOUNT)
            .and_then(|a| a.extra.get("identity")),
    )
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "tting.status", |c, _: NoArgs| async move {
        status(&c).await
    });
    r.handle(&ctx, "tting.check", |c, _: NoArgs| async move {
        Ok(json!({ "items": adapter(&c).check().await }))
    });
    r.handle(&ctx, "tting.sign_in", |c, _: NoArgs| async move {
        let target = Target::tting(&c.config().tting.mcp_url);
        tting_task_manager_accounts::begin(&c, target, Request::default()).await
    });
    r.handle(&ctx, "tting.sign_out", |c, _: NoArgs| async move {
        let known = c.config().accounts.contains_key(ACCOUNT)
            || store::load_bundle(c.secrets.as_ref(), &Owner::account(ACCOUNT))
                .await?
                .is_some();
        if known {
            tting_task_manager_accounts::remove(&c, ACCOUNT).await?;
        }
        notices::forget(&c);
        c.events.changed("tting");
        Ok(json!({"signed_in": false}))
    });
    r
}

async fn status(ctx: &Ctx) -> AppResult<Value> {
    let c = ctx.config();
    let bundle = store::load_bundle(ctx.secrets.as_ref(), &Owner::account(ACCOUNT)).await?;
    let state = match &bundle {
        None => "signed_out",
        Some(b) if b.needs_reauth => "needs_reauth",
        Some(_) => "signed_in",
    };
    let identity = identity(&c).1.filter(|l| !l.is_empty());
    // 브라우저에서 마치기를 기다리는 tting 로그인. 여럿이면 마지막에 시작한 것
    let login = tting_task_manager_accounts::logins()
        .into_iter()
        .rfind(|l| l.provider == ACCOUNT);
    Ok(json!({
        "signed_in": state == "signed_in",
        "state": state,
        "identity": identity,
        "login": login,
        "api_url": c.tting.api_url,
        "mcp_url": c.tting.mcp_url,
        "web_url": paths::WEB_URL,
    }))
}
