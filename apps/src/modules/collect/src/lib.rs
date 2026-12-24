//! 소스 수집기. 수집은 모델 없이 결정론적 코드로만 한다.
//!
//! 바깥 경계(HTTP · 토큰)는 [`env`] 의 트레이트 뒤에 있다. 토큰이 없으면 그 계정은
//! `skipped` 로 깔끔히 건너뛰고 sync_state 에 이유를 남긴다.

mod caldav;
pub mod chats;
mod common;
pub mod env;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod gcal;
pub mod github;
mod gmail;
pub mod handoff;
mod ics;
mod imap;
mod jira;
pub mod kakaotalk;
pub mod line;
mod linear;
mod linear_mcp;
pub mod messenger;
mod notion;
mod outlook;
pub mod read;
mod slack;
pub mod teams;
pub mod work;

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_mail::{Addr, Mail};
use tting_task_manager_mcp::McpClient;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_store::ops;

pub use env::{Account, CollectEnv, Report};

#[async_trait]
pub trait Collector: Send + Sync {
    fn source(&self) -> &'static str;
    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()>;
}

/// 소스 이름 → 수집기.
fn collector_for(source: &str) -> Option<Box<dyn Collector>> {
    Some(match source {
        "slack" => Box::new(slack::Slack),
        "github" => Box::new(github::GitHub),
        "linear" => Box::new(linear::Linear),
        "notion" => Box::new(notion::Notion),
        caldav::SOURCE => Box::new(caldav::CalDav),
        imap::SOURCE => Box::new(imap::Imap),
        ics::SOURCE => Box::new(ics::Ics),
        gcal::SOURCE => Box::new(gcal::GoogleCalendar),
        gmail::SOURCE => Box::new(gmail::Gmail),
        outlook::CALENDAR => Box::new(outlook::OutlookCalendar),
        outlook::MAIL => Box::new(outlook::OutlookMail),
        jira::SOURCE => Box::new(jira::Jira),
        kakaotalk::SOURCE => Box::new(kakaotalk::KakaoTalkRooms),
        teams::SOURCE => Box::new(teams::TeamsChats),
        line::SOURCE => Box::new(line::LineNotices),
        _ => return None,
    })
}

/// 계정 하나 수집. collect_runs · sync_state 를 남긴다.
pub async fn collect_account(env: &CollectEnv, acc: &Account) -> AppResult<Report> {
    let mut rep = Report::new(acc);
    let Some(c) = collector_for(&acc.source) else {
        rep.status = "skipped".into();
        rep.note = Some(format!("unknown source: {}", acc.source));
        return Ok(rep);
    };
    let sub = ops::ensure_subscription(
        &env.store,
        &acc.name,
        c.source(),
        "account",
        &acc.name,
        None,
    )
    .await?;
    let run = ops::start_collect_run(&env.store, &sub.id).await?;
    let res = c.collect(env, acc, &mut rep).await;
    if let Err(e) = &res {
        // 토큰·로그인이 없으면 건너뜀, 나머지는 오류.
        rep.status = if is_auth_missing(e) {
            "skipped".into()
        } else {
            "error".into()
        };
        rep.note = Some(tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300));
    }
    let resolved = common::resolve_link_refs(&env.store).await.unwrap_or(0);
    if resolved > 0 {
        rep.add("link_refs_resolved", resolved as i64);
    }
    let counts = serde_json::to_value(&rep.counts)?;
    ops::finish_collect_run(&env.store, run, &rep.status, &counts, rep.note.as_deref()).await?;
    ops::set_sync(&env.store, &sub.id, None, &rep.status, rep.note.as_deref()).await?;
    Ok(rep)
}

fn is_auth_missing(e: &AppError) -> bool {
    tting_task_manager_kakaotalk::needs_person(e)
        || tting_task_manager_teams::needs_person(e)
        || matches!(e, AppError::Forbidden(_))
        || e.key()
            .is_some_and(tting_task_manager_accounts::client::is_account_key)
}

/// 원문을 모으지 않는 소스: 보내기만 하는 계정, 할 일로만 읽는 계정([`work`]), 물어볼 때 읽는 앱([`chats`]).
const NOT_COLLECTED: [&str; 5] = [
    tting_task_manager_accounts::providers::SMTP,
    "figma",
    "trello",
    tting_task_manager_chats::App::Whatsapp.source(),
    tting_task_manager_chats::App::AppleMessages.source(),
];

/// 설정의 모든 계정 (소스 필터).
pub async fn collect_all(env: &CollectEnv, source: Option<&str>) -> AppResult<Vec<Report>> {
    tting_task_manager_store::items::seed_roster(&env.store, &env.config.people).await?;
    if let Err(e) = common::link_old_mail_senders(&env.store).await {
        tracing::debug!(error = %e, "linking senders of old mails skipped");
    }
    let mut out = Vec::new();
    for (name, a) in &env.config.accounts {
        if NOT_COLLECTED.contains(&a.source.as_str()) {
            continue;
        }
        let acc = Account::from_config(name, a);
        let want = source.is_none_or(|s| {
            s == acc.source
                || collector_for(s).map(|c| c.source())
                    == collector_for(&acc.source).map(|c| c.source())
        });
        if !want {
            continue;
        }
        out.push(collect_account(env, &acc).await?);
    }
    Ok(out)
}

fn live_env(ctx: &Arc<Ctx>) -> AppResult<CollectEnv> {
    Ok(CollectEnv {
        store: ctx.memory_sqlite()?.clone(),
        config: ctx.config(),
        http: Arc::new(env::LiveHttp::default()),
        tokens: Arc::new(tting_task_manager_accounts::CtxTokens(ctx.clone())),
        mailbox: Arc::new(tting_task_manager_mail::LiveMailbox),
        feeds: FEEDS.clone(),
        kakaotalk: tting_task_manager_kakaotalk::app(),
        teams: tting_task_manager_teams::app(),
        chats: tting_task_manager_chats::here(),
    })
}

const APP_MCP_TIMEOUT: Duration = Duration::from_secs(30);

/// 바뀌지 않은 캘린더를 다시 받지 않게 프로세스에 하나 둔다.
static FEEDS: LazyLock<Arc<LiveFeeds>> = LazyLock::new(Arc::default);

/// 한 번에 한 회차만.
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run_once(ctx: &Arc<Ctx>, source: Option<&str>) -> AppResult<Vec<Report>> {
    let _g = RUNNING.lock().await;
    // CLI 도 config.yml 을 고친다. 회차마다 다시 읽어 바로 반영한다.
    if let Err(e) = ctx.reload_config() {
        tracing::warn!(error = %e, "config.yml reload failed, collecting with the previous settings");
    }
    let env = live_env(ctx)?;
    let reps = collect_all(&env, source).await?;
    // 🤖 맡기기를 앱으로 넘긴다. 앱이 꺼져 있으면 다음 회차에.
    if source.is_none_or(|s| s == "slack") {
        let app = McpClient::new(&ctx.config().ports.app_url(), APP_MCP_TIMEOUT);
        match handoff::push_pending(&env.store, &app).await {
            Ok(n) if n > 0 => tracing::info!(n, "slack handoffs pushed"),
            Err(e) => tracing::warn!(error = %e, "slack handoff push failed"),
            _ => {}
        }
    }
    let n: i64 = reps
        .iter()
        .map(|r| {
            r.counts.get("inserted").copied().unwrap_or(0)
                + r.counts.get("changed").copied().unwrap_or(0)
        })
        .sum();
    if n > 0 {
        ctx.events.changed_with("memory", json!({"count": n}));
    }
    Ok(reps)
}

#[derive(Deserialize)]
struct CollectNowArgs {
    source: Option<String>,
}

#[derive(Deserialize)]
struct CallsArgs {
    account: String,
    #[serde(default)]
    known: Vec<work::Known>,
}

/// 앱이 보낸 메일 한 통.
#[derive(Deserialize)]
struct SentArgs {
    account: String,
    /// 제공자가 준 ID, 없으면 메시지 ID
    id: String,
    from: Addr,
    to: Vec<Addr>,
    cc: Vec<Addr>,
    bcc: Vec<Addr>,
    subject: String,
    text: String,
    message_id: Option<String>,
    references: Vec<String>,
    at: DateTime<Utc>,
}

async fn record_sent(ctx: &Arc<Ctx>, a: SentArgs) -> AppResult<()> {
    let env = live_env(ctx)?;
    let acc = store_account(&env.config, &a.account)?;
    let mail = Mail {
        message_id: a.message_id,
        references: a.references,
        subject: Some(a.subject),
        from: Some(a.from),
        to: a.to,
        cc: a.cc,
        date: Some(a.at),
        text: Some(a.text),
        ..Default::default()
    };
    let extra = json!({"sent": true, "bcc": a.bcc});
    let source = acc.source.clone();
    let mut rep = Report::new(&acc);
    imap::save_mail(&env, &acc, &source, a.id, &mail, extra, &mut rep).await?;
    ctx.events.changed_with("memory", json!({"count": 1}));
    Ok(())
}

fn store_account(cfg: &Config, name: &str) -> AppResult<Account> {
    let a = cfg.accounts.get(name);
    let a = a.ok_or_else(|| tting_task_manager_accounts::client::not_connected(name))?;
    Ok(Account::from_config(name, a))
}

/// `memory.collect_now { source? }` → `{ items: Report[] }`.
/// 수집은 따로 띄운 작업에서 돈다: 부른 쪽이 먼저 끊어도(앱 서버는 5초만 기다린다) 끝까지 모은다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "memory.collect_now",
        |c: Arc<Ctx>, a: CollectNowArgs| async move {
            let reps = tokio::spawn(async move { run_once(&c, a.source.as_deref()).await })
                .await
                .map_err(AppError::internal)??;
            Ok(json!({"items": reps}))
        },
    );
    r.handle(&ctx, "memory.calls", |c, a: CallsArgs| async move {
        let found = work::inbox::mine(c.memory_sqlite()?, &a.account, &a.known).await?;
        Ok(json!({"items": found}))
    });
    r.handle(&ctx, "memory.record_sent", |c, a: SentArgs| async move {
        record_sent(&c, a).await?;
        Ok(json!({"ok": true}))
    });
    r
}

/// 설정 `loops.collect` 간격(기본 10분)마다 수집한다. DB 가 없으면 조용히 쉰다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let c = ctx.clone();
    tting_task_manager_runtime::every_setting(c, "collect", move || {
        let ctx = ctx.clone();
        async move {
            ctx.memory_sqlite()?;
            let reps = run_once(&ctx, None).await?;
            for r in reps.iter().filter(|r| r.status == "error") {
                tracing::warn!(account = %r.account, note = ?r.note, "collect error");
            }
            Ok::<(), AppError>(())
        }
    });
}
