//! `plugin_registry_cache` 표: 마지막으로 검증한 레지스트리 원문 · 서명.

use tting_task_manager_base::AppResult;
use tting_task_manager_db::{Ms, Store, exec, first};

use crate::registry::Signed;

pub(crate) async fn get(db: &Store, repo: &str) -> AppResult<Option<Signed>> {
    let repo = repo.to_string();
    db.read(move |c| {
        first(
            c,
            "SELECT body, signature FROM plugin_registry_cache WHERE repo = ?1",
            [repo],
            |r| {
                Ok(Signed {
                    text: r.get(0)?,
                    signature: r.get(1)?,
                })
            },
        )
    })
    .await
}

pub(crate) async fn put(db: &Store, repo: &str, serial: u64, s: &Signed) -> AppResult<()> {
    let row = (
        repo.to_string(),
        serial as i64,
        s.text.clone(),
        s.signature.clone(),
        Ms::now(),
    );
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO plugin_registry_cache (repo, serial, body, signature, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (repo) DO UPDATE SET serial = excluded.serial, body = excluded.body,
               signature = excluded.signature, fetched_at = excluded.fetched_at",
            row,
        )
        .map(drop)
    })
    .await
}
