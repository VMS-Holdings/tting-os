//! `market_*` 표. 이 크레이트만 쓴다.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::Row;
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first};

pub struct Cached {
    pub body: Value,
    pub fresh: bool,
}

pub async fn cache_get(db: &Store, key: &str, lang: &str) -> AppResult<Option<Cached>> {
    let (key, lang) = (key.to_string(), lang.to_string());
    db.read(move |c| {
        first(
            c,
            "SELECT body, expires_at FROM market_cache WHERE key = ?1 AND lang = ?2",
            (key, lang),
            |r| {
                Ok(Cached {
                    body: r.json("body")?,
                    fresh: r.time("expires_at")? > Utc::now(),
                })
            },
        )
    })
    .await
}

pub async fn cache_put(
    db: &Store,
    key: &str,
    lang: &str,
    body: &Value,
    ttl: Duration,
) -> AppResult<()> {
    let now = Utc::now();
    let row = (
        key.to_string(),
        Json(body.clone()),
        lang.to_string(),
        Ms(now),
        Ms(now + ttl),
    );
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO market_cache (key, body, lang, fetched_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (key) DO UPDATE SET body = excluded.body, lang = excluded.lang,
               fetched_at = excluded.fetched_at, expires_at = excluded.expires_at",
            row,
        )
        .map(drop)
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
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

impl Run {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            sku_id: r.get("sku_id")?,
            name: r.get("name")?,
            tting_run_id: r.get("tting_run_id")?,
            tting_workflow_id: r.get("tting_workflow_id")?,
            kind: r.get("kind")?,
            state: r.get("state")?,
            points: r.get("points")?,
            error: r.get("error")?,
            artifact_refs: r.json("artifact_refs")?,
            started_at: r.time_opt("started_at")?,
            finished_at: r.time_opt("finished_at")?,
            created_at: r.time("created_at")?,
        })
    }
}

const RUN_COLS: &str = "id, sku_id, name, tting_run_id, tting_workflow_id, kind, state, points, error, artifact_refs, started_at, finished_at, created_at";

pub async fn insert_run(db: &Store, r: &Run) -> AppResult<()> {
    let row = (
        r.id.clone(),
        r.sku_id.clone(),
        r.name.clone(),
        r.tting_run_id.clone(),
        r.tting_workflow_id.clone(),
        r.kind.clone(),
        r.state.clone(),
        Ms::now(),
    );
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO market_runs (id, sku_id, name, tting_run_id, tting_workflow_id, kind, state, started_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            row,
        )
        .map(drop)
    })
    .await
}

pub async fn update_run(
    db: &Store,
    id: &str,
    state: &str,
    points: Option<i64>,
    error: Option<&str>,
    artifacts: Option<&Value>,
) -> AppResult<()> {
    let row = (
        id.to_string(),
        state.to_string(),
        points,
        error.map(str::to_string),
        artifacts.cloned().map(Json),
        Ms::now(),
    );
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE market_runs SET state = ?2, points = COALESCE(?3, points), error = ?4,
               artifact_refs = COALESCE(?5, artifact_refs),
               finished_at = CASE WHEN ?2 IN ('succeeded', 'failed', 'canceled') THEN COALESCE(finished_at, ?6) END
             WHERE id = ?1",
            row,
        )
        .map(drop)
    })
    .await
}

pub async fn runs(db: &Store, live_only: bool, limit: i64) -> AppResult<Vec<Run>> {
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {RUN_COLS} FROM market_runs WHERE NOT ?1 OR state IN ('queued', 'running') ORDER BY created_at DESC, id DESC LIMIT ?2"
            ),
            (live_only, limit),
            Run::from_row,
        )
    })
    .await
}
