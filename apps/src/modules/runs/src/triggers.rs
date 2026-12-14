//! 자동 트리거: 내가 리뷰 요청·담당 지정을 받으면 Run 을 2분 뒤로 맡긴다.
//!
//! memory 서버의 읽기 전용 MCP(`list_activities target=me after=<seq>`)를 1분마다 읽고, 커서는 app DB
//! `trigger_cursors` 에 둔다. 살아 있는 Run 이 있거나 할 일이 끝났으면 건너뛴다(`skipped`).
//! 설정 `runs.auto_triggers: true` 일 때만 (기본 꺼짐).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_app::tasks::{self, NewTask};
use tting_os_base::text::clip;
use tting_os_base::{AppResult, refs::to_ref};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_mcp::McpClient;
use tting_os_mcp::str_arg;
use tting_os_runtime::Ctx;
use tting_os_server_kit::NoticeLevel;
use tting_os_skills::slots;

use crate::model::{self, NewRun};
use crate::service::service;

const FEED: &str = "activities";
/// 트리거 Run 시작 지연 (사용자가 끌 시간).
const START_DELAY_MINUTES: i64 = 2;
/// 처음 읽을 때(커서 없음)는 이보다 오래된 활동은 건너뛴다.
const FIRST_WINDOW_HOURS: i64 = 24;
const PAGE: i64 = 100;
const FEED_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_PAGES: usize = 20;

/// `runs.auto_triggers` (기본 false).
fn enabled(ctx: &Ctx) -> bool {
    ctx.config()
        .extra
        .get("runs")
        .and_then(|r| r.get("auto_triggers"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// memory 활동 피드 (시험은 가짜).
#[async_trait]
pub trait Feed: Send + Sync {
    /// `after` 다음 활동들 (seq 오름차순) 과 다음 커서.
    async fn activities(&self, after: i64, limit: i64) -> AppResult<(Vec<Value>, i64)>;
}

/// memory 서버 `/mcp` 의 `list_activities` (읽기 전용).
pub struct HttpFeed(McpClient);

impl HttpFeed {
    pub fn new(ctx: &Ctx) -> Self {
        Self(McpClient::new(
            &ctx.config().ports.memory_url(),
            FEED_TIMEOUT,
        ))
    }
}

#[async_trait]
impl Feed for HttpFeed {
    async fn activities(&self, after: i64, limit: i64) -> AppResult<(Vec<Value>, i64)> {
        let data = self
            .0
            .call_tool(
                "list_activities",
                json!({"target": "me", "after": after, "limit": limit}),
            )
            .await?;
        let items = data["items"].as_array().cloned().unwrap_or_default();
        let next = data["next"].as_i64().unwrap_or(after);
        Ok((items, next))
    }
}

#[derive(Debug, Default, Serialize)]
pub struct TickReport {
    pub read: usize,
    pub queued: Vec<String>,
    pub skipped: usize,
}

pub async fn get_cursor(pool: &PgPool) -> AppResult<Option<i64>> {
    let r: Option<(String,)> = sqlx::query_as("SELECT cursor FROM trigger_cursors WHERE feed = $1")
        .bind(FEED)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    Ok(r.and_then(|(c,)| c.parse().ok()))
}

async fn set_cursor(pool: &PgPool, seq: i64) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO trigger_cursors (feed, cursor) VALUES ($1, $2)
         ON CONFLICT (feed) DO UPDATE SET cursor = EXCLUDED.cursor, updated_at = now()",
    )
    .bind(FEED)
    .bind(seq.to_string())
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

async fn record(
    pool: &PgPool,
    task_id: &str,
    kind: &str,
    outcome: &str,
    reason: Option<&str>,
    run_id: Option<&str>,
    source_ref: &str,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO run_triggers (task_id, kind, outcome, reason, run_id, source_ref) VALUES ($1,$2,$3,$4,$5,$6)
         ON CONFLICT (task_id) DO UPDATE SET kind = EXCLUDED.kind, outcome = EXCLUDED.outcome, reason = EXCLUDED.reason,
           run_id = EXCLUDED.run_id, source_ref = EXCLUDED.source_ref, created_at = now()",
    )
    .bind(task_id)
    .bind(kind)
    .bind(outcome)
    .bind(reason)
    .bind(run_id)
    .bind(source_ref)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

fn kind_of(verb: &str) -> Option<&'static str> {
    match verb {
        "review_requested" => Some("review"),
        "assigned" => Some("assigned"),
        _ => None,
    }
}

/// 1분마다: 새 활동을 읽어 트리거를 건다.
pub async fn tick(ctx: &Arc<Ctx>, feed: &dyn Feed, now: DateTime<Utc>) -> AppResult<TickReport> {
    let mut rep = TickReport::default();
    if !enabled(ctx) {
        return Ok(rep);
    }
    let pool = ctx.app()?.clone();
    let cursor = get_cursor(&pool).await?;
    let first = cursor.is_none();
    let mut after = cursor.unwrap_or(0);
    for _ in 0..MAX_PAGES {
        let (rows, next) = feed.activities(after, PAGE).await?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            rep.read += 1;
            match on_activity(ctx, &pool, row, first, now).await {
                Ok(Some(run)) => rep.queued.push(run),
                Ok(None) => rep.skipped += 1,
                Err(e) => {
                    tracing::warn!(error = %e, activity = ?row.get("id"), "handle trigger activity failed");
                    rep.skipped += 1;
                }
            }
        }
        after = next.max(after);
        set_cursor(&pool, after).await?;
        if (rows.len() as i64) < PAGE {
            break;
        }
    }
    if first {
        set_cursor(&pool, after).await?;
    }
    Ok(rep)
}

/// 활동 하나. 띄운 Run id (없으면 None).
async fn on_activity(
    ctx: &Arc<Ctx>,
    pool: &PgPool,
    row: &Value,
    first: bool,
    now: DateTime<Utc>,
) -> AppResult<Option<String>> {
    let Some(kind) = str_arg(row, "verb").and_then(kind_of) else {
        return Ok(None);
    };
    let at = str_arg(row, "occurred_at")
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc));
    if first && at.is_some_and(|t| now - t > chrono::Duration::hours(FIRST_WINDOW_HOURS)) {
        return Ok(None);
    }
    let (Some(source), Some(source_id)) = (
        str_arg(row, "object_source"),
        str_arg(row, "object_source_id"),
    ) else {
        return Ok(None);
    };
    let source_ref = format!(
        "memory:{}/{}",
        str_arg(row, "object_kind").unwrap_or("issue"),
        str_arg(row, "object_id").unwrap_or(source_id)
    );
    let found: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM items WHERE source = $1 AND source_id = $2 AND kind = 'task'",
    )
    .bind(source)
    .bind(source_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    let task_id = match found {
        Some((id,)) => id,
        None => {
            let (tomb,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM task_tombstones WHERE source = $1 AND source_id = $2)",
            )
            .bind(source)
            .bind(source_id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
            if tomb {
                return Ok(None);
            }
            if matches!(
                str_arg(row, "object_status"),
                Some("closed" | "merged" | "done" | "canceled")
            ) {
                return Ok(None);
            }
            let title = str_arg(row, "object_title").unwrap_or(source_id);
            tasks::create(
                pool,
                NewTask {
                    title: clip(title, 200),
                    source: Some(source.into()),
                    source_id: Some(source_id.into()),
                    url: str_arg(row, "object_url").map(String::from),
                    tags: vec![format!("trigger:{kind}")],
                    meta: Some(json!({
                        "source_ref": source_ref,
                        "text": str_arg(row, "object_body").map(tting_os_scrub::scrub),
                        "trigger": kind,
                    })),
                    ..Default::default()
                },
            )
            .await?
            .id
        }
    };
    let task = tasks::get(pool, &task_id).await?;
    if !task.is_open() {
        record(
            pool,
            &task_id,
            kind,
            "skipped",
            Some("끝난 할 일"),
            None,
            &source_ref,
        )
        .await?;
        return Ok(None);
    }
    let live = model::list(
        pool,
        &model::ListFilter {
            task: Some(task_id.clone()),
            state: Some("live".into()),
            limit: Some(1),
        },
    )
    .await?;
    if let Some(r) = live.first() {
        record(
            pool,
            &task_id,
            kind,
            "skipped",
            Some("살아 있는 Run 있음"),
            Some(&r.id),
            &source_ref,
        )
        .await?;
        return Ok(None);
    }
    let note = ctx.skills.get().render(
        "delegated-runs/run-trigger-note",
        kind,
        &slots! {
            "title" => task.title.clone().unwrap_or_default(),
            "url" => task.url.clone(),
            "ref" => to_ref(&task_id),
        },
    )?;
    match service(ctx)
        .request(NewRun {
            task_id: task_id.clone(),
            note,
            origin: "trigger".into(),
            start_after: Some(Utc::now() + chrono::Duration::minutes(START_DELAY_MINUTES)),
            ..Default::default()
        })
        .await
    {
        Ok(run) => {
            record(
                pool,
                &task_id,
                kind,
                "queued",
                None,
                Some(&run.id),
                &source_ref,
            )
            .await?;
            ctx.events.notice(
                NoticeLevel::Info,
                "server.notice.trigger_queued",
                json!({"title": task.title.as_deref().unwrap_or(""), "minutes": START_DELAY_MINUTES}),
                Some(json!({"screen": "rooms", "task": to_ref(&task_id)})),
            );
            Ok(Some(run.id))
        }
        Err(e) => {
            record(
                pool,
                &task_id,
                kind,
                "skipped",
                Some(&e.to_string()),
                None,
                &source_ref,
            )
            .await?;
            Ok(None)
        }
    }
}
