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
pub struct Install {
    pub id: String,
    pub sku_id: String,
    pub sku_kind: String,
    pub revision: i32,
    pub name: String,
    pub mode: String,
    pub state: String,
    pub error_key: Option<String>,
    pub latest_revision: Option<i32>,
    pub tting_install_id: Option<String>,
    pub installed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Resource {
    pub requirement_key: Option<String>,
    pub resource_kind: String,
    pub name: Option<String>,
    pub local_ref: Option<String>,
    pub origin: String,
}

const INSTALL_COLS: &str = "id, sku_id, sku_kind, revision, name, mode, state, error_key, latest_revision, tting_install_id, installed_at, created_at";

pub async fn insert_install(db: &PgPool, i: &Install) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO market_installs (id, sku_id, sku_kind, revision, name, mode, state, error_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&i.id)
    .bind(&i.sku_id)
    .bind(&i.sku_kind)
    .bind(i.revision)
    .bind(&i.name)
    .bind(&i.mode)
    .bind(&i.state)
    .bind(&i.error_key)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn finish_install(
    db: &PgPool,
    id: &str,
    resources: &[Resource],
    tting_install_id: Option<&str>,
) -> AppResult<()> {
    let mut tx = db.begin().await.map_err(db_err)?;
    for r in resources {
        sqlx::query(
            "INSERT INTO market_install_resources (id, install_id, requirement_key, resource_kind, name, local_ref, origin)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(tting_os_base::ids::new_id())
        .bind(id)
        .bind(&r.requirement_key)
        .bind(&r.resource_kind)
        .bind(&r.name)
        .bind(&r.local_ref)
        .bind(&r.origin)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    sqlx::query(
        "UPDATE market_installs SET state = 'installed', installed_at = now(), tting_install_id = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(tting_install_id)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

pub async fn set_install_state(
    db: &PgPool,
    id: &str,
    state: &str,
    error_key: Option<&str>,
) -> AppResult<()> {
    sqlx::query("UPDATE market_installs SET state = $2, error_key = $3 WHERE id = $1")
        .bind(id)
        .bind(state)
        .bind(error_key)
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_latest(db: &PgPool, id: &str, latest: i32) -> AppResult<()> {
    sqlx::query("UPDATE market_installs SET latest_revision = $2 WHERE id = $1")
        .bind(id)
        .bind(latest)
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn installs(db: &PgPool, state: Option<&str>) -> AppResult<Vec<Install>> {
    sqlx::query_as(&format!(
        "SELECT {INSTALL_COLS} FROM market_installs WHERE ($1::text IS NULL AND state <> 'removed') OR state = $1 ORDER BY created_at DESC"
    ))
    .bind(state)
    .fetch_all(db)
    .await
    .map_err(db_err)
}

pub async fn install(db: &PgPool, id: &str) -> AppResult<Install> {
    sqlx::query_as(&format!(
        "SELECT {INSTALL_COLS} FROM market_installs WHERE id = $1"
    ))
    .bind(id)
    .fetch_one(db)
    .await
    .map_err(db_err)
}

pub async fn installed_for(db: &PgPool, sku_id: &str) -> AppResult<Option<Install>> {
    sqlx::query_as(&format!(
        "SELECT {INSTALL_COLS} FROM market_installs WHERE sku_id = $1 AND state = 'installed' ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(sku_id)
    .fetch_optional(db)
    .await
    .map_err(db_err)
}

pub async fn resources(db: &PgPool, install_id: &str) -> AppResult<Vec<Resource>> {
    sqlx::query_as(
        "SELECT requirement_key, resource_kind, name, local_ref, origin FROM market_install_resources
         WHERE install_id = $1 ORDER BY requirement_key NULLS FIRST",
    )
    .bind(install_id)
    .fetch_all(db)
    .await
    .map_err(db_err)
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
