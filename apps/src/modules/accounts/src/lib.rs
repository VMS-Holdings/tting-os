//! 서드파티 MCP 계정 연결. 앱 서버에서만 돈다: 연결 흐름 · 콜백 · 단일 갱신자 · `accounts.*` RPC.
//! 토큰은 키 저장소에만 있고, 다른 프로세스는 내부 RPC `accounts.access_token` 으로 받아 간다.

pub mod client;
pub mod clients;
mod device;
pub use device::install_id;
pub mod discover;
pub mod figma;
pub mod flow;
pub mod gh;
pub mod linear;
pub mod local;
pub mod login;
pub mod migrate;
pub mod names;
pub mod oauth;
pub mod providers;
pub mod refresher;
pub mod slack;
pub mod store;
mod tools;

use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, EditOp};
use tting_task_manager_feed::{Feeds, LiveFeeds};
use tting_task_manager_i18n::Vars;
use tting_task_manager_mail::smtp::Smtp;
use tting_task_manager_mcp::{Http, LiveHttp};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::SecretString;
use tting_task_manager_server_kit::{NoArgs, NoticeLevel, Rpc};

pub use tools::tools;

use crate::clients::{ClientCache, MemoryClientCache, SqliteClientCache};
use crate::flow::{
    CallbackQuery, Connected, Env, Flows, Outcome, PendingLogin, Request, Target, Waited,
};
use crate::providers::{
    Auth, Blocked, CUSTOM, CUSTOM_NAME_KEY, Cap, Kind, Method, PROVIDERS, Step, Transport,
};
use crate::refresher::{Deps, Issued, Refresher};
use crate::store::Owner;

const REFRESH_EVERY: Duration = Duration::from_secs(60);
/// 실패한 로그인을 그 서비스 줄에 보여 두는 시간.
const FAILURE_SHOWN: Duration = Duration::from_secs(60 * 60);

/// 방금 실패한 로그인 하나. 그 서비스(다시 잇던 것이면 그 연결) 줄이 이유와 다시 시도를 보인다.
/// 같은 대상에서 다시 시작하거나 연결되면 없어진다.
#[derive(Debug, Clone, Serialize)]
pub struct LoginFailure {
    pub provider: String,
    /// 다시 잇던 연결의 키. 새 계정을 더하던 로그인은 없다.
    pub connection: Option<String>,
    /// 화면 언어로 쓴 이유
    pub reason: String,
    /// RFC3339
    pub at: String,
    /// 로그인하던 MCP 주소. 같은 대상인지 가르는 데만 쓴다.
    #[serde(skip)]
    resource: String,
    #[serde(skip)]
    when: Instant,
}

/// 단일 갱신자가 프로세스에 하나여야 해서 Ctx 마다가 아니라 프로세스에 하나 둔다.
#[derive(Default)]
struct Accounts {
    flows: Flows,
    failures: Mutex<Vec<LoginFailure>>,
    refresher: Refresher,
    memory_clients: Arc<MemoryClientCache>,
    http: Arc<LiveHttp>,
    feeds: Arc<LiveFeeds>,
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

pub fn feeds() -> Arc<dyn Feeds> {
    ACCOUNTS.feeds.clone()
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
        mailbox: Arc::new(tting_task_manager_mail::LiveMailbox),
        feeds: feeds(),
        gh: gh::installed(),
        cimd_url: flow::CIMD_URL.into(),
        lang: ctx.lang(),
    }
}

/// 다시 로그인하라는 알림이 가리키는 일. `key` 는 연결의 키(tting 로그인은 계정 이름)이고, 다시 연결되면 읽음이 된다.
pub fn reauth_subject(key: &str) -> String {
    format!("account:{key}:reauth")
}

fn expiry_subject(key: &str) -> String {
    format!("account:{key}:expiry")
}

/// 다시 연결했다. 이 연결을 고치라던 알림은 읽음이 된다.
fn reconnected(ctx: &Ctx, key: &str) {
    ctx.events.resolved(&reauth_subject(key));
    ctx.events.resolved(&expiry_subject(key));
}

fn notify_reauth(ctx: &Ctx) -> impl Fn(&Owner) + Send + Sync + '_ {
    move |o: &Owner| {
        ctx.events.changed("accounts");
        ctx.events.resolved(&expiry_subject(o.name()));
        ctx.events.notice_about(
            &reauth_subject(o.name()),
            NoticeLevel::Warn,
            "server.notice.account_needs_reauth",
            json!({"account": o.label}),
            Some(settings_route(o.name())),
        );
    }
}

fn deps<'a>(ctx: &'a Ctx, on_reauth: &'a (dyn Fn(&Owner) + Send + Sync)) -> Deps<'a> {
    Deps {
        secrets: ctx.secrets.as_ref(),
        http: ACCOUNTS.http.as_ref(),
        home: &ctx.paths.home,
        on_reauth,
    }
}

async fn issue(ctx: &Ctx, account: &str, resource: Option<&str>) -> AppResult<Issued> {
    let on_reauth = notify_reauth(ctx);
    ACCOUNTS
        .refresher
        .access_token(
            &deps(ctx, &on_reauth),
            &Owner::of(&ctx.config(), account),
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

    async fn renew(&self, account: &str, refused: &str) -> AppResult<String> {
        let on_reauth = notify_reauth(&self.0);
        let d = deps(&self.0, &on_reauth);
        let owner = Owner::of(&self.0.config(), account);
        let i = ACCOUNTS.refresher.renew(&d, &owner, refused).await?;
        Ok(i.access_token)
    }

    async fn expire(&self, account: &str, refused: &str) -> AppResult<()> {
        let on_reauth = notify_reauth(&self.0);
        let d = deps(&self.0, &on_reauth);
        let owner = Owner::of(&self.0.config(), account);
        ACCOUNTS.refresher.expire(&d, &owner, refused).await
    }

    async fn secret(&self, account: &str) -> AppResult<SecretString> {
        secret(&self.0, account).await
    }
}

/// 아이디 · 비밀번호 계정의 비밀번호나 구독 계정의 주소. 키 저장소는 앱 서버만 연다.
pub async fn secret(ctx: &Ctx, account: &str) -> AppResult<SecretString> {
    let owner = Owner::of(&ctx.config(), account);
    store::load_secret(ctx.secrets.as_ref(), &owner)
        .await?
        .ok_or_else(|| client::not_connected(&owner.label))
}

#[derive(Debug, Deserialize)]
struct ConnectArgs {
    provider: String,
    /// 카탈로그의 붙는 길. 비우면 첫 번째.
    setup: Option<String>,
    username: Option<String>,
    /// 비밀번호 · 캘린더 주소 · 개인 토큰
    secret: Option<String>,
    server: Option<String>,
    send_server: Option<String>,
    /// 사용자가 등록한 앱의 Client ID. 다시 이을 때 비우면 쓰던 것
    client_id: Option<String>,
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
struct ConnectionArgs {
    connection: String,
}

/// 브라우저에서 기다리는 로그인 하나. `id` 는 `accounts.list` 의 `logins` · `tting.status` 의 `login` 이 준다.
#[derive(Debug, Deserialize)]
struct PendingArgs {
    id: String,
}

#[derive(Debug, Deserialize)]
struct RenameArgs {
    connection: String,
    name: String,
    note: Option<String>,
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
struct TokenArgs {
    account: String,
    resource: Option<String>,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "accounts.catalog", |_, _: NoArgs| async move {
        Ok(catalog())
    });
    r.handle(&ctx, "accounts.list", |c, _: NoArgs| async move {
        // tting 로그인은 연결이 아니다. 그 대기는 `tting.status` 가 싣는다
        let logins = logins()
            .into_iter()
            .filter(|l| l.provider != providers::TTING);
        let failures = failures()
            .into_iter()
            .filter(|f| f.provider != providers::TTING);
        Ok(json!({
            "items": list(&c).await?,
            "logins": logins.collect::<Vec<_>>(),
            "failures": failures.collect::<Vec<_>>(),
        }))
    });
    r.handle(&ctx, "accounts.login_url", |_, a: PendingArgs| async move {
        Ok(json!({"url": ACCOUNTS.flows.url(&a.id)?}))
    });
    r.handle(
        &ctx,
        "accounts.login_cancel",
        |c, a: PendingArgs| async move { Ok(json!({"canceled": cancel_login(&c, &a.id)})) },
    );
    r.handle(&ctx, "accounts.connect", |c, a: ConnectArgs| async move {
        connect(&c, a).await
    });
    r.handle(
        &ctx,
        "accounts.add_custom_mcp",
        |c, a: CustomArgs| async move { begin(&c, Target::custom(&a.url)?, a.req).await },
    );
    r.handle(&ctx, "accounts.rename", |c, a: RenameArgs| async move {
        rename(&c, a)
    });
    r.handle(&ctx, "accounts.remove", |c, a: ConnectionArgs| async move {
        remove(&c, &a.connection).await
    });
    r.handle(&ctx, "accounts.set_write", |c, a: WriteArgs| async move {
        set_write(&c, &a.account, a.enabled).await
    });
    local::rpc(&ctx, &mut r);
    r
}

async fn connect(ctx: &Arc<Ctx>, a: ConnectArgs) -> AppResult<Outcome> {
    let p = providers::provider(&a.provider)?;
    let setup = p.setup(a.setup.as_deref())?;
    if setup.oauth().is_some() {
        return begin(ctx, Target::builtin(p)?, a.req).await;
    }
    if setup.id == providers::OWN_APP {
        let typed = a.client_id.as_deref().filter(|c| !c.trim().is_empty());
        let id = match (typed, &a.req.connection) {
            (None, Some(key)) => own_client(ctx, key).await?,
            (typed, _) => slack::client_id(typed.unwrap_or_default())?,
        };
        return begin(ctx, Target::slack(id)?, a.req).await;
    }
    if setup.id == providers::LOCAL_APP {
        return local::connect(ctx, p, setup, &a.req).await;
    }
    let args = login::LoginArgs {
        username: a.username,
        secret: a.secret.unwrap_or_default(),
        server: a.server,
        send_server: a.send_server,
        vault: a.req.vault,
        connection: a.req.connection,
        name: a.req.name,
        note: a.req.note,
        start: a.req.start,
    };
    let saved = login::save(&env(ctx), p, setup, args).await?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    reconnected(ctx, &saved.connection);
    tracing::info!(provider = p.id, connection = %saved.connection, "login saved");
    first_read(ctx, &saved.sources, &saved.accounts);
    Ok(Outcome::Saved {
        connection: saved.connection,
        accounts: saved.accounts,
        identity: saved.identity.label,
        renewed: saved.renewed,
    })
}

/// 이 연결을 처음 이을 때 쓴 Client ID.
async fn own_client(ctx: &Ctx, key: &str) -> AppResult<String> {
    let b = store::load_bundle(ctx.secrets.as_ref(), &Owner::connection(key)).await?;
    slack::client_id(&b.map(|b| b.client_id).unwrap_or_default())
}

fn rename(ctx: &Arc<Ctx>, a: RenameArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    store::require_connection(&cfg, &a.connection)?;
    let name = names::check(&cfg, &a.name, Some(&a.connection))?;
    let mut ops = vec![EditOp::set(
        &["connections", a.connection.as_str(), "name"],
        name.as_str(),
    )];
    if let Some(note) = &a.note {
        let path = ["connections", a.connection.as_str(), "note"];
        ops.push(match names::check_note(note)? {
            Some(n) => EditOp::set(&path, n),
            None => EditOp::delete(&path),
        });
    }
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"connection": a.connection, "name": name}))
}

/// 앱 서버가 뜰 때 한 번: 연결이 없던 설정을 옮긴다. 실패해도 옛 자리의 비밀로 계속 돈다.
pub async fn boot(ctx: &Arc<Ctx>) {
    let name = |cfg: &Config, provider: &str, label: &str| {
        let key = PROVIDERS
            .iter()
            .find(|p| p.id == provider)
            .map_or(CUSTOM_NAME_KEY, |p| p.name_key);
        migrate::default_name(cfg, &ctx.t(key, &Vars::new()), provider, label)
    };
    let moved = migrate::run(&ctx.paths, ctx.secrets.as_ref(), name).await;
    let moved = moved.and_then(|_| ctx.reload_config()).and_then(|_| {
        let ops = store::missing_accounts(&ctx.config());
        if ops.is_empty() {
            return Ok(());
        }
        tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
        ctx.reload_config()
    });
    if let Err(e) = moved {
        tracing::warn!(error = %e, "moving accounts to connections failed; keeping the old layout");
    }
    if let Err(e) = merge_duplicates(ctx).await {
        tracing::warn!(error = %e, "merging connections of the same account failed");
    }
}

async fn merge_duplicates(ctx: &Arc<Ctx>) -> AppResult<()> {
    let (ops, gone) = store::merge_duplicates(&ctx.config());
    if gone.is_empty() {
        return Ok(());
    }
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    for key in &gone {
        store::delete_secrets(ctx.secrets.as_ref(), &Owner::connection(key)).await?;
    }
    tracing::info!(connections = ?gone, "connections of the same account merged");
    Ok(())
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
    r.handle(&ctx, "accounts.secret", |c, a: AccountArgs| async move {
        let p = secret(&c, &a.account).await?;
        Ok(json!({"secret": p.expose()}))
    });
    r
}

pub fn router(ctx: Arc<Ctx>) -> Router {
    Router::new().route(flow::CALLBACK_PATH, get(callback).with_state(ctx))
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    tting_task_manager_runtime::every("accounts.refresh", REFRESH_EVERY, move || {
        let ctx = ctx.clone();
        async move {
            let on_reauth = notify_reauth(&ctx);
            let ending = ACCOUNTS
                .refresher
                .refresh_due(&deps(&ctx, &on_reauth), &owners(&ctx.config()))
                .await;
            for (o, at) in ending {
                let day = at.with_timezone(&chrono::Local).format("%Y-%m-%d");
                ctx.events.notice_about(
                    &expiry_subject(o.name()),
                    NoticeLevel::Warn,
                    "server.notice.account_token_ending",
                    json!({"account": o.label, "date": day.to_string()}),
                    Some(settings_route(o.name())),
                );
            }
            Ok(())
        }
    });
}

/// 비밀이 있는 자리마다 하나씩.
fn owners(cfg: &Config) -> Vec<Owner> {
    let loose = cfg
        .accounts
        .keys()
        .filter(|n| cfg.connection_of(n).is_none());
    cfg.connections
        .keys()
        .filter_map(|k| cfg.accounts_of(k).first().copied())
        .chain(loose)
        .map(|n| Owner::of(cfg, n))
        .collect()
}

pub async fn begin(ctx: &Arc<Ctx>, target: Target, req: Request) -> AppResult<Outcome> {
    let e = env(ctx);
    let waited = Waited::of(&target, req.connection.as_deref());
    let had_failure = forget_failure(&waited);
    let (out, gh) = match ACCOUNTS.flows.begin(&e, target, req).await {
        Ok(started) => started,
        Err(err) => {
            failed(&waited, message(ctx, &err));
            ctx.events.changed("accounts");
            return Err(err);
        }
    };
    if matches!(out, Outcome::Browser { .. }) {
        // 화면이 기다리는 로그인을 다시 읽는다
        ctx.events.changed("accounts");
        let ctx = ctx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(ACCOUNTS.flows.ttl() + Duration::from_secs(1)).await;
            lapsed(&ctx);
        });
    } else if had_failure {
        ctx.events.changed("accounts");
    }
    if let Some(w) = gh {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let res = gh::finish(&e, w).await;
            connected(&ctx, &waited, res);
        });
    }
    Ok(out)
}

/// 방금 실패한 로그인. 한 시간이 지난 것은 없다.
pub fn failures() -> Vec<LoginFailure> {
    let mut all = ACCOUNTS.failures.lock().expect("failures");
    all.retain(|f| f.when.elapsed() < FAILURE_SHOWN);
    all.clone()
}

/// 그 대상의 실패를 지운다. 지운 것이 있으면 `true`.
fn forget_failure(w: &Waited) -> bool {
    let mut all = ACCOUNTS.failures.lock().expect("failures");
    let before = all.len();
    all.retain(|f| {
        !(f.provider == w.provider && f.connection == w.connection && f.resource == w.resource)
    });
    all.len() < before
}

/// 실패를 그 대상의 줄에 남긴다. 대상 하나에 하나만 둔다. 화면이 다시 읽게 하는 것은 부른 쪽이 한다.
fn failed(waited: &Waited, reason: String) {
    forget_failure(waited);
    ACCOUNTS
        .failures
        .lock()
        .expect("failures")
        .push(LoginFailure {
            provider: waited.provider.clone(),
            connection: waited.connection.clone(),
            reason,
            at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            resource: waited.resource.clone(),
            when: Instant::now(),
        });
}

/// 브라우저에서 마치지 않아 기다리기를 멈춘 로그인을 알린다.
fn lapsed(ctx: &Ctx) {
    for waited in ACCOUNTS.flows.take_lapsed() {
        failed(
            &waited,
            ctx.t("server.error.oauth_wait_ended", &Vars::new()),
        );
        ctx.events.changed("accounts");
        ctx.events.notice(
            NoticeLevel::Warn,
            "server.notice.account_login_expired",
            json!({"provider": service_name(ctx, &waited.provider)}),
            Some(settings_route(&waited.provider)),
        );
    }
}

/// 화면 언어로 쓴 서비스 이름.
fn service_name(ctx: &Ctx, provider: &str) -> String {
    let key = match provider {
        providers::TTING => providers::TTING_NAME_KEY,
        _ => PROVIDERS
            .iter()
            .find(|p| p.id == provider)
            .map_or(CUSTOM_NAME_KEY, |p| p.name_key),
    };
    ctx.t(key, &Vars::new())
}

/// 브라우저에서 마치기를 기다리는 로그인. tting 로그인도 들어 있다. 15분이 지난 것은 없다.
pub fn logins() -> Vec<PendingLogin> {
    ACCOUNTS.flows.waiting()
}

/// 앱이 기다리던 것만 지운다. 브라우저에 열린 페이지는 그대로여서, 거기서 마쳐도 콜백은 모르는 로그인으로 끝나고 알림도 없다.
fn cancel_login(ctx: &Ctx, id: &str) -> bool {
    let canceled = ACCOUNTS.flows.cancel(id);
    ctx.events.changed("accounts");
    canceled
}

async fn callback(State(ctx): State<Arc<Ctx>>, Query(q): Query<CallbackQuery>) -> Response {
    let (waited, res) = ACCOUNTS.flows.settle(&env(&ctx), q).await;
    let login = waited.as_ref().map(|w| w.provider.clone());
    let (status, detail) = match &res {
        Ok(c) => (StatusCode::OK, who(&ctx, c)),
        Err(e @ (AppError::Invalid(_) | AppError::Forbidden(_))) => {
            (StatusCode::BAD_REQUEST, message(&ctx, e))
        }
        Err(e) => (StatusCode::BAD_GATEWAY, message(&ctx, e)),
    };
    let page = page(&ctx, res.is_ok(), &detail, login.as_deref());
    // 이 주소는 어느 웹 페이지든 부를 수 있다. 진행 중인 로그인의 콜백이 아니면 브라우저에만 답한다.
    if let Some(waited) = &waited {
        connected(&ctx, waited, res);
    }
    (status, page).into_response()
}

fn message(ctx: &Ctx, e: &AppError) -> String {
    match e.key() {
        Some(k) => ctx.t(k, &e.vars().clone().into_iter().collect()),
        None => tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300),
    }
}

/// 이름 없이 ID 만 확인된 계정(tting)은 제공자 이름으로 보인다.
fn who(ctx: &Ctx, c: &Connected) -> String {
    match c.identity.label.as_str() {
        "" => ctx.t(c.name_key, &Vars::new()),
        l => l.to_string(),
    }
}

/// 로그인 하나가 끝났다. 실패는 [`flow`] 가 멈춘 자리와 함께 로그에 남겼다.
fn connected(ctx: &Arc<Ctx>, waited: &Waited, res: AppResult<Connected>) {
    let provider = waited.provider.as_str();
    match res {
        Ok(c) => {
            // 새 계정으로 시작해 있던 연결의 로그인을 새로 한 것까지, 이 대상에 남은 실패를 지운다
            for connection in [None, Some(c.connection.clone()), waited.connection.clone()] {
                forget_failure(&Waited {
                    connection,
                    ..waited.clone()
                });
            }
            if let Err(e) = ctx.reload_config() {
                tracing::warn!(error = %e, "config reload after connect failed");
            }
            ctx.events.changed("accounts");
            for key in c.accounts.iter().chain([&c.connection]) {
                reconnected(ctx, key);
            }
            let key = match c.renewed {
                true => "server.notice.account_renewed",
                false => "server.notice.account_connected",
            };
            ctx.events.notice(
                NoticeLevel::Info,
                key,
                json!({"provider": ctx.t(c.name_key, &Vars::new()), "identity": who(ctx, &c)}),
                Some(settings_route(provider)),
            );
            tracing::info!(provider = %c.provider, connection = %c.connection, "account connected");
            first_read(ctx, &c.sources, &c.accounts);
        }
        Err(e) => {
            // 기다리던 로그인이 실패로 끝났다. 화면이 다시 읽는다
            let reason = message(ctx, &e);
            if e.key() != Some(flow::CANCELED) {
                failed(waited, reason.clone());
            }
            ctx.events.changed("accounts");
            let (level, key, vars) = match e.key() {
                Some(flow::CANCELED) => (
                    NoticeLevel::Info,
                    "server.notice.account_connect_canceled",
                    json!({}),
                ),
                _ => (
                    NoticeLevel::Error,
                    "server.notice.account_connect_failed",
                    json!({"reason": reason}),
                ),
            };
            ctx.events
                .notice(level, key, vars, Some(settings_route(provider)));
        }
    }
}

/// 로그인을 시작하는 설정 화면. tting 로그인은 「계정」, 그 밖의 서비스는 「연결」에 있다.
fn settings_route(provider: &str) -> Value {
    let tab = match provider {
        providers::TTING => "account",
        _ => "connections",
    };
    json!({"screen": "settings", "tab": tab})
}

/// 새 계정을 바로 한 번 모은다. 못 하면 다음 회차에 모은다.
/// 방금 연결한 계정을 바로 읽는다. 메일은 모은 글에서 할 일을 찾으므로 수집이 끝난 뒤에 할 일을 읽는다.
fn first_read(ctx: &Arc<Ctx>, sources: &[&'static str], accounts: &[String]) {
    let cfg = ctx.config();
    for src in sources.iter().copied() {
        let tasks: Vec<String> = accounts
            .iter()
            .filter(|n| {
                let a = cfg.accounts.get(*n);
                a.is_some_and(|a| a.source == src && store::is_task(a))
            })
            .cloned()
            .collect();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            collect_now(ctx.clone(), src).await;
            for account in tasks {
                let args = json!({"account": account});
                if let Err(e) = ctx.call_rpc("task_mcp.sync", args).await {
                    tracing::debug!(error = %e, %account, "first task read failed");
                }
            }
        });
    }
}

pub async fn collect_now(ctx: Arc<Ctx>, source: &'static str) {
    if let Err(e) = ctx
        .call_rpc("memory.collect_now", json!({"source": source}))
        .await
    {
        tracing::debug!(error = %e, source, "memory collect_now not sent");
    }
}

/// 로그인을 마친 브라우저에 보이는 페이지. 스크립트 없이 앱의 색 · 모서리 · 글꼴(`ui/src/tokens.css` · `theme.css`)로 그린다.
/// `login` 은 이 콜백이 가리킨 로그인의 제공자. 어느 로그인인지 모르면 다시 시도할 곳을 안내하지 않는다.
fn page(ctx: &Ctx, ok: bool, detail: &str, login: Option<&str>) -> Html<String> {
    const ICON: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/icons/128x128.png");
    const TAB_ICON: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/icons/32x32.png");
    const LUCIDE_CHECK: &str = "M20 6 9 17l-5-5";
    const LUCIDE_X: &str = "M18 6 6 18M6 6l12 12";
    const CSS: &str = "\
:root{color-scheme:light dark;--bg:#fafaf8;--panel:#fff;--ink:#2c2a28;--ink2:#625f5d;--line:#e2e0de;--ok:#00c950;--danger:#e7000b;--on:#fff;--shadow:rgb(44 42 40/.14)}\
@media(prefers-color-scheme:dark){:root{--bg:#151110;--panel:#201e1c;--ink:#eae8e6;--ink2:#a8a5a3;--line:#33302e;--danger:#c44;--on:#151110;--shadow:rgb(0 0 0/.55)}}\
*{box-sizing:border-box}\
body{margin:0;min-height:100vh;display:grid;place-items:center;padding:24px 24px 12vh;background:var(--bg);color:var(--ink);\
font:14px/1.5 -apple-system,BlinkMacSystemFont,\"Apple SD Gothic Neo\",\"Pretendard\",sans-serif;word-break:keep-all;overflow-wrap:break-word;-webkit-font-smoothing:antialiased}\
main{width:100%;max-width:400px;padding:32px 28px 28px;text-align:center;background:var(--panel);border:1px solid var(--line);border-radius:14px;\
box-shadow:0 1px 2px var(--shadow),0 8px 24px var(--shadow)}\
.app{position:relative;width:56px;height:56px;margin:0 auto 20px}\
.app img{display:block;width:56px;height:56px;border-radius:14px;box-shadow:0 0 0 1px var(--line)}\
.mark{position:absolute;right:-6px;bottom:-6px;display:grid;place-items:center;width:24px;height:24px;border:2px solid var(--panel);border-radius:9999px;background:var(--ok);color:var(--on)}\
.failed .mark{background:var(--danger)}\
.mark svg{width:12px;height:12px}\
h1{margin:0 0 6px;font-size:20px;line-height:1.3;font-weight:600}\
p{margin:0}\
.hint{margin-top:20px;padding-top:16px;border-top:1px solid var(--line);font-size:13px;color:var(--ink2)}";
    let no = Vars::new();
    let title = match ok {
        true => "server.oauth.done_title",
        false => "server.oauth.failed_title",
    };
    let hint = match (ok, login) {
        (true, _) => Some("server.oauth.done_hint"),
        (false, Some(providers::TTING)) => Some("server.oauth.failed_hint_account"),
        (false, Some(_)) => Some("server.oauth.failed_hint"),
        (false, None) => None,
    };
    let hint = hint
        .map(|k| format!("<p class=\"hint\">{}</p>", escape(&ctx.t(k, &no))))
        .unwrap_or_default();
    let (state, mark) = match ok {
        true => ("ok", LUCIDE_CHECK),
        false => ("failed", LUCIDE_X),
    };
    Html(format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\
<title>tting-task-manager · {title}</title><link rel=\"icon\" href=\"data:image/png;base64,{tab_icon}\"><style>{CSS}</style></head>\
<body><main class=\"{state}\"><div class=\"app\"><img src=\"data:image/png;base64,{icon}\" alt=\"\">\
<span class=\"mark\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"{mark}\"/></svg></span></div>\
<h1>{title}</h1><p>{detail}</p>{hint}</main></body></html>",
        lang = escape(&ctx.lang()),
        title = escape(&ctx.t(title, &no)),
        tab_icon = STANDARD.encode(TAB_ICON),
        icon = STANDARD.encode(ICON),
        detail = escape(detail),
    ))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Debug, Serialize)]
pub struct AccountRow {
    pub name: String,
    pub source: Option<String>,
    pub transport: Option<&'static Transport>,
    pub vault: Option<String>,
    pub server: Option<String>,
    pub mcp_url: Option<String>,
    pub caps: Vec<Cap>,
    /// 사용자가 켠 쓰기
    pub write: bool,
    /// 카카오톡: 방을 열어 안 읽은 글까지 읽는다
    pub open_rooms: bool,
}

#[derive(Debug, Serialize)]
pub struct ConnectionRow {
    pub key: String,
    pub name: String,
    pub note: Option<String>,
    pub provider: String,
    pub setup: Option<String>,
    pub method: Option<String>,
    pub username: Option<String>,
    pub identity: Option<String>,
    /// `connected` · `needs_reauth` · `expired` · `missing`. 이 컴퓨터 앱은 `needs_permission` · `logged_out` · `not_running` · `unsupported` 도.
    pub status: &'static str,
    pub expires_at: Option<String>,
    /// 사용자가 등록한 앱의 Client ID (`own_app`). 비밀이 아니다
    pub client_id: Option<String>,
    pub accounts: Vec<AccountRow>,
}

#[derive(Debug, Serialize)]
struct SetupRow {
    id: &'static str,
    kind: Kind,
    name_key: &'static str,
    /// `browser` · `gh` · `app_password` · `secret_url` · `local_app` · `own_app` · `personal_token`
    auth: &'static str,
    /// 설정이 채워진 「앱 만들기」 화면 (`own_app`)
    new_app_url: Option<String>,
    /// 먼저 설치해야 하는 프로그램
    missing: Option<&'static str>,
    /// 미리 채워 둘 받는 서버 · 보내는 서버
    server: Option<&'static str>,
    send_server: Option<&'static str>,
    asks_server: bool,
    asks_send_server: bool,
    domains: &'static [&'static str],
    /// 아이디가 이메일 주소인 서비스의 도메인
    address_domain: Option<&'static str>,
    caps: Vec<Cap>,
    task_source: Option<&'static str>,
    steps: &'static [Step],
    blocked: &'static [Blocked],
}

/// `setups` 가 비면 아직 붙을 수 없는 서비스다.
#[derive(Debug, Serialize)]
struct ProviderRow {
    id: &'static str,
    name_key: &'static str,
    setups: Vec<SetupRow>,
}

/// 붙을 수 있는 제공자와 붙는 길. 화면이 이것으로 연결 카드를 그린다.
fn catalog() -> Value {
    let gh = gh::installed();
    let row = |p: &'static providers::Provider, s: &'static providers::Setup| {
        let (server, send_server) = s.mail_servers();
        SetupRow {
            id: s.id,
            kind: s.kind,
            name_key: p.name_key(s),
            auth: match s.auth {
                Auth::Browser(_) => "browser",
                Auth::Gh(_) => "gh",
                Auth::AppPassword => "app_password",
                Auth::SecretUrl => "secret_url",
                Auth::LocalApp => "local_app",
                Auth::OwnApp => "own_app",
                Auth::PersonalToken => "personal_token",
            },
            new_app_url: matches!(s.auth, Auth::OwnApp).then(slack::new_app_url),
            missing: (matches!(s.auth, Auth::Gh(_)) && gh.is_none()).then_some(gh::BIN),
            server,
            send_server,
            asks_server: s.asks_server(),
            asks_send_server: s.asks_send_server(),
            domains: s.domains,
            address_domain: matches!(s.auth, Auth::AppPassword)
                .then(|| providers::mail_domains(p.id).first().copied())
                .flatten(),
            caps: s
                .endpoints
                .iter()
                .flat_map(|e| e.caps.iter().map(|(c, _)| *c))
                .collect(),
            task_source: s
                .endpoints
                .iter()
                .filter_map(|e| e.source)
                .find(|s| providers::task_source(s)),
            steps: s.steps,
            blocked: s.blocked,
        }
    };
    let items = PROVIDERS.iter().map(|p| ProviderRow {
        id: p.id,
        name_key: p.name_key,
        setups: p
            .setups
            .iter()
            .filter(|s| s.open)
            .map(|s| row(p, s))
            .collect(),
    });
    json!({
        "items": items.collect::<Vec<_>>(),
        "custom_name_key": CUSTOM_NAME_KEY,
    })
}

/// 연결한 것. tting 로그인은 넣지 않는다.
/// 다시 로그인해야 하는 연결: `(key, provider, 이름)`. 이 컴퓨터 앱의 상태는 묻지 않아 가볍다.
pub async fn signed_out(ctx: &Arc<Ctx>) -> AppResult<Vec<(String, String, String)>> {
    let cfg = ctx.config();
    let mut out = Vec::new();
    for (key, c) in &cfg.connections {
        let bundle = store::load_bundle(ctx.secrets.as_ref(), &Owner::connection(key)).await?;
        if bundle.as_ref().and_then(signed_out_state).is_some() {
            out.push((key.clone(), c.provider.clone(), c.name.clone()));
        }
    }
    Ok(out)
}

fn signed_out_state(b: &oauth::TokenBundle) -> Option<&'static str> {
    if b.needs_reauth {
        return Some("needs_reauth");
    }
    let expired = b.refresh_token.is_none() && b.expiring_within(chrono::Duration::zero());
    expired.then_some("expired")
}

pub async fn list(ctx: &Arc<Ctx>) -> AppResult<Vec<ConnectionRow>> {
    let cfg = ctx.config();
    let mut out = Vec::new();
    for (key, c) in &cfg.connections {
        let owner = Owner::connection(key);
        let bundle = store::load_bundle(ctx.secrets.as_ref(), &owner).await?;
        let status = match &bundle {
            Some(b) => signed_out_state(b).unwrap_or("connected"),
            None => match local::LocalApp::of(&c.provider) {
                Some(app) => app.status().await.state,
                None if store::has_login(ctx.secrets.as_ref(), &owner).await? => "connected",
                None => "missing",
            },
        };
        let accounts = cfg.accounts_of(key).into_iter().map(|n| {
            let a = &cfg.accounts[n];
            let ep = endpoint_of(&cfg, n);
            AccountRow {
                name: n.clone(),
                source: Some(a.source.clone()).filter(|s| !s.is_empty()),
                transport: ep.map(|e| &e.transport),
                vault: a.vault.clone(),
                server: store::extra(a, "server"),
                mcp_url: store::extra(a, "mcp_url"),
                caps: caps_of(&cfg, n),
                write: store::writable(a),
                open_rooms: local::opens_rooms(a),
            }
        });
        out.push(ConnectionRow {
            key: key.clone(),
            name: c.name.clone(),
            note: c.note.clone(),
            provider: c.provider.clone(),
            setup: c.setup.clone(),
            method: c.method.clone(),
            username: c.username.clone(),
            identity: store::identity_of(c.identity.as_ref())
                .1
                .filter(|l| !l.is_empty()),
            status,
            client_id: bundle
                .as_ref()
                .filter(|_| c.setup.as_deref() == Some(providers::OWN_APP))
                .map(|b| b.client_id.clone()),
            expires_at: bundle.and_then(|b| b.expires_at),
            accounts: accounts.collect(),
        });
    }
    Ok(out)
}

fn endpoint_of(cfg: &Config, account: &str) -> Option<&'static providers::Endpoint> {
    let (_, c) = cfg.connection_of(account)?;
    providers::endpoint(&c.provider, &cfg.accounts.get(account)?.source)
}

/// 이 계정으로 할 수 있는 일(쓰기를 켰는지와 상관없이).
pub fn caps_of(cfg: &Config, account: &str) -> Vec<Cap> {
    let caps = match endpoint_of(cfg, account) {
        Some(e) => e.caps,
        None if cfg.connection_of(account).is_some() => providers::CUSTOM_CAPS,
        None => &[],
    };
    caps.iter().map(|(c, _)| *c).collect()
}

/// `name` 은 연결의 키, 연결이 없으면 계정 이름(tting 로그인).
pub async fn remove(ctx: &Arc<Ctx>, name: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let connection = cfg.connections.contains_key(name).then_some(name);
    let owner = match connection {
        Some(key) => Owner::connection(key),
        None => Owner::account(name),
    };
    let accounts: Vec<String> = match connection {
        Some(key) => cfg.accounts_of(key).into_iter().cloned().collect(),
        None => cfg
            .accounts
            .keys()
            .filter(|n| *n == name)
            .cloned()
            .collect(),
    };
    let bundle = store::load_bundle(ctx.secrets.as_ref(), &owner).await?;
    if connection.is_none() && accounts.is_empty() && bundle.is_none() {
        store::require_account(&cfg, name)?;
    }
    let mut revoked = false;
    if let Some(b) = &bundle {
        revoked = flow::revoke(ACCOUNTS.http.as_ref(), b).await;
        if b.method == Method::Dcr.as_str() && !client_shared(ctx, &owner, &b.client_id).await {
            client_cache(ctx).delete_client(&b.client_id).await?;
        }
    }
    store::remove(&ctx.paths, &cfg, connection, &accounts)?;
    store::delete_secrets(ctx.secrets.as_ref(), &owner).await?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"connection": name, "revoked": revoked, "accounts": accounts}))
}

/// 다른 연결도 같은 DCR 클라이언트를 쓰는가.
async fn client_shared(ctx: &Ctx, owner: &Owner, client_id: &str) -> bool {
    for o in owners(&ctx.config())
        .iter()
        .filter(|o| o.base() != owner.base())
    {
        if let Ok(Some(b)) = store::load_bundle(ctx.secrets.as_ref(), o).await
            && b.client_id == client_id
        {
            return true;
        }
    }
    false
}

/// 계정마다 따로 켠다. 브라우저 로그인은 그 일의 쓰기 스코프가 아직 없을 때만 추가 동의를 받는다.
async fn set_write(ctx: &Arc<Ctx>, account: &str, enabled: bool) -> AppResult<Value> {
    let cfg = ctx.config();
    let a = store::require_account(&cfg, account)?;
    let caps = endpoint_of(&cfg, account).map_or(providers::CUSTOM_CAPS, |e| e.caps);
    if enabled && !caps.iter().any(|(c, _)| c.writes()) {
        return Err(AppError::invalid(format!("{account}: read only"))
            .with_key("server.error.account_read_only", Default::default()));
    }
    let mut ops = Vec::new();
    if enabled && a.source == providers::SMTP {
        let id = check_smtp(ctx, &cfg, account).await?;
        if store::extra(a, "username").as_ref() != Some(&id) {
            ops.push(EditOp::set(&["accounts", account, "username"], id));
        }
    }
    let bundle = store::load_bundle(ctx.secrets.as_ref(), &Owner::of(&cfg, account)).await?;
    let need = providers::scopes(caps, true);
    if enabled
        && bundle.is_some_and(|b| !flow::granted(&b.scope, &need))
        && let Some((key, c)) = cfg.connection_of(account)
    {
        let target = login_target(ctx, key, c, a).await?;
        let req = Request {
            vault: a.vault.clone(),
            connection: Some(key.clone()),
            consent: Some(account.to_string()),
            ..Default::default()
        };
        return Ok(serde_json::to_value(begin(ctx, target, req).await?)?);
    }
    let path = ["accounts", account, "write"];
    ops.push(EditOp::set(&path, enabled));
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"account": account, "write": enabled}))
}

/// SMTP 계정의 서버 · 아이디 · 비밀번호.
pub async fn smtp_login(
    ctx: &Ctx,
    account: &str,
) -> AppResult<(tting_task_manager_mail::Server, String, SecretString)> {
    let cfg = ctx.config();
    let a = store::require_account(&cfg, account)?;
    let (Some(server), Some(user)) = (store::extra(a, "server"), store::extra(a, "username"))
    else {
        return Err(client::not_connected(account));
    };
    Ok((
        tting_task_manager_mail::smtp::server(&server)?,
        user,
        secret(ctx, account).await?,
    ))
}

/// 보내는 서버가 받는 아이디. 거절되면 아이디를 바꿔 한 번 더 해 본다.
async fn check_smtp(ctx: &Ctx, cfg: &Config, account: &str) -> AppResult<String> {
    let (server, user, password) = smtp_login(ctx, account).await?;
    let provider = cfg.connection_of(account).map(|(_, c)| c.provider.as_str());
    let mut refused: Option<AppError> = None;
    for id in providers::login_ids(provider.unwrap_or_default(), &user) {
        let tried = tting_task_manager_mail::smtp::LiveSmtp
            .check(&server, &id, password.expose())
            .await;
        match tried {
            Ok(()) => return Ok(id),
            Err(e @ AppError::Forbidden(_)) => refused = refused.or(Some(e)),
            Err(e) => return Err(e),
        }
    }
    let why = refused.map(|e| e.text().to_string()).unwrap_or_default();
    Err(AppError::forbidden(format!("{account}: {why}")).keyed(
        "server.error.smtp_rejected",
        "account",
        names::of_account(cfg, account),
    ))
}

/// 이 계정의 연결을 다시 인가한다. 비밀번호 · 주소로 붙은 연결은 사용자가 설정에서 새 값을 넣어야 한다.
pub async fn reconnect(ctx: &Arc<Ctx>, account: &str) -> AppResult<Outcome> {
    let cfg = ctx.config();
    let a = store::require_account(&cfg, account)?;
    let Some((key, c)) = cfg.connection_of(account) else {
        return Err(client::not_connected(account));
    };
    if !matches!(
        c.setup.as_deref(),
        Some(providers::OAUTH | providers::API_KEY | providers::OWN_APP)
    ) {
        return Err(client::needs_reauth(&c.name));
    }
    let req = Request {
        connection: Some(key.clone()),
        ..Default::default()
    };
    begin(ctx, login_target(ctx, key, c, a).await?, req).await
}

/// 이미 붙은 연결의 브라우저 로그인 대상.
async fn login_target(
    ctx: &Ctx,
    key: &str,
    c: &tting_task_manager_config::ConnectionConfig,
    a: &tting_task_manager_config::AccountConfig,
) -> AppResult<Target> {
    if c.setup.as_deref() == Some(providers::OWN_APP) {
        return Target::slack(own_client(ctx, key).await?);
    }
    match store::extra(a, "mcp_url") {
        Some(url) if c.provider == CUSTOM => Target::custom(&url),
        _ => Target::builtin(providers::provider(&c.provider)?),
    }
}
