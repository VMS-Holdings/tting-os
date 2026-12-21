//! 일반 대화를 묶는 주제 (`chat_topics`). 패인 배치는 화면이 준 그대로 둔다.

use serde::Serialize;
use serde_json::Value;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first};

const TITLE_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Topic {
    pub id: String,
    pub workspace: Option<String>,
    pub title: String,
    pub layout: Option<Value>,
}

const COLS: &str = "id, workspace, title, layout";

fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Topic> {
    Ok(Topic {
        id: r.get("id")?,
        workspace: r.get("workspace")?,
        title: r.get("title")?,
        layout: r.json_opt("layout")?,
    })
}

fn missing(id: &str) -> AppError {
    AppError::not_found(format!("topic {id}"))
}

pub(crate) fn get(c: &Connection, id: &str) -> AppResult<Option<Topic>> {
    first(
        c,
        &format!("SELECT {COLS} FROM chat_topics WHERE id = ?1"),
        [id],
        from_row,
    )
}

/// 이름이 같은 주제. 없으면 만든다. 배치가 아직 없으면 `layout` 을 넣는다.
pub(crate) fn named(
    tx: &Transaction<'_>,
    title: &str,
    workspace: Option<&str>,
    layout: Option<&Value>,
) -> AppResult<String> {
    let id = find_or_create(tx, title, workspace)?;
    if let Some(v) = layout {
        tting_task_manager_base::layout::check(v)?;
        exec(
            tx,
            "UPDATE chat_topics SET layout = ?2 WHERE id = ?1 AND layout IS NULL",
            params![id, Json(v)],
        )?;
    }
    Ok(id)
}

fn find_or_create(
    tx: &Transaction<'_>,
    title: &str,
    workspace: Option<&str>,
) -> AppResult<String> {
    let title = clip(title, TITLE_CHARS);
    let have = first(
        tx,
        "SELECT id FROM chat_topics WHERE title = ?1 AND workspace IS ?2 ORDER BY created_at LIMIT 1",
        params![title, workspace],
        |r| r.get(0),
    )?;
    if let Some(id) = have {
        return Ok(id);
    }
    let id = new_id();
    exec(
        tx,
        "INSERT INTO chat_topics (id, workspace, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![id, workspace, title, Ms::now()],
    )?;
    Ok(id)
}

/// 만든 순서대로. workspace 가 없는 주제는 기본 workspace 의 것이다.
pub(crate) async fn list(db: &Store, workspace: &str, default: &str) -> AppResult<Vec<Topic>> {
    let (ws, default) = (workspace.to_owned(), default.to_owned());
    db.read(move |c| {
        all(
            c,
            &format!("SELECT {COLS} FROM chat_topics WHERE COALESCE(workspace, ?2) = ?1 ORDER BY created_at, id"),
            [&ws, &default],
            from_row,
        )
    })
    .await
}

pub(crate) async fn save(
    db: &Store,
    id: Option<&str>,
    title: &str,
    workspace: Option<&str>,
) -> AppResult<Topic> {
    let title = clip(title.trim(), TITLE_CHARS);
    if title.is_empty() {
        return Err(AppError::invalid("a topic needs a title"));
    }
    let (id, ws) = (id.map(str::to_owned), workspace.map(str::to_owned));
    db.write(move |tx| match id {
        Some(id) => first(
            tx,
            &format!("UPDATE chat_topics SET title = ?2, updated_at = ?3 WHERE id = ?1 RETURNING {COLS}"),
            params![id, title, Ms::now()],
            from_row,
        )?
        .ok_or_else(|| missing(&id)),
        None => first(
            tx,
            &format!(
                "INSERT INTO chat_topics (id, workspace, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4) RETURNING {COLS}"
            ),
            params![new_id(), ws, title, Ms::now()],
            from_row,
        )?
        .ok_or_else(|| AppError::internal("insert returned no row")),
    })
    .await
}

/// 주제만 지운다. 대화는 주제 없이 남는다.
pub(crate) async fn delete(db: &Store, id: &str) -> AppResult<()> {
    let id = id.to_owned();
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE chat_sessions SET topic_id = NULL WHERE topic_id = ?1",
            [&id],
        )?;
        exec(tx, "DELETE FROM chat_topics WHERE id = ?1", [&id])?;
        Ok(())
    })
    .await
}

pub(crate) async fn set_layout(db: &Store, id: &str, layout: Option<Value>) -> AppResult<()> {
    if let Some(v) = &layout {
        tting_task_manager_base::layout::check(v)?;
    }
    let id = id.to_owned();
    db.write(move |tx| {
        let n = exec(
            tx,
            "UPDATE chat_topics SET layout = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, layout.map(Json), Ms::now()],
        )?;
        if n == 0 { Err(missing(&id)) } else { Ok(()) }
    })
    .await
}

/// 대화를 주제에 넣거나 뺀다. 맡긴 일은 맡긴 대화를 따라간다.
pub(crate) async fn set_topic(db: &Store, session: &str, topic: Option<&str>) -> AppResult<()> {
    let (session, topic) = (session.to_owned(), topic.map(str::to_owned));
    db.write(move |tx| {
        if let Some(t) = &topic {
            first(tx, "SELECT id FROM chat_topics WHERE id = ?1", [t], |r| {
                r.get::<_, String>(0)
            })?
            .ok_or_else(|| missing(t))?;
        }
        exec(
            tx,
            &format!(
                "{} UPDATE chat_sessions SET topic_id = ?2 WHERE id IN (SELECT id FROM tree)",
                crate::store::TREE
            ),
            params![session, topic],
        )?;
        Ok(())
    })
    .await
}
