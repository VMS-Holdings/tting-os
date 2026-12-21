//! 캘린더 계정의 일정 읽기 · 쓰기. 앱 서버가 키 저장소의 비밀번호(CalDAV)나 OAuth 토큰(Google 캘린더 MCP · Microsoft Graph)으로
//! 서버에 바로 쓰고, 쓴 뒤 memory 수집을 깨운다. 수집(memory `kind=event`)은 collect 의 같은 이름 수집기가 한다.

pub mod dav;
pub mod feed;
pub mod google;
pub mod graph;
pub mod ics;
mod tools;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_accounts::names;
use tting_task_manager_accounts::store::Owner;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{AccountConfig, Config};
use tting_task_manager_feed::Feeds;
use tting_task_manager_mcp::Http;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::SecretStore;
use tting_task_manager_server_kit::Rpc;

pub use tools::tools;

use crate::dav::{Calendar, Dav};
use crate::google::Google;
use crate::graph::Graph;
use crate::ics::{Event, Fields};

/// 일정을 읽는 계정 소스. 구독한 주소([`feed`])는 쓰지 못한다.
pub const SOURCES: [&str; 4] = ["caldav", google::SOURCE, graph::SOURCE, feed::SOURCE];
const GOOGLE_PRIMARY: &str = "primary";
const RANGE_MAX_DAYS: i64 = 93;
const UID_HOST: &str = "tting-task-manager";

/// 계정 설정 · 비밀 · HTTP. 앱 서버에서는 [`Env::of`], 시험에서는 가짜를 넣는다.
pub struct Env {
    pub cfg: Config,
    pub secrets: Arc<dyn SecretStore>,
    pub http: Arc<dyn Http>,
    pub tokens: Arc<dyn Tokens>,
    pub feeds: Arc<dyn Feeds>,
}

impl Env {
    pub fn of(ctx: &Arc<Ctx>) -> Self {
        Self {
            cfg: ctx.config(),
            secrets: ctx.secrets.clone(),
            http: tting_task_manager_accounts::http(),
            tokens: Arc::new(tting_task_manager_accounts::CtxTokens(ctx.clone())),
            feeds: tting_task_manager_accounts::feeds(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AccountArgs {
    pub account: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RangeArgs {
    pub account: Option<String>,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateArgs {
    pub account: Option<String>,
    /// 캘린더 href. 비우면 첫 캘린더.
    pub calendar: Option<String>,
    #[serde(flatten)]
    pub fields: Fields,
}

#[derive(Debug, Deserialize)]
pub struct UpdateArgs {
    pub account: Option<String>,
    pub href: String,
    /// 읽은 판. 주면 그 사이 서버에서 바뀐 일정은 고치지 않는다.
    pub etag: Option<String>,
    #[serde(flatten)]
    pub fields: Fields,
}

#[derive(Debug, Deserialize)]
pub struct DeleteArgs {
    pub account: Option<String>,
    pub href: String,
    pub etag: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CalendarAccount {
    pub account: String,
    pub identity: Option<String>,
    pub write: bool,
    pub calendars: Vec<Calendar>,
}

#[derive(Debug, Serialize)]
pub struct EventOut {
    pub account: String,
    pub href: String,
    pub etag: Option<String>,
    #[serde(flatten)]
    pub event: ics::Event,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "calendar.list", |c, a: AccountArgs| async move {
        Ok(json!({"items": list(&Env::of(&c), a.account.as_deref()).await?}))
    });
    r.handle(&ctx, "calendar.events", |c, a: RangeArgs| async move {
        Ok(json!({"items": events(&Env::of(&c), &a).await?}))
    });
    r.handle(
        &ctx,
        "calendar.create_event",
        |c, a: CreateArgs| async move {
            let out = create(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(serde_json::to_value(out)?)
        },
    );
    r.handle(
        &ctx,
        "calendar.update_event",
        |c, a: UpdateArgs| async move {
            let out = update(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(serde_json::to_value(out)?)
        },
    );
    r.handle(
        &ctx,
        "calendar.delete_event",
        |c, a: DeleteArgs| async move {
            let href = a.href.clone();
            delete(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(json!({"ok": true, "href": href}))
        },
    );
    r
}

/// memory 의 일정이 바로 따라오게 수집을 깨운다.
pub(crate) fn after_write(ctx: &Arc<Ctx>) {
    for s in SOURCES.into_iter().filter(|s| *s != feed::SOURCE) {
        tokio::spawn(tting_task_manager_accounts::collect_now(ctx.clone(), s));
    }
}

fn calendar_accounts(cfg: &Config) -> Vec<(&String, &AccountConfig)> {
    cfg.accounts
        .iter()
        .filter(|(n, a)| is_calendar(n, a))
        .collect()
}

fn is_calendar(_: &str, a: &AccountConfig) -> bool {
    SOURCES.contains(&a.source.as_str())
}

/// 연결 이름을 주면 그 연결의 캘린더 계정, 아니면 쓸 수 있는 캘린더 계정이 하나일 때 그것.
fn pick<'a>(cfg: &'a Config, account: Option<&str>) -> AppResult<(&'a String, &'a AccountConfig)> {
    if let Some(name) = account.filter(|n| !n.is_empty()) {
        return names::pick(cfg, name, is_calendar);
    }
    let mut editable = calendar_accounts(cfg);
    editable.retain(|(_, a)| a.source != feed::SOURCE);
    match editable.as_slice() {
        [one] => Ok(*one),
        [] => Err(AppError::not_found("no calendar account")
            .with_key("server.error.calendar_no_account", Default::default())),
        many => {
            let names: Vec<String> = many
                .iter()
                .map(|(n, _)| names::of_account(cfg, n))
                .collect();
            Err(
                AppError::invalid(format!("pick a calendar account: {}", names.join(", "))).keyed(
                    "server.error.calendar_pick_account",
                    "accounts",
                    names.join(", "),
                ),
            )
        }
    }
}

fn extra(a: &AccountConfig, k: &str) -> Option<String> {
    a.extra
        .get(k)
        .and_then(serde_yaml::Value::as_str)
        .map(str::to_string)
}

enum Backend<'e> {
    Dav(Dav<'e>),
    Google(Google<'e>),
    Graph(Graph<'e>),
    Feed(Arc<str>),
}

async fn open<'e>(env: &'e Env, name: &str, a: &AccountConfig) -> AppResult<Backend<'e>> {
    if a.source == graph::SOURCE {
        let token = env.tokens.access_token(name, None).await?;
        return Ok(Backend::Graph(Graph::new(env.http.as_ref(), &token)));
    }
    if a.source == google::SOURCE {
        let url = extra(a, "mcp_url")
            .ok_or_else(|| tting_task_manager_accounts::client::not_connected(name))?;
        let token = env.tokens.access_token(name, Some(&url)).await?;
        return Ok(Backend::Google(
            Google::open(env.http.as_ref(), &url, &token).await?,
        ));
    }
    let secret = tting_task_manager_accounts::store::load_secret(
        env.secrets.as_ref(),
        &Owner::of(&env.cfg, name),
    )
    .await?
    .ok_or_else(|| tting_task_manager_accounts::client::not_connected(name))?;
    if a.source == feed::SOURCE {
        return Ok(Backend::Feed(env.feeds.fetch(&secret).await?));
    }
    let (Some(user), Some(server)) = (extra(a, "username"), extra(a, "server")) else {
        return Err(tting_task_manager_accounts::client::not_connected(name));
    };
    Ok(Backend::Dav(Dav::new(
        env.http.as_ref(),
        &server,
        &user,
        secret.expose(),
    )?))
}

fn read_only(name: &str) -> AppError {
    AppError::invalid(format!("{name}: read only"))
        .with_key("server.error.account_read_only", Default::default())
}

fn check_write(env: &Env, name: &str, a: &AccountConfig) -> AppResult<()> {
    if a.source == feed::SOURCE {
        return Err(read_only(&names::of_account(&env.cfg, name)));
    }
    if tting_task_manager_accounts::store::writable(a) {
        return Ok(());
    }
    let shown = names::of_account(&env.cfg, name);
    Err(
        AppError::forbidden(format!("{shown}: writing is off for this account")).keyed(
            "server.error.calendar_write_off",
            "account",
            shown,
        ),
    )
}

fn changed(href: &str) -> AppError {
    AppError::conflict(format!("{href}: changed on the server"))
        .with_key("server.error.calendar_event_changed", Default::default())
}

/// Google 일정은 etag 대신 마지막 고친 시각을 판으로 쓴다.
fn version(e: &Event) -> Option<String> {
    e.updated.map(|t| t.to_rfc3339())
}

/// Graph 일정 ID 는 사서함 안에서 하나라 그대로 `href` 로 쓴다.
fn graph_out(account: &str, event: Event) -> EventOut {
    EventOut {
        account: account.into(),
        href: event.uid.clone(),
        etag: version(&event),
        event,
    }
}

fn google_out(account: &str, calendar: &str, event: Event) -> EventOut {
    EventOut {
        account: account.into(),
        href: google::href(calendar, &event.uid),
        etag: version(&event),
        event,
    }
}

impl Backend<'_> {
    async fn calendars(&mut self) -> AppResult<Vec<Calendar>> {
        match self {
            Backend::Dav(d) => d.calendars().await,
            Backend::Google(g) => g.calendars().await,
            Backend::Graph(g) => g.calendars().await,
            Backend::Feed(text) => Ok(vec![Calendar {
                href: String::new(),
                name: tting_task_manager_feed::name(text),
            }]),
        }
    }

    async fn events(
        &mut self,
        account: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AppResult<Vec<EventOut>> {
        let mut out = Vec::new();
        for cal in self.calendars().await? {
            match self {
                Backend::Dav(d) => {
                    for res in d.events(&cal, from, to).await? {
                        for event in ics::parse(&res.ics) {
                            out.push(EventOut {
                                account: account.into(),
                                href: res.href.clone(),
                                etag: res.etag.clone(),
                                event,
                            });
                        }
                    }
                }
                Backend::Google(g) => {
                    for event in g.events(&cal.href, from, to).await? {
                        out.push(google_out(account, &cal.href, event));
                    }
                }
                Backend::Graph(g) => {
                    for event in g.events(&cal.href, from, to).await? {
                        out.push(graph_out(account, event));
                    }
                }
                Backend::Feed(text) => {
                    let live = feed::expand(text, from, to)
                        .into_iter()
                        .filter(|e| e.status.as_deref() != Some("CANCELLED"));
                    out.extend(live.map(|event| EventOut {
                        account: account.into(),
                        href: String::new(),
                        etag: None,
                        event,
                    }));
                }
            }
        }
        Ok(out)
    }
}

pub async fn list(env: &Env, account: Option<&str>) -> AppResult<Vec<CalendarAccount>> {
    let names: Vec<(&String, &AccountConfig)> = match account {
        Some(_) => vec![pick(&env.cfg, account)?],
        None => calendar_accounts(&env.cfg),
    };
    let mut out = Vec::new();
    for (name, a) in names {
        let mut b = open(env, name, a).await?;
        out.push(CalendarAccount {
            account: name.clone(),
            identity: tting_task_manager_accounts::store::identity_of(a.extra.get("identity")).1,
            write: tting_task_manager_accounts::store::writable(a),
            calendars: b.calendars().await?,
        });
    }
    Ok(out)
}

pub async fn events(env: &Env, r: &RangeArgs) -> AppResult<Vec<EventOut>> {
    if r.to < r.from || (r.to - r.from).num_days() > RANGE_MAX_DAYS {
        return Err(AppError::invalid(format!(
            "from..to must be 0..={RANGE_MAX_DAYS} days"
        )));
    }
    let names: Vec<(&String, &AccountConfig)> = match r.account {
        Some(_) => vec![pick(&env.cfg, r.account.as_deref())?],
        None => calendar_accounts(&env.cfg),
    };
    let mut out = Vec::new();
    for (name, a) in names {
        out.extend(open(env, name, a).await?.events(name, r.from, r.to).await?);
    }
    out.sort_by_key(|e| e.event.start);
    Ok(out)
}

fn event_of(account: &str, href: String, etag: Option<String>, text: &str) -> AppResult<EventOut> {
    let event = ics::parse(text)
        .into_iter()
        .find(|e| e.recurrence_id.is_none())
        .ok_or_else(|| AppError::internal("written event did not parse"))?;
    Ok(EventOut {
        account: account.into(),
        href,
        etag,
        event,
    })
}

pub async fn create(env: &Env, a: CreateArgs) -> AppResult<EventOut> {
    let (name, acc) = pick(&env.cfg, a.account.as_deref())?;
    check_write(env, name, acc)?;
    let calendar = a.calendar.filter(|c| !c.is_empty());
    let out = match open(env, name, acc).await? {
        Backend::Google(mut g) => {
            let cal = calendar.unwrap_or_else(|| GOOGLE_PRIMARY.into());
            let e = g.create(&cal, &a.fields).await?;
            google_out(name, &cal, e)
        }
        Backend::Graph(g) => graph_out(name, g.create(calendar.as_deref(), &a.fields).await?),
        Backend::Feed(_) => return Err(read_only(name)),
        Backend::Dav(dav) => {
            let cal = match calendar {
                Some(c) => c,
                None => dav
                    .calendars()
                    .await?
                    .into_iter()
                    .next()
                    .map(|c| c.href)
                    .ok_or_else(|| {
                        AppError::not_found(format!("{name}: no calendar"))
                            .with_key("server.error.calendar_no_account", Default::default())
                    })?,
            };
            let id = tting_task_manager_base::ids::new_id().to_lowercase();
            let text = ics::build(&format!("{id}@{UID_HOST}"), &a.fields, Utc::now())?;
            // 파일 이름에는 `@` 를 넣지 않는다(서버가 `%40` 으로 바꿔 돌려줘 href 가 달라진다).
            let href = format!("{}/{id}.ics", cal.trim_end_matches('/'));
            let etag = dav.put(&href, text.clone(), None).await?;
            event_of(name, href, etag, &text)?
        }
    };
    tracing::info!(account = %name, "calendar event created");
    Ok(out)
}

pub async fn update(env: &Env, a: UpdateArgs) -> AppResult<EventOut> {
    let (name, acc) = pick(&env.cfg, a.account.as_deref())?;
    check_write(env, name, acc)?;
    let out = match open(env, name, acc).await? {
        Backend::Google(mut g) => {
            let (cal, id) = google::split_href(&a.href)?;
            if let Some(want) = &a.etag
                && version(&g.get(cal, id).await?).as_ref() != Some(want)
            {
                return Err(changed(&a.href));
            }
            let e = g.update(cal, id, &a.fields).await?;
            google_out(name, cal, e)
        }
        Backend::Graph(g) => {
            if let Some(want) = &a.etag
                && version(&g.event(&a.href).await?).as_ref() != Some(want)
            {
                return Err(changed(&a.href));
            }
            graph_out(name, g.update(&a.href, &a.fields).await?)
        }
        Backend::Feed(_) => return Err(read_only(name)),
        Backend::Dav(dav) => {
            let current = dav.get(&a.href).await?;
            if let (Some(want), Some(have)) = (&a.etag, &current.etag)
                && want != have
            {
                return Err(changed(&a.href));
            }
            let text = ics::patch(&current.ics, &a.fields, Utc::now())?;
            let etag = dav
                .put(&a.href, text.clone(), current.etag.as_deref().or(Some("*")))
                .await?;
            event_of(name, a.href, etag, &text)?
        }
    };
    tracing::info!(account = %name, "calendar event updated");
    Ok(out)
}

pub async fn delete(env: &Env, a: DeleteArgs) -> AppResult<()> {
    let (name, acc) = pick(&env.cfg, a.account.as_deref())?;
    check_write(env, name, acc)?;
    match open(env, name, acc).await? {
        Backend::Google(mut g) => {
            let (cal, id) = google::split_href(&a.href)?;
            if let Some(want) = &a.etag
                && version(&g.get(cal, id).await?).as_ref() != Some(want)
            {
                return Err(changed(&a.href));
            }
            g.delete(cal, id).await?;
        }
        Backend::Graph(g) => {
            if let Some(want) = &a.etag
                && version(&g.event(&a.href).await?).as_ref() != Some(want)
            {
                return Err(changed(&a.href));
            }
            g.delete(&a.href).await?;
        }
        Backend::Dav(dav) => dav.delete(&a.href, a.etag.as_deref()).await?,
        Backend::Feed(_) => return Err(read_only(name)),
    }
    tracing::info!(account = %name, "calendar event deleted");
    Ok(())
}

/// 도구 인자 JSON → 인자 구조체. 모양이 틀리면 화면에 나가는 오류로.
pub(crate) fn args<T: serde::de::DeserializeOwned>(v: Value) -> AppResult<T> {
    serde_json::from_value(v).map_err(|e| {
        AppError::invalid(format!("calendar arguments: {e}"))
            .with_key("server.error.calendar_event_invalid", Default::default())
    })
}
