//! `plugin_registry_cache` 표: 마지막으로 검증한 레지스트리 원문 · 서명.

use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::registry::Signed;

pub(crate) async fn get(pool: &PgPool, repo: &str) -> AppResult<Option<Signed>> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT body, signature FROM plugin_registry_cache WHERE repo = $1")
            .bind(repo)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    Ok(row.map(|(text, signature)| Signed { text, signature }))
}

pub(crate) async fn put(pool: &PgPool, repo: &str, serial: u64, s: &Signed) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO plugin_registry_cache (repo, serial, body, signature, fetched_at)
         VALUES ($1, $2, $3, $4, now())
         ON CONFLICT (repo) DO UPDATE SET serial = EXCLUDED.serial, body = EXCLUDED.body,
           signature = EXCLUDED.signature, fetched_at = now()",
    )
    .bind(repo)
    .bind(serial as i64)
    .bind(&s.text)
    .bind(&s.signature)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}
