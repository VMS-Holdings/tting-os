//! `search_log` (app DB) — 검색 기록과 실패(0건) 조회. eval 이 [`misses`] 를 부른다.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_base::text::clip;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

/// 기록. 실패해도 검색은 계속된다.
pub async fn log(pool: &PgPool, surface: &str, query: &str, hits: usize, top: &Value) {
    let q = clip(&tting_os_scrub::scrub(query), 500);
    if let Err(e) =
        sqlx::query("INSERT INTO search_log (surface, query, hits, top) VALUES ($1, $2, $3, $4)")
            .bind(surface)
            .bind(q)
            .bind(hits as i32)
            .bind(top)
            .execute(pool)
            .await
    {
        tracing::debug!(error = %e, "search_log insert failed");
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SearchMiss {
    pub query: String,
    pub surface: String,
    pub count: i64,
    pub last_at: DateTime<Utc>,
}

/// `since` 이후 0건 검색을 (질의, 화면) 별로 묶어 많은 순.
pub async fn misses(pool: &PgPool, since: DateTime<Utc>, limit: i64) -> AppResult<Vec<SearchMiss>> {
    sqlx::query_as(
        "SELECT query, surface, count(*)::bigint AS count, max(at) AS last_at FROM search_log
         WHERE hits = 0 AND at > $1 GROUP BY query, surface ORDER BY count(*) DESC, max(at) DESC LIMIT $2",
    )
    .bind(since)
    .bind(limit.clamp(1, 1000))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}
