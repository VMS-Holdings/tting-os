//! 자동 트리거: 내가 리뷰 요청·담당 지정을 받으면 Run 을 2분 뒤로 맡긴다.
//!
//! 읽기 전용 Memory MCP(`list_activities target=me after=<seq>`)를 1분마다 읽고, 커서는 app DB
//! `trigger_cursors` 에 둔다. 살아 있는 Run 이 있거나 할 일이 끝났으면 건너뛴다(`skipped`).
//! 설정 `runs.auto_triggers: true` 일 때만 (기본 꺼짐).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, NewTask};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppResult, refs::to_ref};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Ms, Store, exec, scalar};
use tting_task_manager_mcp::McpClient;
use tting_task_manager_mcp::str_arg;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_skills::slots;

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

/// memory 활동 피드 (시험은 가짜).
#[async_trait]
pub trait Feed: Send + Sync {
    /// `after` 다음 활동들 (seq 오름차순) 과 다음 커서.
    async fn activities(&self, after: i64, limit: i64) -> AppResult<(Vec<Value>, i64)>;
}

/// 읽기 전용 Memory MCP 의 `list_activities`.
pub struct HttpFeed(McpClient);

impl HttpFeed {
    pub fn new(ctx: &Ctx) -> Self {
        Self(McpClient::at(
            &ctx.config().ports.memory_mcp_url(),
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

pub async fn get_cursor(db: &Store) -> AppResult<Option<i64>> {
    let r: Option<String> = db
        .read(|c| {
            tting_task_manager_db::first(
                c,
                "SELECT cursor FROM trigger_cursors WHERE feed = ?1",
                [FEED],
                |r| r.get(0),
            )
        })
        .await?;
    Ok(r.and_then(|c| c.parse().ok()))
}

async fn set_cursor(db: &Store, seq: i64) -> AppResult<()> {
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO trigger_cursors (feed, cursor, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (feed) DO UPDATE SET cursor = excluded.cursor, updated_at = excluded.updated_at",
            params![FEED, seq.to_string(), Ms::now()],
        )
    })
    .await?;
    Ok(())
}

struct Record<'a> {
    task_id: &'a str,
    kind: &'a str,
    outcome: &'a str,
    reason: Option<&'a str>,
    run_id: Option<&'a str>,
    source_ref: &'a str,
}

async fn record(db: &Store, r: Record<'_>) -> AppResult<()> {
    let args = (
        r.task_id.to_owned(),
        r.kind.to_owned(),
        r.outcome.to_owned(),
        r.reason.map(str::to_owned),
        r.run_id.map(str::to_owned),
        r.source_ref.to_owned(),
        Ms::now(),
    );
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO run_triggers (task_id, kind, outcome, reason, run_id, source_ref, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT (task_id) DO UPDATE SET kind = excluded.kind, outcome = excluded.outcome, reason = excluded.reason,
               run_id = excluded.run_id, source_ref = excluded.source_ref, created_at = excluded.created_at",
            args,
        )
    })
    .await?;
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
    if !ctx.config().runs.auto_triggers {
        return Ok(rep);
    }
    let pool = ctx.app_sqlite()?.clone();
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
    pool: &Store,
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
    let key = (source.to_owned(), source_id.to_owned());
    let (found, tomb): (Option<String>, bool) = pool
        .read(move |c| {
            let found = tting_task_manager_db::first(
                c,
                "SELECT id FROM items WHERE source = ?1 AND source_id = ?2 AND kind = 'task' AND invalid_at IS NULL",
                [&key.0, &key.1],
                |r| r.get(0),
            )?;
            let tomb = scalar(
                c,
                "SELECT EXISTS (SELECT 1 FROM task_tombstones WHERE source = ?1 AND source_id = ?2)",
                [&key.0, &key.1],
            )?;
            Ok((found, tomb))
        })
        .await?;
    let task_id = match found {
        Some(id) => id,
        None => {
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
                    workspace: Some(ctx.config().default_workspace().to_string()),
                    tags: vec![format!("trigger:{kind}")],
                    meta: Some(json!({
                        "source_ref": source_ref,
                        "text": str_arg(row, "object_body").map(tting_task_manager_scrub::scrub),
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
            Record {
                task_id: &task_id,
                kind,
                outcome: "skipped",
                reason: Some("끝난 할 일"),
                run_id: None,
                source_ref: &source_ref,
            },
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
            Record {
                task_id: &task_id,
                kind,
                outcome: "skipped",
                reason: Some("살아 있는 Run 있음"),
                run_id: Some(&r.id),
                source_ref: &source_ref,
            },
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
                Record {
                    task_id: &task_id,
                    kind,
                    outcome: "queued",
                    reason: None,
                    run_id: Some(&run.id),
                    source_ref: &source_ref,
                },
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
                Record {
                    task_id: &task_id,
                    kind,
                    outcome: "skipped",
                    reason: Some(&e.to_string()),
                    run_id: None,
                    source_ref: &source_ref,
                },
            )
            .await?;
            Ok(None)
        }
    }
}
