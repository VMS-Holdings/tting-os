//! `search_log` (app.sqlite) — 검색 기록과 실패(0건) 조회. eval 이 [`misses`] 를 부른다.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, Store, db_err};

const QUERY_MAX_CHARS: usize = 500;

/// 기록. 실패해도 검색은 계속된다.
pub async fn log(app: &Store, surface: &str, query: &str, hits: usize, top: &Value) {
    let q = clip(&tting_task_manager_scrub::scrub(query), QUERY_MAX_CHARS);
    let (surface, top) = (surface.to_string(), top.clone());
    let r = app
        .write(move |tx| {
            tx.execute(
                "INSERT INTO search_log (surface, query, hits, top) VALUES (?1, ?2, ?3, ?4)",
                params![surface, q, hits as i64, Json(&top)],
            )
            .map_err(db_err)
        })
        .await;
    if let Err(e) = r {
        tracing::debug!(error = %e, "search_log insert failed");
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchMiss {
    pub query: String,
    pub surface: String,
    pub count: i64,
    pub last_at: DateTime<Utc>,
}

/// `since` 이후 0건 검색을 (질의, 화면) 별로 묶어 많은 순.
pub async fn misses(app: &Store, since: DateTime<Utc>, limit: i64) -> AppResult<Vec<SearchMiss>> {
    app.read(move |c| {
        let mut st = c
            .prepare_cached(
                "SELECT query, surface, count(*), max(at) FROM search_log
                  WHERE hits = 0 AND at > ?1 GROUP BY query, surface ORDER BY count(*) DESC, max(at) DESC LIMIT ?2",
            )
            .map_err(db_err)?;
        let rows = st
            .query_map(params![Ms(since), limit.clamp(1, 1000)], |r| {
                Ok(SearchMiss {
                    query: r.get(0)?,
                    surface: r.get(1)?,
                    count: r.get(2)?,
                    last_at: r.get::<_, Ms>(3)?.0,
                })
            })
            .map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    })
    .await
}
