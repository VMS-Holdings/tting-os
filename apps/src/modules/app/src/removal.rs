//! 할 일 지우기와 되살리기. 그 할 일의 대화 · 맡긴 일 · Run 에 같은 시각의 지움 표시를 하고, 그 시각이 같은 것만 되살린다.
//! `runs` 는 runs 크레이트의 표지만, 할 일과 한 트랜잭션에서 지워야 해서 지움 표시는 여기서 적는다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_chat::{engine, store as chats};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, Op, Store, all, exec, first, outbox, scalar};
use tting_task_manager_runtime::Ctx;

use crate::tasks::{self, Item};

const LIVE: &str = "('queued','planning','working','waiting')";
/// 지우면서 떼어 둔, 일반 대화에서 시작한 대화 (`items.meta`).
const LEFT_CHATS: &str = "left_chats";

pub const DELETED: &str = "deleted";
pub const RESTORED: &str = "restored";

/// 앞서 지운 것과 겹치지 않는 지움 시각.
pub fn stamp_in(c: &Connection) -> AppResult<Ms> {
    let last: Option<i64> = scalar(
        c,
        "SELECT max(at) FROM (SELECT max(deleted_at) AS at FROM runs UNION ALL SELECT max(deleted_at) FROM chat_sessions)",
        [],
    )?;
    let now = Ms::now();
    let next = last.and_then(|l| chrono::DateTime::from_timestamp_millis(l + 1));
    Ok(next.filter(|n| *n > now.0).map_or(now, Ms))
}

/// Run 하나에 지움 표시를 한다. 도는 중이었으면 중단으로 바뀐다. `keep_ask` 면 되살릴 때 결과를 다시 묻는다.
pub fn delete_run_in(tx: &Transaction<'_>, id: &str, at: Ms, keep_ask: bool) -> AppResult<()> {
    exec(
        tx,
        &format!(
            "UPDATE runs SET deleted_at = ?2, updated_at = ?2, waiting_for = NULL,
               finished_at = CASE WHEN state IN {LIVE} THEN ?2 ELSE finished_at END,
               state = CASE WHEN state IN {LIVE} THEN 'stopped' ELSE state END,
               pending_result = pending_result OR ?3
             WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![id, at, keep_ask],
    )?;
    outbox(tx, "runs", id, Op::Delete)
}

pub fn restore_run_in(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    exec(tx, "UPDATE runs SET deleted_at = NULL WHERE id = ?1", [id])?;
    outbox(tx, "runs", id, Op::Upsert)
}

/// 할 일의 대화와 Run 의 세션. 맡긴 일은 그 아래에서 따라온다.
fn rooms(c: &Connection, task: &str) -> AppResult<Vec<String>> {
    all(
        c,
        "SELECT id FROM chat_sessions WHERE task_id = ?1 AND from_free = 0 AND kind <> 'terminal'
         UNION SELECT session_id FROM runs WHERE task_id = ?1 AND session_id IS NOT NULL",
        [task],
        |r| r.get(0),
    )
}

pub(crate) fn delete_task(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    let at = stamp_in(tx)?;
    // 도는 Run 을 멈추면 할 일은 그 Run 들을 시작하기 전으로 돌아간다
    let before: Option<String> = first(
        tx,
        &format!(
            "SELECT prev_status FROM runs WHERE task_id = ?1 AND deleted_at IS NULL AND state IN {LIVE}
               AND prev_status NOT IN ('done','canceled') ORDER BY started_at LIMIT 1"
        ),
        [id],
        |r| r.get(0),
    )?;
    if let Some(s) = before.filter(|s| tasks::check_status(s).is_ok())
        && tasks::get_in(tx, id)?.is_open()
    {
        tasks::set_status_in(tx, id, &s)?;
    }
    for root in rooms(tx, id)? {
        chats::soft_delete_in(tx, &root, at)?;
    }
    let left: Vec<String> = all(
        tx,
        "UPDATE chat_sessions SET task_id = NULL WHERE task_id = ?1 AND (from_free = 1 OR kind = 'terminal') AND deleted_at IS NULL RETURNING id",
        [id],
        |r| r.get(0),
    )?;
    if !left.is_empty() {
        tasks::set_meta_in(tx, id, LEFT_CHATS, Some(&json!(left)))?;
    }
    let runs: Vec<String> = all(
        tx,
        "SELECT id FROM runs WHERE task_id = ?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )?;
    for run in runs {
        delete_run_in(tx, &run, at, false)?;
    }
    exec(
        tx,
        "UPDATE items SET invalid_at = ?2, updated_at = ?2, meta = json_set(meta, '$.deleted', json('true')) WHERE id = ?1",
        params![id, at],
    )?;
    tasks::removed(tx, id)
}

/// 지운 할 일이면 그때 함께 지운 대화 · Run 까지 되살린다. 지운 할 일이 아니면 `None`.
pub(crate) fn restore_in(tx: &Transaction<'_>, id: &str) -> AppResult<Option<Item>> {
    let gone: Option<(Ms, Option<Json<Vec<String>>>)> = first(
        tx,
        "SELECT invalid_at, meta -> ?2 FROM items WHERE id = ?1 AND kind = 'task' AND meta ->> '$.deleted' = 1 AND invalid_at IS NOT NULL",
        params![id, LEFT_CHATS],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let Some((at, left)) = gone else {
        return Ok(None);
    };
    exec(
        tx,
        "UPDATE items SET invalid_at = NULL, updated_at = ?2, meta = json_remove(meta, '$.deleted', '$.' || ?3) WHERE id = ?1",
        params![id, Ms::now(), LEFT_CHATS],
    )?;
    exec(
        tx,
        "DELETE FROM task_tombstones WHERE reason = 'deleted' AND (source, source_id) IN (
           SELECT source, source_id FROM items WHERE id = ?1
           UNION ALL SELECT meta ->> '$.task_mcp.linked[0]', meta ->> '$.task_mcp.linked[1]' FROM items WHERE id = ?1)",
        [id],
    )?;
    for root in rooms(tx, id)? {
        chats::restore_in(tx, &root, at)?;
    }
    exec(
        tx,
        "UPDATE chat_sessions SET task_id = ?1 WHERE task_id IS NULL AND id IN (SELECT value FROM json_each(?2))",
        params![id, Json(left.map_or_else(Vec::new, |l| l.0))],
    )?;
    let runs: Vec<String> = all(
        tx,
        "SELECT id FROM runs WHERE task_id = ?1 AND deleted_at = ?2",
        params![id, at],
        |r| r.get(0),
    )?;
    for run in runs {
        restore_run_in(tx, &run)?;
    }
    tasks::touched(tx, id)?;
    tasks::get_in(tx, id).map(Some)
}

pub async fn restore(db: &Store, id: &str) -> AppResult<Option<Item>> {
    let id = id.to_owned();
    db.write(move |tx| restore_in(tx, &id)).await
}

pub fn emit_run(ctx: &Ctx, run: &str, task: &str, state: &str) {
    let ev = json!({"run": run, "task": to_ref(task), "state": state});
    ctx.events.emit("run", ev);
}

/// 지우거나 되살린 뒤: 지운 대화의 프로세스를 멈추고, 화면과 runs 크레이트에 알린다.
pub async fn after(ctx: &Arc<Ctx>, task: &str) -> AppResult<()> {
    engine(ctx).stop_deleted().await?;
    let id = task.to_owned();
    let (gone, runs) = ctx
        .app_sqlite()?
        .read(move |c| {
            let gone: bool = scalar(
                c,
                "SELECT EXISTS (SELECT 1 FROM items WHERE id = ?1 AND invalid_at IS NOT NULL)",
                [&id],
            )?;
            let runs: Vec<String> = all(
                c,
                "SELECT id FROM runs WHERE task_id = ?1 AND (deleted_at IS NOT NULL) = ?2",
                params![id, gone],
                |r| r.get(0),
            )?;
            Ok((gone, runs))
        })
        .await?;
    for run in &runs {
        emit_run(ctx, run, task, if gone { DELETED } else { RESTORED });
    }
    for scope in ["tasks", "chat", "runs", "outputs", "notices"] {
        ctx.events.changed(scope);
    }
    Ok(())
}

pub fn asks_about(task: &Item, run: &str) -> bool {
    task.meta.pointer("/finish_ask/run").and_then(Value::as_str) == Some(run)
}
