//! 외부 쓰기 단일 관문(outbox). 외부 API 쓰기는 이 크레이트만 한다(예외: Run 코드 작업의 GitHub 브랜치/PR).
//! 다른 크레이트는 [`enqueue`] 로 `outputs` 표에 적재만 한다.

mod allow;
mod deliver;
mod feedback;
mod figma;
mod kakaotalk;
mod mail;
mod message;
mod messenger;
mod rate;
mod send;
mod slack;
mod stand_in;
mod teams;

/// 통합 시험이 허용 목록을 바로 보는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub use crate::allow::check;
    pub use crate::deliver::{Job, Route, deliver};
    pub use crate::figma::{Note as FigmaNote, queue as queue_figma, release as release_figma};
    pub use crate::kakaotalk::{queue, release};
    pub use crate::slack::{
        Message as SlackMessage, queue as queue_slack, release as release_slack,
    };
    pub use crate::teams::{queue as queue_teams, release as release_teams};
}

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex, ids::new_id};
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first, scalar};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, list_limit, object, req,
    require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoticeLevel, Rpc, require_screen};

pub use figma::tools as figma_tools;
use mail::ReleaseArgs;
pub use mail::{WaitingMail, waiting_mails};
pub use message::{WaitingMessage, route as message_route, waiting_messages};
pub use messenger::tools as messenger_tools;
pub use slack::tools as slack_tools;

/// 앱이 뜰 때 한 번: 보내던 중에 꺼진 것은 나갔는지 모른다고 표시한다.
pub async fn boot(ctx: &Ctx) {
    mail::boot(ctx).await;
}

/// 받은 메일 하나 (「할 일로」가 원문을 확인한다).
pub async fn received_mail(ctx: &Ctx, id: &str) -> AppResult<serde_json::Value> {
    mail::received(ctx, id).await
}
use rate::RateLimiter;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewOutput {
    /// `linear` | `slack` | `mail` | `kakaotalk` | `teams` | `figma`
    pub target: String,
    /// `linear_create` · `linear_comment` · `linear_state` · `slack_dm` · `slack_send` · `mail_send` · `kakaotalk_send` · `teams_send` · `figma_comment`
    pub kind: String,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
    pub account: Option<String>,
    pub payload: Value,
    /// 같은 키는 한 번만 적재된다.
    pub idempotency_key: String,
    /// true 면 `held` 로 적재 (사용자 확인 전).
    #[serde(default)]
    pub held: bool,
}

/// 적재. 이미 같은 `idempotency_key` 가 있으면 그 id 를 돌려준다.
pub fn enqueue_in(tx: &Transaction<'_>, o: &NewOutput) -> AppResult<String> {
    let state = if o.held { "held" } else { "queued" };
    scalar(
        tx,
        "INSERT INTO outputs (id, target, kind, task_id, run_id, account, payload, state, idempotency_key, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
         ON CONFLICT (idempotency_key) DO UPDATE SET idempotency_key = excluded.idempotency_key
         RETURNING id",
        params![
            new_id(),
            o.target,
            o.kind,
            o.task_id,
            o.run_id,
            o.account,
            Json(&o.payload),
            state,
            o.idempotency_key,
            Ms::now()
        ],
    )
}

pub async fn enqueue(db: &Store, o: &NewOutput) -> AppResult<String> {
    let o = o.clone();
    db.write(move |tx| enqueue_in(tx, &o)).await
}

#[derive(Debug, Clone, Serialize)]
pub struct OutputRow {
    pub id: String,
    pub target: String,
    pub kind: String,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
    pub account: Option<String>,
    pub payload: Value,
    pub state: String,
    pub idempotency_key: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub result: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

impl OutputRow {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            target: r.get("target")?,
            kind: r.get("kind")?,
            task_id: r.get("task_id")?,
            run_id: r.get("run_id")?,
            account: r.get("account")?,
            payload: r.json("payload")?,
            state: r.get("state")?,
            idempotency_key: r.get("idempotency_key")?,
            attempts: r.get("attempts")?,
            last_error: r.get("last_error")?,
            result: r.json_opt("result")?,
            created_at: r.time("created_at")?,
            sent_at: r.time_opt("sent_at")?,
        })
    }
}

const COLS: &str = "id, target, kind, task_id, run_id, account, payload, state, idempotency_key, attempts, last_error, result, created_at, sent_at";
/// 지운 할 일 · Run 의 것이 아닌 줄. 되살리면 다시 기다리는 것이 되도록 취소하지 않고 거른다.
pub const ALIVE: &str =
    "NOT EXISTS (SELECT 1 FROM items i WHERE i.id = outputs.task_id AND i.invalid_at IS NOT NULL)
     AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.id = outputs.run_id AND r.deleted_at IS NOT NULL)";
const STATES: [&str; 6] = ["held", "queued", "sending", "sent", "failed", "canceled"];
/// 일시 오류 재시도 상한.
const MAX_ATTEMPTS: i64 = 5;
/// 한 회차에 꺼내는 건수.
const TICK_BATCH: i64 = 50;
const TICK_EVERY: Duration = Duration::from_secs(5);
const LIST_DEFAULT: i64 = 100;
const LIST_MAX: i64 = 500;
/// 실패 사유로 남기는 최대 글자 수.
const ERROR_CHARS: usize = 300;
const SETTINGS_ROUTE: &str = "/settings/outputs";
const CANCELED_NOTICE: &str = "server.notice.output_canceled";

pub async fn list(db: &Store, state: Option<&str>, limit: i64) -> AppResult<Vec<OutputRow>> {
    if let Some(s) = state
        && !STATES.contains(&s)
    {
        return Err(AppError::invalid(format!("unknown status: {s}")));
    }
    let state = state.map(str::to_owned);
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {COLS} FROM outputs WHERE (?1 IS NULL OR state = ?1) AND (state IN ('sent','canceled') OR ({ALIVE})) ORDER BY created_at DESC LIMIT ?2"
            ),
            params![state, limit.clamp(1, LIST_MAX)],
            OutputRow::from_row,
        )
    })
    .await
}

fn get_in(c: &Connection, id: &str) -> AppResult<OutputRow> {
    first(
        c,
        &format!("SELECT {COLS} FROM outputs WHERE id = ?1"),
        [id],
        OutputRow::from_row,
    )?
    .ok_or_else(|| AppError::not_found(format!("output {id}")))
}

pub async fn get(db: &Store, id: &str) -> AppResult<OutputRow> {
    let id = id.to_owned();
    db.read(move |c| get_in(c, &id)).await
}

const STUCK_AFTER: chrono::TimeDelta = chrono::TimeDelta::minutes(10);
const RECENT_FAILURES: chrono::TimeDelta = chrono::TimeDelta::hours(24);

/// 보낼 수 있는데도 10분 넘게 queued 인 것 수 (진단). 스위치가 꺼져 있던 동안 기다린 것은 켠 뒤부터 센다.
pub async fn stuck_queued(ctx: &Ctx) -> AppResult<i64> {
    let before = Utc::now() - STUCK_AFTER;
    let since = *ctx.sending_since.lock().expect("sending lock");
    if !ctx.config().outputs.enabled || since.is_none_or(|t| DateTime::<Utc>::from(t) > before) {
        return Ok(0);
    }
    ctx.app_sqlite()?
        .read(move |c| {
            scalar(
                c,
                &format!("SELECT count(*) FROM outputs WHERE state = 'queued' AND created_at < ?1 AND {ALIVE}"),
                [Ms(before)],
            )
        })
        .await
}

pub(crate) fn of_deleted() -> AppError {
    AppError::conflict("its task or run was deleted")
}

/// 24시간 안에 실패한 것 수 (진단).
pub async fn failed_recent(db: &Store) -> AppResult<i64> {
    let since = Ms(Utc::now() - RECENT_FAILURES);
    db.read(move |c| {
        scalar(
            c,
            "SELECT count(*) FROM outputs WHERE state = 'failed' AND created_at > ?1",
            [since],
        )
    })
    .await
}

/// `sql` 은 `?1` 에 id 를 받아 바꿀 수 있을 때만 바꾸는 UPDATE. 바꾸지 못했으면 지금 상태로 conflict.
async fn transition(
    db: &Store,
    id: &str,
    sql: &'static str,
    action: &'static str,
) -> AppResult<OutputRow> {
    let id = id.to_owned();
    db.write(move |tx| {
        match first(
            tx,
            &format!("{sql} RETURNING {COLS}"),
            [&id],
            OutputRow::from_row,
        )? {
            Some(r) => Ok(r),
            None => {
                let r = get_in(tx, &id)?;
                Err(AppError::conflict(format!(
                    "already {}; cannot {action}",
                    r.state
                )))
            }
        }
    })
    .await
}

/// 아직 보내지 않은 것(held · queued · failed)만 취소된다.
pub async fn cancel(db: &Store, id: &str) -> AppResult<OutputRow> {
    transition(
        db,
        id,
        "UPDATE outputs SET state = 'canceled', last_error = COALESCE(last_error, 'canceled by user')
         WHERE id = ?1 AND state IN ('held','queued','failed')",
        "cancel",
    )
    .await
}

async fn cancel_one(ctx: &Arc<Ctx>, id: &str) -> AppResult<OutputRow> {
    let row = cancel(ctx.app_sqlite()?, id).await?;
    mail::remove_files(ctx, id).await;
    ctx.events.changed("outputs");
    Ok(row)
}

/// held → queued (사용자 확인).
pub async fn release(db: &Store, id: &str) -> AppResult<OutputRow> {
    transition(
        db,
        id,
        "UPDATE outputs SET state = 'queued' WHERE id = ?1 AND state = 'held'",
        "release",
    )
    .await
}

/// 루프 상태 (속도제한 창).
pub struct Outbox {
    limiter: Mutex<RateLimiter>,
    started: Instant,
}

impl Outbox {
    pub fn new() -> Self {
        Self {
            limiter: Mutex::new(RateLimiter::new()),
            started: Instant::now(),
        }
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// 한 회차. 보낸 건수를 돌려준다. `outputs.enabled=false` 면 아무것도 보내지 않는다 (모두 보류).
    pub async fn tick(&self, ctx: &Ctx) -> AppResult<usize> {
        let cfg = ctx.config();
        {
            let mut since = ctx.sending_since.lock().expect("sending lock");
            if !cfg.outputs.enabled {
                *since = None;
                return Ok(0);
            }
            since.get_or_insert_with(SystemTime::now);
        }
        let pool = ctx.app_sqlite()?;
        let rows = pool
            .read(|c| {
                all(
                    c,
                    &format!(
                        "SELECT {COLS} FROM outputs WHERE state = 'queued' AND target NOT IN ('mail', 'kakaotalk', 'teams', 'figma') AND {ALIVE} ORDER BY created_at LIMIT ?1"
                    ),
                    [TICK_BATCH],
                    OutputRow::from_row,
                )
            })
            .await?;
        let dm_user = cfg.outputs.slack_dm_user.clone();
        let mut sent = 0;
        for row in rows {
            if let Err(e) = allow::check(&row.target, &row.kind, &row.payload, dm_user.as_deref()) {
                set_state(pool, &row.id, "failed", Some(e.text()), None).await?;
                continue;
            }
            let issue = allow::issue_key(&row.kind, &row.payload);
            if !self
                .limiter
                .lock()
                .await
                .try_acquire(issue.as_deref(), self.now_ms())
            {
                continue;
            }
            // 다른 회차와 겹치지 않게 선점한다.
            let id = row.id.clone();
            let claimed = pool
                .write(move |tx| {
                    exec(
                        tx,
                        &format!("UPDATE outputs SET state = 'sending', attempts = attempts + 1 WHERE id = ?1 AND state = 'queued' AND {ALIVE}"),
                        [&id],
                    )
                })
                .await?;
            if claimed == 0 {
                continue;
            }
            match deliver(ctx, &row, dm_user.as_deref()).await {
                Ok(Delivery::Sent(result)) => {
                    set_state(pool, &row.id, "sent", None, Some(result)).await?;
                    sent += 1;
                }
                Ok(Delivery::Canceled(why)) => {
                    set_state(pool, &row.id, "canceled", Some(&why), None).await?;
                    notify_canceled(ctx, pool, &row, &why).await;
                }
                Err(e) => {
                    let msg = tting_task_manager_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS);
                    let retry =
                        matches!(e, AppError::Unavailable(_)) && row.attempts + 1 < MAX_ATTEMPTS;
                    set_state(
                        pool,
                        &row.id,
                        if retry { "queued" } else { "failed" },
                        Some(&msg),
                        None,
                    )
                    .await?;
                    if !retry {
                        ctx.events.notice(
                            NoticeLevel::Error,
                            "server.notice.output_failed",
                            json!({"error": msg}),
                            Some(json!(SETTINGS_ROUTE)),
                        );
                    }
                }
            }
        }
        if sent > 0 {
            ctx.events.changed("outputs");
        }
        Ok(sent)
    }
}

impl Default for Outbox {
    fn default() -> Self {
        Self::new()
    }
}

enum Delivery {
    Sent(Value),
    Canceled(String),
}

fn missing(source: &str) -> AppError {
    AppError::invalid(format!("no {source} account token in the secret store")).keyed(
        "server.error.account_token_missing",
        "source",
        source,
    )
}

async fn deliver(ctx: &Ctx, row: &OutputRow, dm_user: Option<&str>) -> AppResult<Delivery> {
    let acct = row.account.as_deref();
    let p = &row.payload;
    let s = |k: &str| {
        p.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    match row.kind.as_str() {
        "slack_dm" => {
            let token = tting_task_manager_accounts::source_token(ctx, "slack", acct)
                .await?
                .ok_or_else(|| missing("slack"))?;
            let me =
                dm_user.ok_or_else(|| AppError::invalid("outputs.slack_dm_user is not set"))?;
            Ok(Delivery::Sent(
                send::slack_self_dm(&token, me, &s("text")).await?,
            ))
        }
        kind => {
            let token = tting_task_manager_accounts::source_token(ctx, "linear", acct)
                .await?
                .ok_or_else(|| missing("linear"))?;
            if kind == "linear_create" {
                let team = p
                    .get("team")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| ctx.config().outputs.linear_team)
                    .ok_or_else(|| {
                        AppError::invalid("no Linear team (payload.team or outputs.linear_team)")
                    })?;
                return Ok(Delivery::Sent(send::linear_create(&token, &team, p).await?));
            }
            // 보내기 직전에 대상 이슈가 이미 닫혔는지 다시 본다.
            let issue = send::linear_issue(&token, &s("issue_id")).await?;
            if issue.is_closed() {
                return Ok(Delivery::Canceled(format!(
                    "{} is already {}",
                    issue.identifier, issue.state_name
                )));
            }
            if kind == "linear_comment" {
                Ok(Delivery::Sent(
                    send::linear_comment(&token, &issue.id, &s("body")).await?,
                ))
            } else {
                let want = s("state");
                let state_id = issue
                    .state_for(&want)
                    .ok_or_else(|| AppError::invalid(format!("the team has no {want} state")))?;
                Ok(Delivery::Sent(
                    send::linear_set_state(&token, &issue.id, &state_id).await?,
                ))
            }
        }
    }
}

async fn notify_canceled(ctx: &Ctx, pool: &Store, row: &OutputRow, why: &str) {
    let vars = std::collections::BTreeMap::from([
        ("kind".to_string(), json!(row.kind)),
        ("reason".to_string(), json!(why)),
    ]);
    ctx.events.notice(
        NoticeLevel::Warn,
        CANCELED_NOTICE,
        json!(vars),
        Some(json!(SETTINGS_ROUTE)),
    );
    if row.kind == "slack_dm" {
        return;
    }
    let o = NewOutput {
        target: "slack".into(),
        kind: "slack_dm".into(),
        task_id: row.task_id.clone(),
        run_id: row.run_id.clone(),
        account: None,
        payload: json!({"text": ctx.t(CANCELED_NOTICE, &vars)}),
        idempotency_key: format!("canceled-notice:{}", row.id),
        held: false,
    };
    if let Err(e) = enqueue(pool, &o).await {
        tracing::warn!(error = %e, "enqueue cancel notice failed");
    }
}

pub(crate) async fn set_state(
    db: &Store,
    id: &str,
    state: &str,
    err: Option<&str>,
    result: Option<Value>,
) -> AppResult<()> {
    let (id, state, err) = (id.to_owned(), state.to_owned(), err.map(str::to_owned));
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE outputs SET state = ?2, last_error = COALESCE(?3, last_error), result = COALESCE(?4, result),
               sent_at = CASE WHEN ?2 = 'sent' THEN COALESCE(sent_at, ?5) ELSE sent_at END
             WHERE id = ?1",
            params![id, state, err, result.map(Json), Ms::now()],
        )
    })
    .await?;
    Ok(())
}

#[derive(Deserialize)]
struct ListArgs {
    state: Option<String>,
    limit: Option<i64>,
}
#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "outputs.list", |c, a: ListArgs| async move {
        let items = list(
            c.app_sqlite()?,
            a.state.as_deref(),
            a.limit.unwrap_or(LIST_DEFAULT),
        )
        .await?;
        Ok(json!({"items": items, "enabled": c.config().outputs.enabled}))
    });
    r.handle(&ctx, "outputs.cancel", |c, a: IdArgs| async move {
        cancel_one(&c, &a.id).await
    });
    r.handle(&ctx, "outputs.release", |c, a: ReleaseArgs| async move {
        require_screen()?;
        let db = c.app_sqlite()?;
        match get(db, &a.id).await?.kind.as_str() {
            mail::KIND => mail::release(&c, &a).await?,
            kakaotalk::KIND => {
                let app = tting_task_manager_kakaotalk::app();
                kakaotalk::release(&c, app, &a.id, a._via.is_some()).await?;
            }
            teams::KIND => {
                let app = tting_task_manager_teams::app();
                teams::release(&c, app, &a.id, a._via.is_some()).await?;
            }
            slack::KIND => slack::release(&c, &a.id, a._via.is_some()).await?,
            figma::KIND => figma::release(&c, &a.id, a._via.is_some()).await?,
            _ => {
                release(db, &a.id).await?;
                c.events.changed("outputs");
            }
        }
        Ok(json!({"ok": true}))
    });
    mail::rpc(&ctx, &mut r);
    r
}

/// 앱 안 대화만 내는 tting-task-manager 불만 신고 도구.
pub fn feedback_tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    feedback::tools(ctx, reg)
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    mail::tools(&ctx, reg)?;
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "queue_output",
        vec![
            req(
                "kind",
                enumeration(&[
                    "linear_create",
                    "linear_comment",
                    "linear_state",
                    "slack_dm",
                ]),
            ),
            req("payload", object()),
            arg("task", string()),
            arg("hold", boolean()),
        ],
        |c, a, tc| async move {
            let kind = require_str(&a, "kind")?.to_string();
            let target = if kind == "slack_dm" {
                "slack"
            } else {
                "linear"
            };
            let payload = a.get("payload").cloned().unwrap_or(Value::Null);
            allow::check(
                target,
                &kind,
                &payload,
                c.config().outputs.slack_dm_user.as_deref(),
            )?;
            let task_id = str_arg(&a, "task")
                .map(tting_task_manager_base::refs::parse_ref)
                .transpose()?;
            let key = format!(
                "mcp:{}",
                &sha256_hex(format!("{kind}|{payload}|{task_id:?}"))[..24]
            );
            let o = NewOutput {
                target: target.into(),
                kind,
                task_id,
                run_id: tc.headers.get("x-tting-task-manager-run").cloned(),
                account: None,
                payload,
                idempotency_key: key,
                held: a.get("hold").and_then(Value::as_bool).unwrap_or(false),
            };
            let id = enqueue(c.app_sqlite()?, &o).await?;
            c.events.changed("outputs");
            let enabled = c.config().outputs.enabled;
            let note = if enabled {
                "leaves the send queue within 5 seconds"
            } else {
                "held because outputs.enabled is false"
            };
            Ok(ToolOutput::new(
                format!("{} queued ({id}): {note}", o.kind),
                json!({"id": id, "enabled": enabled}),
            ))
        },
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "list_outputs",
        vec![arg("state", enumeration(&STATES)), limit_arg()],
        |c, a, _| async move {
            let items = list(c.app_sqlite()?, str_arg(&a, "state"), list_limit(&a)).await?;
            let summary = format!("{} outputs", items.len());
            Ok(ToolOutput::new(summary, json!({"items": items})))
        },
    )?;
    Ok(())
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    let outbox = Arc::new(Outbox::new());
    tting_task_manager_runtime::every("outputs.outbox", TICK_EVERY, move || {
        let ctx = ctx.clone();
        let ob = outbox.clone();
        async move {
            ob.tick(&ctx).await?;
            // 기억에 못 남기면 다음 회차에 남긴다.
            if let Err(e) = mail::record_pending(&ctx).await {
                tracing::debug!(error = %e, "sent mail waits for the memory server");
            }
            Ok(())
        }
    });
}
