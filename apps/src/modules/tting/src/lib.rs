//! tting 서비스 어댑터 (03 §3): 로그인 · 마켓 · 클라우드 실행. 로그인 토큰은 accounts 의 계정 `tting` 으로 둔다
//! (키 저장소 `accounts/tting/oauth`, 갱신은 accounts 단일 갱신자).

pub mod live;
pub mod paths;
pub mod port;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_os_accounts::client::Tokens;
use tting_os_accounts::flow::{Request, Target};
use tting_os_accounts::providers::{Method, TTING};
use tting_os_accounts::store;
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

pub use live::LiveTting;
pub use port::TtingMarket;

pub const ACCOUNT: &str = "tting";

pub fn signed_out() -> AppError {
    AppError::forbidden("tting sign-in required")
        .with_key("server.error.tting_signed_out", Default::default())
}

struct CtxTokens(Arc<Ctx>);

#[async_trait]
impl Tokens for CtxTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        tting_os_accounts::access_token(&self.0, account, resource)
            .await
            .map_err(|e| match e.key() {
                Some(k) if tting_os_accounts::client::is_account_key(k) => signed_out(),
                _ => e,
            })
    }
}

/// 설정의 주소로 만든 실제 어댑터.
pub fn live(ctx: &Arc<Ctx>) -> Arc<dyn TtingMarket> {
    let c = ctx.config();
    Arc::new(LiveTting {
        api_url: c.tting.api_url,
        mcp_url: c.tting.mcp_url,
        http: tting_os_accounts::http_client(),
        tokens: Arc::new(CtxTokens(ctx.clone())),
    })
}

pub async fn signed_in(ctx: &Ctx) -> bool {
    matches!(store::load_bundle(ctx.secrets.as_ref(), ACCOUNT).await, Ok(Some(b)) if !b.needs_reauth)
}

/// `tting.status` · `tting.sign_in` · `tting.sign_out` (01 §5).
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "tting.status", |c, _: NoArgs| async move {
        status(&c).await
    });
    r.handle(&ctx, "tting.sign_in", |c, _: NoArgs| async move {
        let target = Target {
            provider: TTING.id.into(),
            mcp_url: c.config().tting.mcp_url,
            def: Some(&TTING),
        };
        let req = Request {
            // CIMD 문서 주소(os.tting.ai)를 tting 이 아직 받지 않는다 (09 C2). 그때까지 DCR.
            method: Some(Method::Dcr),
            account: Some(ACCOUNT.into()),
            ..Default::default()
        };
        tting_os_accounts::begin(&c, target, req).await
    });
    r.handle(&ctx, "tting.sign_out", |c, _: NoArgs| async move {
        let known = c.config().accounts.contains_key(ACCOUNT)
            || store::load_bundle(c.secrets.as_ref(), ACCOUNT)
                .await?
                .is_some();
        if known {
            tting_os_accounts::remove(&c, ACCOUNT).await?;
        }
        c.events.emit("changed", json!({"scope": "tting"}));
        Ok(json!({"signed_in": false}))
    });
    r
}

async fn status(ctx: &Ctx) -> AppResult<Value> {
    let c = ctx.config();
    let bundle = store::load_bundle(ctx.secrets.as_ref(), ACCOUNT).await?;
    let state = match &bundle {
        None => "signed_out",
        Some(b) if b.needs_reauth => "needs_reauth",
        Some(_) => "signed_in",
    };
    let identity = c
        .accounts
        .get(ACCOUNT)
        .and_then(|a| store::identity_of(a).1);
    Ok(json!({
        "signed_in": state == "signed_in",
        "state": state,
        "identity": identity,
        "api_url": c.tting.api_url,
        "mcp_url": c.tting.mcp_url,
        "web_url": paths::WEB_URL,
    }))
}
