//! 외부 쓰기 단일 관문(outbox).
//!
//! 외부 API 쓰기는 이 크레이트만 한다 (예외: Run 코드 작업의 GitHub 브랜치/PR).
//! 다른 크레이트는 [`enqueue`] 로 `outputs` 표에 적재만 한다.

pub mod allow;
mod rate;
pub mod secrets;
mod send;

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tting_os_base::{AppError, AppResult, hash::sha256_hex, ids::new_id};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};
use tting_os_mcp::{
    ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, list_limit, object, req,
    require_str, str_arg, string,
};
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

use rate::RateLimiter;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewOutput {
    /// `linear` | `slack`
    pub target: String,
    /// `linear_create` · `linear_comment` · `linear_state` · `slack_dm`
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
pub async fn enqueue(pool: &PgPool, o: &NewOutput) -> AppResult<String> {
    let id = new_id();
    let state = if o.held { "held" } else { "queued" };
    let row: (String,) = sqlx::query_as(
        "INSERT INTO outputs (id, target, kind, task_id, run_id, account, payload, state, idempotency_key)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
         ON CONFLICT (idempotency_key) DO UPDATE SET idempotency_key = EXCLUDED.idempotency_key
         RETURNING id",
    )
    .bind(&id)
    .bind(&o.target)
    .bind(&o.kind)
    .bind(&o.task_id)
    .bind(&o.run_id)
    .bind(&o.account)
    .bind(&o.payload)
    .bind(state)
    .bind(&o.idempotency_key)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(row.0)
}

#[derive(Debug, Clone, Serialize, FromRow)]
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
    pub attempts: i32,
    pub last_error: Option<String>,
    pub result: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

const COLS: &str = "id, target, kind, task_id, run_id, account, payload, state, idempotency_key, attempts, last_error, result, created_at, sent_at";
const STATES: [&str; 6] = ["held", "queued", "sending", "sent", "failed", "canceled"];
/// 일시 오류 재시도 상한.
const MAX_ATTEMPTS: i32 = 5;
/// 한 회차에 꺼내는 건수.
const TICK_BATCH: i64 = 50;
const TICK_EVERY: Duration = Duration::from_secs(5);
const LIST_DEFAULT: i64 = 100;
const LIST_MAX: i64 = 500;
/// 실패 사유로 남기는 최대 글자 수.
const ERROR_CHARS: usize = 300;

pub async fn list(pool: &PgPool, state: Option<&str>, limit: i64) -> AppResult<Vec<OutputRow>> {
    if let Some(s) = state
        && !STATES.contains(&s)
    {
        return Err(AppError::invalid(format!("unknown status: {s}")));
    }
    sqlx::query_as::<_, OutputRow>(&format!(
        "SELECT {COLS} FROM outputs WHERE ($1::text IS NULL OR state = $1) ORDER BY created_at DESC LIMIT $2"
    ))
    .bind(state)
    .bind(limit.clamp(1, LIST_MAX))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 보내기 전(held·queued)만 취소된다.
pub async fn cancel(pool: &PgPool, id: &str) -> AppResult<OutputRow> {
    let r = sqlx::query_as::<_, OutputRow>(&format!(
        "UPDATE outputs SET state = 'canceled', last_error = COALESCE(last_error, '사용자 취소')
         WHERE id = $1 AND state IN ('held','queued','failed') RETURNING {COLS}"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    match r {
        Some(r) => Ok(r),
        None => {
            let exists: Option<(String,)> =
                sqlx::query_as("SELECT state FROM outputs WHERE id = $1")
                    .bind(id)
                    .fetch_optional(pool)
                    .await
                    .map_err(db_err)?;
            match exists {
                Some((s,)) => Err(AppError::conflict(format!("already {s}; cannot cancel"))),
                None => Err(AppError::not_found(format!("output {id}"))),
            }
        }
    }
}

/// held → queued (사용자 확인).
pub async fn release(pool: &PgPool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE outputs SET state = 'queued' WHERE id = $1 AND state = 'held'")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 루프 상태 (속도제한 창).
pub struct Outbox {
    limiter: Mutex<RateLimiter>,
    started: Instant,
}

impl Default for Outbox {
    fn default() -> Self {
        Self::new()
    }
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
        if !cfg.outputs.enabled {
            return Ok(0);
        }
        let pool = ctx.app()?;
        let rows = sqlx::query_as::<_, OutputRow>(&format!(
            "SELECT {COLS} FROM outputs WHERE state = 'queued' ORDER BY created_at LIMIT $1"
        ))
        .bind(TICK_BATCH)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
        let dm_user = cfg.outputs.slack_dm_user.clone();
        let mut sent = 0;
        for row in rows {
            if let Err(why) = allow::check(&row.target, &row.kind, &row.payload, dm_user.as_deref())
            {
                set_state(pool, &row.id, "failed", Some(&why), None).await?;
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
            let claimed = sqlx::query("UPDATE outputs SET state = 'sending', attempts = attempts + 1 WHERE id = $1 AND state = 'queued'")
                .bind(&row.id)
                .execute(pool)
                .await
                .map_err(db_err)?
                .rows_affected();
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
                    let msg = tting_os_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS);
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
                        ctx.events.emit("notice", json!({"text": format!("외부 출력 실패: {msg}"), "level": "error", "route": "/settings/outputs"}));
                    }
                }
            }
        }
        if sent > 0 {
            ctx.events.emit("changed", json!({"scope": "outputs"}));
        }
        Ok(sent)
    }
}

enum Delivery {
    Sent(Value),
    Canceled(String),
}

fn missing(source: &str) -> AppError {
    AppError::invalid(format!("no {source} account token in the OS keychain")).keyed(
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
            let token = secrets::token(ctx, "slack", acct)
                .await
                .ok_or_else(|| missing("slack"))?;
            let me =
                dm_user.ok_or_else(|| AppError::invalid("outputs.slack_dm_user is not set"))?;
            Ok(Delivery::Sent(
                send::slack_self_dm(&token, me, &s("text")).await?,
            ))
        }
        kind => {
            let token = secrets::token(ctx, "linear", acct)
                .await
                .ok_or_else(|| missing("linear"))?;
            if kind == "linear_create" {
                let team = p
                    .get("team")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| ctx.config().outputs.linear_team.clone())
                    .ok_or_else(|| {
                        AppError::invalid("no Linear team (payload.team or outputs.linear_team)")
                    })?;
                return Ok(Delivery::Sent(send::linear_create(&token, &team, p).await?));
            }
            // 보내기 직전에 대상 이슈가 이미 닫혔는지 다시 본다.
            let issue = send::linear_issue(&token, &s("issue_id")).await?;
            if issue.is_closed() {
                return Ok(Delivery::Canceled(format!(
                    "{} 이(가) 이미 {} 상태",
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

async fn notify_canceled(ctx: &Ctx, pool: &PgPool, row: &OutputRow, why: &str) {
    let text = format!("[tting-os] 보내려던 {} 를 취소했습니다: {why}", row.kind);
    ctx.events.emit(
        "notice",
        json!({"text": text, "level": "warn", "route": "/settings/outputs"}),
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
        payload: json!({"text": text}),
        idempotency_key: format!("canceled-notice:{}", row.id),
        held: false,
    };
    if let Err(e) = enqueue(pool, &o).await {
        tracing::warn!(error = %e, "취소 알림 적재 실패");
    }
}

async fn set_state(
    pool: &PgPool,
    id: &str,
    state: &str,
    err: Option<&str>,
    result: Option<Value>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE outputs SET state = $2, last_error = COALESCE($3, last_error), result = COALESCE($4, result),
           sent_at = CASE WHEN $2 = 'sent' THEN now() ELSE sent_at END
         WHERE id = $1",
    )
    .bind(id)
    .bind(state)
    .bind(err)
    .bind(result)
    .execute(pool)
    .await
    .map_err(db_err)?;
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

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "outputs.list", |c, a: ListArgs| async move {
        let items = list(
            c.app()?,
            a.state.as_deref(),
            a.limit.unwrap_or(LIST_DEFAULT),
        )
        .await?;
        Ok(json!({"items": items, "enabled": c.config().outputs.enabled}))
    });
    r.handle(&ctx, "outputs.cancel", |c, a: IdArgs| async move {
        let row = cancel(c.app()?, &a.id).await?;
        c.events.emit("changed", json!({"scope": "outputs"}));
        Ok(row)
    });
    r.handle(&ctx, "outputs.release", |c, a: IdArgs| async move {
        release(c.app()?, &a.id).await?;
        Ok(json!({"ok": true}))
    });
    r
}

/// 앱 MCP(`/mcp`) 도구.
pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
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
            if let Err(why) = allow::check(
                target,
                &kind,
                &payload,
                c.config().outputs.slack_dm_user.as_deref(),
            ) {
                return Err(AppError::forbidden(why));
            }
            let task_id = str_arg(&a, "task")
                .map(tting_os_base::refs::parse_ref)
                .transpose()?;
            let key = format!(
                "mcp:{}",
                &sha256_hex(format!("{kind}|{payload}|{task_id:?}"))[..24]
            );
            let o = NewOutput {
                target: target.into(),
                kind: kind.clone(),
                task_id,
                run_id: tc.headers.get("x-tting-os-run").cloned(),
                account: None,
                payload,
                idempotency_key: key,
                held: a.get("hold").and_then(Value::as_bool).unwrap_or(false),
            };
            let id = enqueue(c.app()?, &o).await?;
            c.events.emit("changed", json!({"scope": "outputs"}));
            let enabled = c.config().outputs.enabled;
            let note = if enabled {
                "5초 안에 발송 대기열에서 나갑니다"
            } else {
                "outputs.enabled=false 라 보류됩니다"
            };
            Ok(ToolOutput::new(
                format!("{kind} 적재됨 ({id}) — {note}"),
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
            let items = list(c.app()?, str_arg(&a, "state"), list_limit(&a)).await?;
            let summary = format!("외부 출력 {}건", items.len());
            Ok(ToolOutput::new(summary, json!({"items": items})))
        },
    )?;
    Ok(())
}

/// 주기 루프 (outbox).
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let outbox = Arc::new(Outbox::new());
    tting_os_runtime::every("outputs.outbox", TICK_EVERY, move || {
        let ctx = ctx.clone();
        let ob = outbox.clone();
        async move { ob.tick(&ctx).await.map(|_| ()) }
    });
}
