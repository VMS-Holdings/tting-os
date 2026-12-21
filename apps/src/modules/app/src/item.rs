//! 할 일 상세 (`app.item` · `get_item`) — 레퍼런스·댓글·Run·Watch·병합 이력·결정.
//! runs·watches 표는 읽기만 한다 (주인은 runs·watch 크레이트).

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::time::today_kst;
use tting_task_manager_db::rusqlite::{Connection, Row};
use tting_task_manager_db::{RowExt, all, first};
use tting_task_manager_runtime::Ctx;

use crate::decide;
use crate::tasks::{self, ITEM_COLUMNS, Item};

pub(crate) const LIVE_STATES: [&str; 4] = ["queued", "planning", "working", "waiting"];

#[derive(Debug, Clone, Serialize)]
pub(crate) struct RefRow {
    pub rel: String,
    pub r#ref: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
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

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MergeRow {
    pub merged_id: String,
    pub title: Option<String>,
    pub chat_turns: i64,
    pub runs: i64,
    pub state: String,
    pub summary: Option<String>,
    pub error: Option<String>,
    pub merged_at: DateTime<Utc>,
}

impl RefRow {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            rel: r.get("rel")?,
            r#ref: r.get("ref")?,
            url: r.get("url")?,
            title: r.get("title")?,
            created_at: r.time("created_at")?,
        })
    }
}

impl RunRow {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            state: r.get("state")?,
            role: r.get("role")?,
            kind: r.get("kind")?,
            model: r.get("model")?,
            note: r.get("note")?,
            draft_title: r.get("draft_title")?,
            summary: r.get("summary")?,
            pr_url: r.get("pr_url")?,
            ticket_ref: r.get("ticket_ref")?,
            waiting_for: r.get("waiting_for")?,
            pending_result: r.get("pending_result")?,
            merged_from: r.get("merged_from")?,
            started_at: r.time("started_at")?,
            updated_at: r.time("updated_at")?,
            finished_at: r.time_opt("finished_at")?,
        })
    }
}

impl MergeRow {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            merged_id: r.get("merged_id")?,
            title: r.get("title")?,
            chat_turns: r.get("chat_turns")?,
            runs: r.get("runs")?,
            state: r.get("state")?,
            summary: r.get("summary")?,
            error: r.get("error")?,
            merged_at: r.time("merged_at")?,
        })
    }
}

pub(crate) fn runs_of(c: &Connection, task_id: &str) -> AppResult<Vec<RunRow>> {
    all(
        c,
        "SELECT id, state, role, kind, model, note, draft_title, summary, pr_url, ticket_ref, waiting_for,
                pending_result, merged_from, started_at, updated_at, finished_at
         FROM runs WHERE task_id = ?1 AND deleted_at IS NULL ORDER BY started_at DESC LIMIT 200",
        [task_id],
        RunRow::from_row,
    )
}

/// 할 일에 달린 댓글·메모 (`meta.task_id`).
pub(crate) fn comments_of(c: &Connection, task_id: &str) -> AppResult<Vec<Item>> {
    all(
        c,
        &format!(
            "SELECT {ITEM_COLUMNS} FROM items
             WHERE kind IN ('comment','note') AND meta ->> 'task_id' = ?1 AND invalid_at IS NULL
             ORDER BY created_at, seq LIMIT 500"
        ),
        [task_id],
        Item::from_row,
    )
}

#[derive(Serialize)]
struct WatchRef {
    url: String,
    kind: String,
    enabled: bool,
    failures: i64,
}

#[derive(Serialize)]
struct Watch {
    id: String,
    state: String,
    schedule: String,
    auto: bool,
    next_due: Option<DateTime<Utc>>,
    last_checked: Option<DateTime<Utc>>,
    last_changed: Option<DateTime<Utc>>,
    last_error: Option<String>,
    refs: Vec<WatchRef>,
}

fn watch_of(c: &Connection, task_id: &str) -> AppResult<Value> {
    let w = first(
        c,
        "SELECT id, state, schedule, auto, next_due, last_checked, last_changed, last_error
         FROM watches WHERE task_id = ?1 AND state <> 'delete'",
        [task_id],
        |r| {
            Ok(Watch {
                id: r.get("id")?,
                state: r.get("state")?,
                schedule: r.get("schedule")?,
                auto: r.get("auto")?,
                next_due: r.time_opt("next_due")?,
                last_checked: r.time_opt("last_checked")?,
                last_changed: r.time_opt("last_changed")?,
                last_error: r.get("last_error")?,
                refs: Vec::new(),
            })
        },
    )?;
    let Some(mut w) = w else {
        return Ok(Value::Null);
    };
    w.refs = all(
        c,
        "SELECT url, kind, enabled, failures FROM watch_refs WHERE watch_id = ?1 ORDER BY url",
        [&w.id],
        |r| {
            Ok(WatchRef {
                url: r.get(0)?,
                kind: r.get(1)?,
                enabled: r.get(2)?,
                failures: r.get(3)?,
            })
        },
    )?;
    Ok(json!(w))
}

/// `{ item, refs, comments, live_runs, runs, watch, merged_from, decision, activity, origin }`
pub(crate) async fn detail(ctx: &Ctx, id: &str) -> AppResult<Value> {
    let id = id.to_owned();
    let mut d = ctx.app_sqlite()?.read(move |c| detail_in(c, &id)).await?;
    crate::activity::name_actors(ctx, &mut d["activity"]);
    let item_ref = d["item"]["ref"].as_str().unwrap_or_default().to_string();
    d["origin"] = crate::to_task::origin_of(ctx, &item_ref, &d["item"]["meta"]).await;
    Ok(d)
}

fn detail_in(c: &Connection, id: &str) -> AppResult<Value> {
    let item = tasks::get_in(c, id)?;
    let refs = all(
        c,
        "SELECT rel, ref, url, title, created_at FROM external_ref WHERE item_id = ?1 ORDER BY created_at",
        [id],
        RefRow::from_row,
    )?;
    let comments: Vec<Value> = comments_of(c, id)?.iter().map(Item::to_json).collect();
    let runs = runs_of(c, id)?;
    let live: Vec<&RunRow> = runs
        .iter()
        .filter(|r| LIVE_STATES.contains(&r.state.as_str()))
        .collect();
    let merged = all(
        c,
        "SELECT merged_id, title, chat_turns, runs, state, summary, error, merged_at FROM task_merges WHERE keep_id = ?1 ORDER BY merged_at",
        [id],
        MergeRow::from_row,
    )?;
    let decision = decide::get(c, id)?.map(|d| {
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
        "watch": watch_of(c, id)?,
        "merged_from": merged,
        "decision": decision,
        "activity": crate::activity::list_in(c, id)?,
    }))
}
