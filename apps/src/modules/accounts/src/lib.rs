//! 서드파티 MCP 계정 연결. 앱 서버에서만 돈다: 연결 흐름 · 콜백 · 단일 갱신자 · `accounts.*` RPC.
//! 토큰은 키 저장소에만 있고, 다른 프로세스는 내부 RPC `accounts.access_token` 으로 받아 간다.

pub mod client;
pub mod clients;
pub mod discover;
pub mod flow;
pub mod login;
pub mod oauth;
pub mod providers;
pub mod refresher;
pub mod store;

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::EditOp;
use tting_os_i18n::Vars;
use tting_os_mcp::{Http, LiveHttp};
use tting_os_runtime::Ctx;
use tting_os_secrets::{SecretKey, SecretString};
use tting_os_server_kit::{AgentClient, NoArgs, NoticeLevel, Rpc};

use crate::clients::{ClientCache, MemoryClientCache, SqliteClientCache};
use crate::flow::{CallbackQuery, Connected, Env, Flows, Outcome, Request, Target};
use crate::providers::{CUSTOM, CUSTOM_NAME_KEY, Login, Method, PROVIDERS};
use crate::refresher::{Deps, Issued, Refresher};

const KICK_TIMEOUT: Duration = Duration::from_secs(5);
const REFRESH_EVERY: Duration = Duration::from_secs(60);

/// 단일 갱신자가 프로세스에 하나여야 해서 Ctx 마다가 아니라 프로세스에 하나 둔다.
#[derive(Default)]
struct Accounts {
    flows: Flows,
    refresher: Refresher,
    memory_clients: Arc<MemoryClientCache>,
    http: Arc<LiveHttp>,
}

static ACCOUNTS: LazyLock<Accounts> = LazyLock::new(Accounts::default);

fn client_cache(ctx: &Ctx) -> Arc<dyn ClientCache> {
    match ctx.stores.app.clone() {
        Some(s) => Arc::new(SqliteClientCache(s)),
        None => ACCOUNTS.memory_clients.clone(),
    }
}

/// 앱 서버가 바깥으로 쓰는 HTTP 하나.
pub fn http() -> Arc<dyn Http> {
    ACCOUNTS.http.clone()
}

fn env(ctx: &Ctx) -> Env {
    let cfg = ctx.config();
    Env {
        redirect_uri: flow::redirect_uri(cfg.ports.app_port()),
        cfg,
        paths: ctx.paths.clone(),
        http: ACCOUNTS.http.clone(),
        secrets: ctx.secrets.clone(),
        clients: client_cache(ctx),
        mailbox: Arc::new(tting_os_mail::LiveMailbox),
        cimd_url: flow::CIMD_URL.into(),
    }
}

fn notify_reauth(ctx: &Ctx) -> impl Fn(&str) + Send + Sync + '_ {
    move |account: &str| {
        ctx.events.changed("accounts");
        ctx.events.notice(
            NoticeLevel::Warn,
            "server.notice.account_needs_reauth",
            json!({"account": account}),
            Some(settings_route()),
        );
    }
}

fn deps<'a>(ctx: &'a Ctx, on_reauth: &'a (dyn Fn(&str) + Send + Sync)) -> Deps<'a> {
    Deps {
        secrets: ctx.secrets.as_ref(),
        http: ACCOUNTS.http.as_ref(),
        on_reauth,
    }
}

async fn issue(ctx: &Ctx, account: &str, resource: Option<&str>) -> AppResult<Issued> {
    let on_reauth = notify_reauth(ctx);
    ACCOUNTS
        .refresher
        .access_token(
            &deps(ctx, &on_reauth),
            &account.trim().to_ascii_lowercase(),
            resource,
        )
        .await
}

/// 앱 서버 안에서 계정 토큰이 필요한 곳(outputs 등)이 부른다. 갱신은 단일 갱신자가 한다.
pub async fn access_token(ctx: &Ctx, account: &str, resource: Option<&str>) -> AppResult<String> {
    Ok(issue(ctx, account, resource).await?.access_token)
}

/// `source` 쪽 토큰. 계정을 주면 그 계정, 없으면 그 소스의 첫 계정. 연결된 계정이 없으면 `None`.
pub async fn source_token(
    ctx: &Ctx,
    source: &str,
    account: Option<&str>,
) -> AppResult<Option<String>> {
    let account = match account.filter(|a| !a.is_empty()) {
        Some(a) => a.to_string(),
        None => match ctx.account_for_source(source) {
            Some(a) => a,
            None => return Ok(None),
        },
    };
    match access_token(ctx, &account, None).await {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.key() == Some(client::NOT_CONNECTED) => Ok(None),
        Err(e) => Err(e),
    }
}

/// 앱 서버 안의 [`client::Tokens`]: 단일 갱신자에게 바로 받는다.
pub struct CtxTokens(pub Arc<Ctx>);

#[async_trait::async_trait]
impl client::Tokens for CtxTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        access_token(&self.0, account, resource).await
    }

    async fn password(&self, account: &str) -> AppResult<SecretString> {
        password(&self.0, account).await
    }
}

/// 아이디 · 비밀번호 로그인 계정의 비밀번호. 키 저장소는 앱 서버만 연다.
pub async fn password(ctx: &Ctx, account: &str) -> AppResult<SecretString> {
    let account = account.trim().to_ascii_lowercase();
    store::load_password(ctx.secrets.as_ref(), &account)
        .await?
        .ok_or_else(|| client::not_connected(&account))
}

#[derive(Debug, Deserialize)]
struct ConnectArgs {
    provider: String,
    #[serde(flatten)]
    req: Request,
}

#[derive(Debug, Deserialize)]
struct CustomArgs {
    url: String,
    #[serde(flatten)]
    req: Request,
}

#[derive(Debug, Deserialize)]
struct AccountArgs {
    account: String,
}

#[derive(Debug, Deserialize)]
struct WriteArgs {
    account: String,
    enabled: bool,
}

#[derive(Debug, Deserialize)]
struct MyAppArgs {
    provider: String,
    client_id: String,
    secret: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenArgs {
    account: String,
    resource: Option<String>,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "accounts.list", |c, _: NoArgs| async move {
        list(&c).await
    });
    r.handle(&ctx, "accounts.connect", |c, a: ConnectArgs| async move {
        let p = providers::provider(&a.provider)?;
        if !p.oauth() {
            return Err(
                AppError::invalid(format!("{}: no OAuth sign-in", p.id)).keyed(
                    "server.error.login_not_supported",
                    "provider",
                    p.id,
                ),
            );
        }
        let t = Target::builtin(p);
        begin(&c, t, a.req).await
    });
    r.handle(
        &ctx,
        "accounts.add_custom_mcp",
        |c, a: CustomArgs| async move { begin(&c, Target::custom(&a.url)?, a.req).await },
    );
    r.handle(&ctx, "accounts.remove", |c, a: AccountArgs| async move {
        remove(&c, &a.account).await
    });
    r.handle(&ctx, "accounts.set_write", |c, a: WriteArgs| async move {
        set_write(&c, &a.account, a.enabled).await
    });
    r.handle(&ctx, "accounts.set_my_app", |c, a: MyAppArgs| async move {
        set_my_app(&c, a).await
    });
    r.handle(
        &ctx,
        "accounts.set_login",
        |c, a: login::LoginArgs| async move { set_login(&c, a).await },
    );
    r
}

async fn set_login(ctx: &Arc<Ctx>, a: login::LoginArgs) -> AppResult<Value> {
    let provider = a.provider.clone();
    let saved = login::save(&env(ctx), a).await?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    tracing::info!(provider = %provider, accounts = ?saved.accounts, "login saved");
    for src in saved.sources {
        tokio::spawn(collect_now(ctx.clone(), src));
    }
    Ok(json!({"accounts": saved.accounts, "identity": saved.identity.label}))
}

pub fn internal_rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "accounts.access_token",
        |c, a: TokenArgs| async move {
            let i = issue(&c, &a.account, a.resource.as_deref()).await?;
            Ok(json!({"access_token": i.access_token, "expires_at": i.expires_at}))
        },
    );
    r.handle(&ctx, "accounts.password", |c, a: AccountArgs| async move {
        let p = password(&c, &a.account).await?;
        Ok(json!({"password": p.expose()}))
    });
    r
}

pub fn router(ctx: Arc<Ctx>) -> Router {
    Router::new().route(flow::CALLBACK_PATH, get(callback).with_state(ctx))
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    tting_os_runtime::every("accounts.refresh", REFRESH_EVERY, move || {
        let ctx = ctx.clone();
        async move {
            let names: Vec<String> = ctx.config().accounts.keys().cloned().collect();
            let on_reauth = notify_reauth(&ctx);
            ACCOUNTS
                .refresher
                .refresh_due(&deps(&ctx, &on_reauth), &names)
                .await;
            Ok(())
        }
    });
}

pub async fn begin(ctx: &Arc<Ctx>, target: Target, req: Request) -> AppResult<Outcome> {
    let e = env(ctx);
    let (out, device) = ACCOUNTS.flows.begin(&e, target, req).await?;
    if let Some(w) = device {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let res = flow::poll_device(&e, w).await;
            connected(&ctx, res);
        });
    }
    Ok(out)
}

async fn callback(State(ctx): State<Arc<Ctx>>, Query(q): Query<CallbackQuery>) -> Response {
    let res = ACCOUNTS.flows.finish(&env(&ctx), q).await;
    let (status, ok, detail) = match &res {
        Ok(c) => (StatusCode::OK, true, who(&ctx, c)),
        Err(e @ (AppError::Invalid(_) | AppError::Forbidden(_))) => {
            (StatusCode::BAD_REQUEST, false, message(&ctx, e))
        }
        Err(e) => (StatusCode::BAD_GATEWAY, false, message(&ctx, e)),
    };
    connected(&ctx, res);
    (status, page(&ctx, ok, &detail)).into_response()
}

fn message(ctx: &Ctx, e: &AppError) -> String {
    match e.key() {
        Some(k) => ctx.t(k, &e.vars().clone().into_iter().collect()),
        None => tting_os_scrub::scrubbed_line(&e.to_string(), 300),
    }
}

/// 이름 없이 ID 만 확인된 계정(tting)은 제공자 이름으로 보인다.
fn who(ctx: &Ctx, c: &Connected) -> String {
    match c.identity.label.as_str() {
        "" => ctx.t(c.name_key, &Vars::new()),
        l => l.to_string(),
    }
}

fn connected(ctx: &Arc<Ctx>, res: AppResult<Connected>) {
    match res {
        Ok(c) => {
            if let Err(e) = ctx.reload_config() {
                tracing::warn!(error = %e, "config reload after connect failed");
            }
            ctx.events.changed("accounts");
            ctx.events.notice(
                NoticeLevel::Info,
                "server.notice.account_connected",
                json!({"provider": ctx.t(c.name_key, &Vars::new()), "identity": who(ctx, &c)}),
                Some(settings_route()),
            );
            tracing::info!(provider = %c.provider, account = %c.account, "account connected");
            if let Some(src) = c.source {
                tokio::spawn(collect_now(ctx.clone(), src));
            }
        }
        Err(e) => {
            tracing::warn!(error = %tting_os_scrub::scrubbed_line(&e.to_string(), 300), "account connect failed");
            ctx.events.notice(
                NoticeLevel::Error,
                "server.notice.account_connect_failed",
                json!({"reason": message(ctx, &e)}),
                Some(settings_route()),
            );
        }
    }
}

fn settings_route() -> Value {
    json!({"screen": "settings", "tab": "connections"})
}

/// 새 계정을 바로 한 번 모으게 memory 서버를 깨운다. 꺼져 있으면 다음 회차에 모은다.
pub async fn collect_now(ctx: Arc<Ctx>, source: &'static str) {
    let memory = AgentClient::new(&ctx.config().ports.memory_url(), KICK_TIMEOUT);
    if let Err(e) = memory
        .call(None, "memory.collect_now", json!({"source": source}))
        .await
    {
        tracing::debug!(error = %e, source, "memory collect_now not sent");
    }
}

fn page(ctx: &Ctx, ok: bool, detail: &str) -> Html<String> {
    let no = Vars::new();
    let (title, hint) = if ok {
        ("server.oauth.done_title", "server.oauth.done_hint")
    } else {
        ("server.oauth.failed_title", "server.oauth.failed_hint")
    };
    let (title, hint) = (ctx.t(title, &no), ctx.t(hint, &no));
    Html(format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>tting-os · {}</title>\
<style>body{{font:16px -apple-system,system-ui,sans-serif;max-width:32rem;margin:15vh auto;padding:0 1rem;color:#1d1d1f;background:#fff}}\
@media(prefers-color-scheme:dark){{body{{color:#f5f5f7;background:#1d1d1f}}}}p{{opacity:.8}}</style></head>\
<body><h1>{}</h1><p>{}</p><p>{}</p></body></html>",
        escape(&ctx.lang()),
        escape(&title),
        escape(&title),
        escape(detail),
        escape(&hint)
    ))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Debug, Serialize)]
struct AccountRow {
    name: String,
    provider: String,
    source: Option<String>,
    method: Option<String>,
    mcp_url: Option<String>,
    vault: Option<String>,
    identity: Option<String>,
    /// `connected` · `needs_reauth` · `expired` · `missing`
    status: &'static str,
    write: bool,
    expires_at: Option<String>,
    /// 아이디 · 비밀번호 로그인의 아이디
    username: Option<String>,
    server: Option<String>,
    /// 같은 로그인으로 만든 계정 묶음
    login: Option<String>,
}

#[derive(Debug, Serialize)]
struct ProviderRow {
    id: &'static str,
    name_key: &'static str,
    mcp_url: &'static str,
    source: Option<&'static str>,
    tting_shared: bool,
    oauth: bool,
    logins: &'static [Login],
    my_app_note_key: Option<&'static str>,
    my_app_url: Option<&'static str>,
    my_app: Option<MyAppRow>,
    accounts: Vec<AccountRow>,
}

#[derive(Debug, Serialize)]
struct MyAppRow {
    client_id: String,
    secret_set: bool,
}

async fn list(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let cfg = ctx.config();
    let cache = client_cache(ctx);
    let mut rows = Vec::new();
    for (name, a) in &cfg.accounts {
        let provider = store::extra(a, "provider").unwrap_or_else(|| a.source.clone());
        let bundle = store::load_bundle(ctx.secrets.as_ref(), name).await?;
        let plain = bundle.is_none()
            && match store::login_kind(a) {
                Some(providers::LoginKind::Password) => {
                    store::load_password(ctx.secrets.as_ref(), name).await?
                }
                _ => store::load_plain(ctx.secrets.as_ref(), name).await?,
            }
            .is_some();
        let status = match &bundle {
            Some(b) if b.needs_reauth => "needs_reauth",
            Some(b) if b.refresh_token.is_none() && b.expiring_within(chrono::Duration::zero()) => {
                "expired"
            }
            Some(_) => "connected",
            None if plain => "connected",
            None => "missing",
        };
        rows.push(AccountRow {
            name: name.clone(),
            provider,
            source: Some(a.source.clone()).filter(|s| !s.is_empty()),
            method: store::extra(a, "method"),
            mcp_url: store::extra(a, "mcp_url"),
            vault: a.vault.clone(),
            identity: store::identity_of(a).1.filter(|l| !l.is_empty()),
            status,
            write: bundle.as_ref().is_some_and(|b| b.write)
                || a.extra.get("write").and_then(serde_yaml::Value::as_bool) == Some(true),
            expires_at: bundle.and_then(|b| b.expires_at),
            username: store::extra(a, "username"),
            server: store::extra(a, "server"),
            login: store::extra(a, "login"),
        });
    }
    let mut providers = Vec::new();
    for p in &PROVIDERS {
        let my_app = match cache.my_app(p.id).await? {
            Some(client_id) => Some(MyAppRow {
                client_id,
                secret_set: ctx
                    .secrets
                    .get(&store::client_secret_key(p.id)?)
                    .await?
                    .is_some(),
            }),
            None => None,
        };
        let (mine, rest): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.provider == p.id);
        rows = rest;
        providers.push(ProviderRow {
            id: p.id,
            name_key: p.name_key,
            mcp_url: p.mcp_url,
            source: p.source,
            tting_shared: p.tting_shared && cfg.tting.shared_oauth && flow::TTING_SHARED_AVAILABLE,
            oauth: p.oauth(),
            logins: p.logins,
            my_app_note_key: p.opts.my_app_note_key,
            my_app_url: p.opts.my_app_url,
            my_app,
            accounts: mine,
        });
    }
    Ok(json!({
        "providers": providers,
        "custom": {"name_key": CUSTOM_NAME_KEY, "accounts": rows.into_iter().filter(|r| r.provider != providers::TTING.id).collect::<Vec<_>>()},
        "shared_oauth": cfg.tting.shared_oauth,
        "redirect_uri": flow::redirect_uri(cfg.ports.app_port()),
    }))
}

pub async fn remove(ctx: &Arc<Ctx>, account: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let in_config = cfg.accounts.contains_key(account);
    let bundle = store::load_bundle(ctx.secrets.as_ref(), account).await?;
    if !in_config && bundle.is_none() {
        store::require_account(&cfg, account)?;
    }
    let mut revoked = false;
    if let Some(b) = &bundle {
        revoked = flow::revoke(ACCOUNTS.http.as_ref(), b).await;
        if b.method == Method::Dcr.as_str() && !client_shared(ctx, account, &b.client_id).await {
            client_cache(ctx).delete_client(&b.client_id).await?;
        }
    }
    let mut names = store::login_group(&cfg, account);
    if names.is_empty() {
        names.push(account.to_string());
    }
    for n in &names {
        store::delete_account_secrets(ctx.secrets.as_ref(), n).await?;
    }
    store::remove_accounts(&ctx.paths, &cfg, &names)?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"account": account, "removed": true, "revoked": revoked, "accounts": names}))
}

/// 다른 계정도 같은 DCR 클라이언트를 쓰는가.
async fn client_shared(ctx: &Ctx, account: &str, client_id: &str) -> bool {
    for name in ctx.config().accounts.keys().filter(|n| *n != account) {
        if let Ok(Some(b)) = store::load_bundle(ctx.secrets.as_ref(), name).await
            && b.client_id == client_id
        {
            return true;
        }
    }
    false
}

/// 켜면 쓰기 스코프로 추가 동의를 받는다. 끄면 이 계정으로 외부에 쓰지 않는다.
async fn set_write(ctx: &Arc<Ctx>, account: &str, enabled: bool) -> AppResult<Value> {
    let cfg = ctx.config();
    let a = store::require_account(&cfg, account)?;
    if store::login_kind(a).is_some() {
        let ops: Vec<EditOp> = store::login_group(&cfg, account)
            .iter()
            .map(|n| EditOp::set(&["accounts", n.as_str(), "write"], enabled))
            .collect();
        tting_os_config::edit_config_file(&ctx.paths, None, &ops)?;
        ctx.reload_config()?;
        ctx.events.changed("accounts");
        return Ok(json!({"account": account, "write": enabled}));
    }
    if !enabled {
        if let Some(mut b) = store::load_bundle(ctx.secrets.as_ref(), account).await? {
            b.write = false;
            store::save_bundle(ctx.secrets.as_ref(), account, &b).await?;
        }
        ctx.events.changed("accounts");
        return Ok(json!({"account": account, "write": false}));
    }
    let target = match (store::extra(a, "provider"), store::extra(a, "mcp_url")) {
        (Some(p), _) if p != CUSTOM => Target::builtin(providers::provider(&p)?),
        (_, Some(url)) => Target::custom(&url)?,
        _ => return Err(AppError::invalid(format!("{account}: no provider"))),
    };
    let method = store::extra(a, "method").and_then(|m| serde_json::from_value(json!(m)).ok());
    let req = Request {
        method,
        vault: a.vault.clone(),
        account: Some(account.to_string()),
        write: true,
    };
    Ok(serde_json::to_value(begin(ctx, target, req).await?)?)
}

async fn set_my_app(ctx: &Arc<Ctx>, a: MyAppArgs) -> AppResult<Value> {
    let p = providers::provider(&a.provider)?;
    let client_id = a.client_id.trim();
    if client_id.is_empty() || client_id.len() > 300 || tting_os_scrub::has_secret(client_id) {
        return Err(AppError::invalid("invalid client id")
            .with_key("server.error.invalid_client_id", Default::default()));
    }
    client_cache(ctx).set_my_app(p.id, client_id).await?;
    let key: SecretKey = store::client_secret_key(p.id)?;
    match a.secret.as_deref().map(str::trim) {
        Some("") => ctx.secrets.delete(&key).await?,
        Some(s) => ctx.secrets.set(&key, SecretString::new(s)).await?,
        None => {}
    }
    let secret_set = ctx.secrets.get(&key).await?.is_some();
    ctx.events.changed("accounts");
    Ok(json!({"provider": p.id, "client_id": client_id, "secret_set": secret_set}))
}
