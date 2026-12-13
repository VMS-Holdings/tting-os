//! `market_*` 표 (01 §3, 0601). 이 크레이트만 쓴다.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

pub struct Cached {
    pub body: Value,
    pub fresh: bool,
}

pub async fn cache_get(db: &PgPool, key: &str, lang: &str) -> AppResult<Option<Cached>> {
    let row: Option<(Value, DateTime<Utc>)> =
        sqlx::query_as("SELECT body, expires_at FROM market_cache WHERE key = $1 AND lang = $2")
            .bind(key)
            .bind(lang)
            .fetch_optional(db)
            .await
            .map_err(db_err)?;
    Ok(row.map(|(body, exp)| Cached {
        body,
        fresh: exp > Utc::now(),
    }))
}

pub async fn cache_put(
    db: &PgPool,
    key: &str,
    lang: &str,
    body: &Value,
    ttl: Duration,
) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO market_cache (key, body, lang, fetched_at, expires_at) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (key) DO UPDATE SET body = EXCLUDED.body, lang = EXCLUDED.lang,
           fetched_at = EXCLUDED.fetched_at, expires_at = EXCLUDED.expires_at",
    )
    .bind(key)
    .bind(body)
    .bind(lang)
    .bind(now)
    .bind(now + ttl)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn cache_clear(db: &PgPool) -> AppResult<()> {
    sqlx::query("DELETE FROM market_cache")
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Run {
    pub id: String,
    pub sku_id: String,
    pub name: String,
    pub tting_run_id: String,
    pub tting_workflow_id: String,
    pub kind: String,
    pub state: String,
    pub points: Option<i64>,
    pub error: Option<String>,
    pub artifact_refs: Value,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const RUN_COLS: &str = "id, sku_id, name, tting_run_id, tting_workflow_id, kind, state, points, error, artifact_refs, started_at, finished_at, created_at";

pub async fn insert_run(db: &PgPool, r: &Run) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO market_runs (id, sku_id, name, tting_run_id, tting_workflow_id, kind, state, started_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
    )
    .bind(&r.id)
    .bind(&r.sku_id)
    .bind(&r.name)
    .bind(&r.tting_run_id)
    .bind(&r.tting_workflow_id)
    .bind(&r.kind)
    .bind(&r.state)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn update_run(
    db: &PgPool,
    id: &str,
    state: &str,
    points: Option<i64>,
    error: Option<&str>,
    artifacts: Option<&Value>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE market_runs SET state = $2, points = COALESCE($3, points), error = $4,
           artifact_refs = COALESCE($5, artifact_refs),
           finished_at = CASE WHEN $2 IN ('succeeded', 'failed', 'canceled') THEN COALESCE(finished_at, now()) END
         WHERE id = $1",
    )
    .bind(id)
    .bind(state)
    .bind(points)
    .bind(error)
    .bind(artifacts)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn runs(db: &PgPool, live_only: bool, limit: i64) -> AppResult<Vec<Run>> {
    sqlx::query_as(&format!(
        "SELECT {RUN_COLS} FROM market_runs WHERE NOT $1 OR state IN ('queued', 'running') ORDER BY created_at DESC LIMIT $2"
    ))
    .bind(live_only)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(db_err)
}
