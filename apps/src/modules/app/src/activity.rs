//! 할 일 활동 기록 (`item_activity`): 무엇을 · 누가(앱 화면 · 에이전트 · 플러그인 · 연결) · 어느 경로로 바꿨나.

use serde::Serialize;
use serde_json::Value;
use tting_task_manager_base::AppResult;
pub(crate) use tting_task_manager_base::via::{Via, Who};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec};
use tting_task_manager_runtime::Ctx;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Entry {
    pub action: String,
    pub actor: String,
    pub actor_name: Option<String>,
    pub origin: Option<String>,
    pub detail: Value,
    pub at: chrono::DateTime<chrono::Utc>,
}

pub(crate) async fn record(
    db: &Store,
    item_id: &str,
    action: &'static str,
    who: &Who,
    detail: Value,
) -> AppResult<()> {
    let (id, who) = (item_id.to_owned(), who.clone());
    db.write(move |tx| record_in(tx, &id, action, &who, detail))
        .await
}

pub fn record_in(
    tx: &Transaction<'_>,
    item_id: &str,
    action: &'static str,
    who: &Who,
    detail: Value,
) -> AppResult<()> {
    exec(
        tx,
        "INSERT INTO item_activity (item_id, action, actor, origin, detail, at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            item_id,
            action,
            who.actor,
            who.origin,
            Json(detail),
            Ms::now()
        ],
    )?;
    Ok(())
}

/// 새것부터.
pub(crate) fn list_in(c: &Connection, item_id: &str) -> AppResult<Vec<Entry>> {
    all(
        c,
        "SELECT action, actor, origin, detail, at FROM item_activity WHERE item_id = ?1 ORDER BY seq DESC LIMIT 200",
        [item_id],
        |r| {
            Ok(Entry {
                action: r.get("action")?,
                actor: r.get("actor")?,
                actor_name: None,
                origin: r.get("origin")?,
                detail: r.json("detail")?,
                at: r.time("at")?,
            })
        },
    )
}

pub(crate) fn name_actors(ctx: &Ctx, items: &mut Value) {
    for e in items.as_array_mut().into_iter().flatten() {
        let name = e["actor"].as_str().and_then(|a| ctx.actor_name(a));
        e["actor_name"] = name.map_or(Value::Null, Value::String);
    }
}
