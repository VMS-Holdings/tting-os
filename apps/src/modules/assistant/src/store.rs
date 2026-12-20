//! `assistant_sessions`.

use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Ms, Store, exec, first};

pub(crate) async fn insert(db: &Store, session: &str) -> AppResult<()> {
    let id = session.to_owned();
    db.write(move |tx| {
        exec(
            tx,
            "INSERT OR IGNORE INTO assistant_sessions (session_id, at) VALUES (?1, ?2)",
            params![id, Ms::now()],
        )?;
        Ok(())
    })
    .await
}

pub(crate) async fn has(db: &Store, session: &str) -> AppResult<bool> {
    let id = session.to_owned();
    let found = db
        .read(move |c| {
            first(
                c,
                "SELECT 1 FROM assistant_sessions WHERE session_id = ?1",
                [&id],
                |_| Ok(()),
            )
        })
        .await?;
    Ok(found.is_some())
}
