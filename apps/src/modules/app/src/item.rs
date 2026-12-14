//! 할 일 상세 (`app.item` · `get_item`) — 레퍼런스·댓글·Run·Watch·병합 이력·결정.
//! runs·watches 표는 읽기만 한다 (주인은 runs·watch 크레이트).

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::time::today_kst;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::decide;
use crate::tasks::{self, ITEM_COLUMNS, Item};

pub(crate) const LIVE_STATES: [&str; 4] = ["queued", "planning", "working", "waiting"];

#[derive(Debug, Clone, Serialize, FromRow)]
pub(crate) struct RefRow {
    pub rel: String,
    pub r#ref: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub(crate) struct RunRow {
    pub id: String,
    pub state: String,
    pub role: Option<String>,
    pub kind: Option<String>,
    pub model: Option<String>,
    pub note: Option<String>,
    pub draft_title: Option<String>,
    pub summary: Option<String>,
    pub pr_url: Option<String>,
    pub ticket_ref: Option<String>,
    pub waiting_for: Option<String>,
    pub pending_result: bool,
    pub merged_from: Option<String>,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub(crate) struct MergeRow {
    pub merged_id: String,
    pub title: Option<String>,
    pub chat_turns: i32,
    pub runs: i32,
    pub state: String,
    pub summary: Option<String>,
    pub error: Option<String>,
    pub merged_at: DateTime<Utc>,
}

pub(crate) async fn runs_of(pool: &PgPool, task_id: &str) -> AppResult<Vec<RunRow>> {
    sqlx::query_as::<_, RunRow>(
        "SELECT id, state, role, kind, model, note, draft_title, summary, pr_url, ticket_ref, waiting_for,
                pending_result, merged_from, started_at, updated_at, finished_at
         FROM runs WHERE task_id = $1 ORDER BY started_at DESC LIMIT 200",
    )
    .bind(task_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 할 일에 달린 댓글·메모 (`meta.task_id`).
pub(crate) async fn comments_of(pool: &PgPool, task_id: &str) -> AppResult<Vec<Item>> {
    sqlx::query_as::<_, Item>(&format!(
        "SELECT {ITEM_COLUMNS} FROM items
         WHERE kind IN ('comment','note') AND meta->>'task_id' = $1 AND invalid_at IS NULL
         ORDER BY created_at, seq LIMIT 500"
    ))
    .bind(task_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

async fn watch_of(pool: &PgPool, task_id: &str) -> AppResult<Value> {
    let w: Option<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object(
            'id', w.id, 'state', w.state, 'schedule', w.schedule, 'auto', w.auto,
            'next_due', w.next_due, 'last_checked', w.last_checked, 'last_changed', w.last_changed, 'last_error', w.last_error,
            'refs', COALESCE((SELECT jsonb_agg(jsonb_build_object('url', r.url, 'kind', r.kind, 'enabled', r.enabled, 'failures', r.failures) ORDER BY r.url)
                              FROM watch_refs r WHERE r.watch_id = w.id), '[]'::jsonb))
         FROM watches w WHERE w.task_id = $1 AND w.state <> 'delete'",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    Ok(w.map(|r| r.0).unwrap_or(Value::Null))
}

/// `{ item, refs, comments, live_runs, runs, watch, merged_from, decision }`
pub(crate) async fn detail(pool: &PgPool, id: &str) -> AppResult<Value> {
    let item = tasks::get(pool, id).await?;
    let refs = sqlx::query_as::<_, RefRow>(
        "SELECT rel, ref, url, title, created_at FROM external_ref WHERE item_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let comments: Vec<Value> = comments_of(pool, id)
        .await?
        .iter()
        .map(Item::to_json)
        .collect();
    let runs = runs_of(pool, id).await?;
    let live: Vec<&RunRow> = runs
        .iter()
        .filter(|r| LIVE_STATES.contains(&r.state.as_str()))
        .collect();
    let merged = sqlx::query_as::<_, MergeRow>(
        "SELECT merged_id, title, chat_turns, runs, state, summary, error, merged_at FROM task_merges WHERE keep_id = $1 ORDER BY merged_at",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let decision = decide::get(pool, id).await?.map(|d| {
        let eff = decide::effective(&d, decide::basis_of(&item).as_deref(), today_kst());
        json!({"action": d.action, "until": d.until, "reason": d.reason, "decided_at": d.decided_at, "effective": eff})
    });
    let card = crate::board::card(&item, None);
    Ok(json!({
        "item": card,
        "refs": refs,
        "comments": comments,
        "live_runs": live,
        "runs": runs,
        "watch": watch_of(pool, id).await?,
        "merged_from": merged,
        "decision": decision,
    }))
}
