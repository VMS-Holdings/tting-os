//! 캘린더 계정의 일정 읽기 · 쓰기. 앱 서버가 키 저장소의 비밀번호로 서버에 바로 쓰고, 쓴 뒤 memory 수집을 깨운다.
//! 수집(memory `kind=event`)은 collect 의 `caldav` 수집기가 이 크레이트의 [`dav`] · [`ics`] 로 한다.

pub mod dav;
pub mod ics;
mod tools;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{AccountConfig, Config};
use tting_os_mcp::Http;
use tting_os_runtime::Ctx;
use tting_os_secrets::SecretStore;
use tting_os_server_kit::Rpc;

pub use tools::tools;

use crate::dav::{Calendar, Dav};
use crate::ics::Fields;

/// 일정을 읽고 쓰는 계정 소스.
pub const SOURCES: [&str; 1] = ["caldav"];
const RANGE_MAX_DAYS: i64 = 93;
const UID_HOST: &str = "tting-os";

/// 계정 설정 · 비밀 · HTTP. 앱 서버에서는 [`Env::of`], 시험에서는 가짜를 넣는다.
pub struct Env {
    pub cfg: Config,
    pub secrets: Arc<dyn SecretStore>,
    pub http: Arc<dyn Http>,
}

impl Env {
    pub fn of(ctx: &Ctx) -> Self {
        Self {
            cfg: ctx.config(),
            secrets: ctx.secrets.clone(),
            http: tting_os_accounts::http(),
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
    for s in SOURCES {
        tokio::spawn(tting_os_accounts::collect_now(ctx.clone(), s));
    }
}

fn calendar_accounts(cfg: &Config) -> Vec<(&String, &AccountConfig)> {
    cfg.accounts
        .iter()
        .filter(|(_, a)| SOURCES.contains(&a.source.as_str()))
        .collect()
}

/// 이름을 주면 그 계정, 아니면 캘린더 계정이 하나일 때 그것.
fn pick<'a>(cfg: &'a Config, account: Option<&str>) -> AppResult<(&'a String, &'a AccountConfig)> {
    let all = calendar_accounts(cfg);
    if let Some(name) = account.filter(|n| !n.is_empty()) {
        return all
            .into_iter()
            .find(|(n, _)| n.as_str() == name)
            .ok_or_else(|| {
                AppError::not_found(format!("calendar account {name}")).keyed(
                    "server.error.calendar_no_account",
                    "account",
                    name,
                )
            });
    }
    match all.as_slice() {
        [one] => Ok(*one),
        [] => Err(AppError::not_found("no calendar account").keyed(
            "server.error.calendar_no_account",
            "account",
            "",
        )),
        many => {
            let names: Vec<&str> = many.iter().map(|(n, _)| n.as_str()).collect();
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

fn writable(a: &AccountConfig) -> bool {
    a.extra.get("write").and_then(serde_yaml::Value::as_bool) == Some(true)
}

async fn open<'e>(env: &'e Env, name: &str, a: &AccountConfig) -> AppResult<Dav<'e>> {
    let password = tting_os_accounts::store::load_password(env.secrets.as_ref(), name)
        .await?
        .ok_or_else(|| tting_os_accounts::client::not_connected(name))?;
    let (Some(user), Some(server)) = (extra(a, "username"), extra(a, "server")) else {
        return Err(tting_os_accounts::client::not_connected(name));
    };
    Dav::new(env.http.as_ref(), &server, &user, password.expose())
}

fn check_write(name: &str, a: &AccountConfig) -> AppResult<()> {
    if writable(a) {
        return Ok(());
    }
    Err(
        AppError::forbidden(format!("{name}: writing is off for this account")).keyed(
            "server.error.calendar_write_off",
            "account",
            name,
        ),
    )
}

pub async fn list(env: &Env, account: Option<&str>) -> AppResult<Vec<CalendarAccount>> {
    let names: Vec<(&String, &AccountConfig)> = match account {
        Some(_) => vec![pick(&env.cfg, account)?],
        None => calendar_accounts(&env.cfg),
    };
    let mut out = Vec::new();
    for (name, a) in names {
        let dav = open(env, name, a).await?;
        out.push(CalendarAccount {
            account: name.clone(),
            identity: tting_os_accounts::store::identity_of(a).1,
            write: writable(a),
            calendars: dav.calendars().await?,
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
        let dav = open(env, name, a).await?;
        for cal in dav.calendars().await? {
            for res in dav.events(&cal, r.from, r.to).await? {
                for event in ics::parse(&res.ics) {
                    out.push(EventOut {
                        account: name.clone(),
                        href: res.href.clone(),
                        etag: res.etag.clone(),
                        event,
                    });
                }
            }
        }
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
    check_write(name, acc)?;
    let dav = open(env, name, acc).await?;
    let cal = match a.calendar.filter(|c| !c.is_empty()) {
        Some(c) => c,
        None => dav
            .calendars()
            .await?
            .into_iter()
            .next()
            .map(|c| c.href)
            .ok_or_else(|| {
                AppError::not_found(format!("{name}: no calendar")).keyed(
                    "server.error.calendar_no_account",
                    "account",
                    name.as_str(),
                )
            })?,
    };
    let id = tting_os_base::ids::new_id().to_lowercase();
    let text = ics::build(&format!("{id}@{UID_HOST}"), &a.fields, Utc::now())?;
    // 파일 이름에는 `@` 를 넣지 않는다(서버가 `%40` 으로 바꿔 돌려줘 href 가 달라진다).
    let href = format!("{}/{id}.ics", cal.trim_end_matches('/'));
    let etag = dav.put(&href, text.clone(), None).await?;
    tracing::info!(account = %name, "calendar event created");
    event_of(name, href, etag, &text)
}

pub async fn update(env: &Env, a: UpdateArgs) -> AppResult<EventOut> {
    let (name, acc) = pick(&env.cfg, a.account.as_deref())?;
    check_write(name, acc)?;
    let dav = open(env, name, acc).await?;
    let current = dav.get(&a.href).await?;
    if let (Some(want), Some(have)) = (&a.etag, &current.etag)
        && want != have
    {
        return Err(
            AppError::conflict(format!("{}: changed on the server", a.href))
                .with_key("server.error.calendar_event_changed", Default::default()),
        );
    }
    let text = ics::patch(&current.ics, &a.fields, Utc::now())?;
    let etag = dav
        .put(&a.href, text.clone(), current.etag.as_deref().or(Some("*")))
        .await?;
    tracing::info!(account = %name, "calendar event updated");
    event_of(name, a.href, etag, &text)
}

pub async fn delete(env: &Env, a: DeleteArgs) -> AppResult<()> {
    let (name, acc) = pick(&env.cfg, a.account.as_deref())?;
    check_write(name, acc)?;
    let dav = open(env, name, acc).await?;
    dav.delete(&a.href, a.etag.as_deref()).await?;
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
