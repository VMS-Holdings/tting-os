//! 할 일 방의 칸 배치 (`task_layouts`). 화면이 준 그대로 둔다.

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, layout};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, exec, first, scalar};

pub(crate) fn read(c: &Connection, task: &str) -> AppResult<Option<Value>> {
    first(
        c,
        "SELECT layout FROM task_layouts WHERE task_id = ?1",
        [task],
        |r| r.json("layout"),
    )
}

/// `replace` 가 아니면 이미 있는 배치를 둔다.
pub(crate) fn put(
    tx: &Transaction<'_>,
    task: &str,
    value: &Value,
    replace: bool,
) -> AppResult<()> {
    layout::check(value)?;
    exec(
        tx,
        "INSERT INTO task_layouts (task_id, layout, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (task_id) DO UPDATE SET layout = excluded.layout, updated_at = excluded.updated_at WHERE ?4",
        params![task, Json(value), Ms::now(), replace],
    )?;
    Ok(())
}

pub(crate) async fn get(db: &Store, task: String) -> AppResult<Option<Value>> {
    db.read(move |c| read(c, &task)).await
}

/// `value` 가 없으면 처음 모양으로 돌아간 것이라 지운다.
pub(crate) async fn set(db: &Store, task: String, value: Option<Value>) -> AppResult<()> {
    db.write(move |tx| {
        let Some(v) = value else {
            exec(tx, "DELETE FROM task_layouts WHERE task_id = ?1", [&task])?;
            return Ok(());
        };
        let known: bool = scalar(
            tx,
            "SELECT EXISTS (SELECT 1 FROM items WHERE id = ?1)",
            [&task],
        )?;
        if !known {
            return Err(AppError::not_found(format!("task {task}")));
        }
        put(tx, &task, &v, true)
    })
    .await
}
