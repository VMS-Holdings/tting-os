//! Watch 표(`watches` · `watch_refs` · `watch_links` · `watch_checks`) 읽기 · 쓰기.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_os_base::{AppError, AppResult, ids::new_id};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::{fetch, state};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Watch {
    pub id: String,
    pub task_id: String,
    pub schedule: String,
    pub state: String,
    pub auto: bool,
    pub next_due: Option<DateTime<Utc>>,
    pub last_checked: Option<DateTime<Utc>>,
    pub last_skipped: Option<DateTime<Utc>>,
    pub last_changed: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WatchRef {
    pub watch_id: String,
    pub url: String,
    pub kind: String,
    pub checksum: Option<String>,
    #[serde(skip)]
    pub content: Option<String>,
    pub failures: i32,
    pub enabled: bool,
}

const W_COLS: &str = "id, task_id, schedule, state, auto, next_due, last_checked, last_skipped, last_changed, last_error, created_at";

pub async fn get(pool: &PgPool, id: &str) -> AppResult<Watch> {
    sqlx::query_as::<_, Watch>(&format!("SELECT {W_COLS} FROM watches WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found(format!("watch {id}")))
}

pub async fn for_task(pool: &PgPool, task_id: &str) -> AppResult<Option<Watch>> {
    sqlx::query_as::<_, Watch>(&format!("SELECT {W_COLS} FROM watches WHERE task_id = $1"))
        .bind(task_id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

pub async fn refs(pool: &PgPool, watch_id: &str) -> AppResult<Vec<WatchRef>> {
    sqlx::query_as::<_, WatchRef>("SELECT watch_id, url, kind, checksum, content, failures, enabled FROM watch_refs WHERE watch_id = $1 ORDER BY url")
        .bind(watch_id)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

pub(crate) async fn list(pool: &PgPool, state: Option<&str>) -> AppResult<Vec<Watch>> {
    if let Some(s) = state
        && !state::STATES.contains(&s)
    {
        return Err(AppError::invalid(format!("unknown status: {s}")));
    }
    sqlx::query_as::<_, Watch>(&format!(
        "SELECT {W_COLS} FROM watches WHERE ($1::text IS NULL AND state <> 'delete') OR state = $1 ORDER BY created_at DESC LIMIT 500"
    ))
    .bind(state)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub(crate) async fn set_state(pool: &PgPool, id: &str, s: &str) -> AppResult<()> {
    sqlx::query("UPDATE watches SET state = $2, next_due = CASE WHEN $2 = 'wait' THEN COALESCE(next_due, now()) ELSE next_due END WHERE id = $1")
        .bind(id)
        .bind(s)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub(crate) async fn add_ref(pool: &PgPool, watch_id: &str, url: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO watch_refs (watch_id, url, kind) VALUES ($1,$2,$3) ON CONFLICT (watch_id, url) DO UPDATE SET enabled = true, failures = 0, kind = EXCLUDED.kind, checksum = CASE WHEN watch_refs.kind = EXCLUDED.kind THEN watch_refs.checksum END, content = CASE WHEN watch_refs.kind = EXCLUDED.kind THEN watch_refs.content END")
        .bind(watch_id)
        .bind(url)
        .bind(fetch::kind_of(url))
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 읽는 길이 바뀌면 원문 모양도 바뀌므로 다음 확인을 기준선으로 다시 시작한다.
pub(crate) async fn set_ref_kind(
    pool: &PgPool,
    watch_id: &str,
    url: &str,
    kind: &str,
) -> AppResult<()> {
    sqlx::query("UPDATE watch_refs SET kind = $3, checksum = NULL, content = NULL WHERE watch_id = $1 AND url = $2")
        .bind(watch_id)
        .bind(url)
        .bind(kind)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 이미 있으면 그대로 두고 `false`.
pub(crate) async fn insert(
    pool: &PgPool,
    id: &str,
    task_id: &str,
    state: &str,
    auto: bool,
) -> AppResult<bool> {
    let r = sqlx::query("INSERT INTO watches (id, task_id, state, auto, next_due) VALUES ($1,$2,$3,$4,now()) ON CONFLICT (task_id) DO NOTHING")
        .bind(id)
        .bind(task_id)
        .bind(state)
        .bind(auto)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(r.rows_affected() > 0)
}

pub(crate) async fn due(pool: &PgPool, now: DateTime<Utc>, limit: i64) -> AppResult<Vec<Watch>> {
    sqlx::query_as::<_, Watch>(&format!(
        "SELECT {W_COLS} FROM watches WHERE state = 'wait' AND (next_due IS NULL OR next_due <= $1) ORDER BY next_due NULLS FIRST LIMIT $2"
    ))
    .bind(now)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub(crate) async fn skip(pool: &PgPool, id: &str, next_due: DateTime<Utc>) -> AppResult<()> {
    sqlx::query("UPDATE watches SET last_skipped = now(), next_due = $2 WHERE id = $1")
        .bind(id)
        .bind(next_due)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub(crate) async fn checked(
    pool: &PgPool,
    id: &str,
    at: DateTime<Utc>,
    next_due: DateTime<Utc>,
    error: Option<String>,
    changed: bool,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE watches SET last_checked = $2, next_due = $3, last_error = $4,
           last_changed = CASE WHEN $5 THEN $2 ELSE last_changed END WHERE id = $1",
    )
    .bind(id)
    .bind(at)
    .bind(next_due)
    .bind(error)
    .bind(changed)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub(crate) async fn set_ref_failures(
    pool: &PgPool,
    watch_id: &str,
    url: &str,
    failures: i32,
    enabled: bool,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE watch_refs SET failures = $3, enabled = $4 WHERE watch_id = $1 AND url = $2",
    )
    .bind(watch_id)
    .bind(url)
    .bind(failures)
    .bind(enabled)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub(crate) async fn set_ref_content(
    pool: &PgPool,
    watch_id: &str,
    url: &str,
    checksum: &str,
    content: &str,
) -> AppResult<()> {
    sqlx::query("UPDATE watch_refs SET checksum = $3, content = $4, failures = 0 WHERE watch_id = $1 AND url = $2")
        .bind(watch_id)
        .bind(url)
        .bind(checksum)
        .bind(content)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 처음 보는 링크면 `true`. 기준선 회차의 링크는 읽은 것으로 둔다.
pub(crate) async fn insert_link(
    pool: &PgPool,
    watch_id: &str,
    url: &str,
    baseline: bool,
) -> AppResult<bool> {
    let r = sqlx::query(
        "INSERT INTO watch_links (watch_id, url, read_at) VALUES ($1,$2, CASE WHEN $3 THEN now() END) ON CONFLICT DO NOTHING",
    )
    .bind(watch_id)
    .bind(url)
    .bind(baseline)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() > 0)
}

pub(crate) async fn link_read(
    pool: &PgPool,
    watch_id: &str,
    url: &str,
    result: Result<&str, &str>,
) -> AppResult<()> {
    let (summary, error) = match result {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };
    sqlx::query("UPDATE watch_links SET read_at = now(), summary = COALESCE($3, summary), error = COALESCE($4, error) WHERE watch_id = $1 AND url = $2")
        .bind(watch_id)
        .bind(url)
        .bind(summary)
        .bind(error)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub(crate) async fn insert_check(
    pool: &PgPool,
    watch_id: &str,
    changed: bool,
    model_used: bool,
    note: Option<String>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO watch_checks (watch_id, changed, model_used, note) VALUES ($1,$2,$3,$4)",
    )
    .bind(watch_id)
    .bind(changed)
    .bind(model_used)
    .bind(note)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 외부/Run 경로로 닫히거나 다시 열린 할 일의 Watch 를 맞춘다. (바뀐 수)
pub async fn sync_watch_states(pool: &PgPool) -> AppResult<u64> {
    let closed = sqlx::query(
        "UPDATE watches w SET state = 'done' FROM items i
         WHERE i.id = w.task_id AND w.state IN ('wait','pause')
           AND (i.status IN ('done','canceled') OR i.invalid_at IS NOT NULL)",
    )
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    let reopened = sqlx::query(
        "UPDATE watches w SET state = 'wait', next_due = now() FROM items i
         WHERE i.id = w.task_id AND w.state = 'done'
           AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL",
    )
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(closed + reopened)
}

/// `meta.links` 가 있는 열린 할 일에 자동 Watch. 지운(DELETE) Watch 는 표에 남아 있어 되살아나지 않는다.
pub(crate) async fn ensure_auto_watches(pool: &PgPool) -> AppResult<usize> {
    let rows: Vec<(String, Value)> = sqlx::query_as(
        "SELECT i.id, i.meta->'links' FROM items i
         WHERE i.kind = 'task' AND jsonb_typeof(i.meta->'links') = 'array' AND jsonb_array_length(i.meta->'links') > 0
           AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM watches w WHERE w.task_id = i.id)
         LIMIT 200",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut n = 0;
    for (task_id, links) in rows {
        let id = new_id();
        if !insert(pool, &id, &task_id, "wait", true).await? {
            continue;
        }
        for u in links
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            add_ref(pool, &id, u).await?;
        }
        n += 1;
    }
    Ok(n)
}

/// 오늘(앱 시간대) 모델을 쓴 회차 수.
pub(crate) async fn models_used_today(pool: &PgPool) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(CASE WHEN model_used THEN 1 ELSE 0 END),0)::bigint FROM watch_checks
         WHERE checked_at >= date_trunc('day', now() AT TIME ZONE $1) AT TIME ZONE $1",
    )
    .bind(tting_os_base::time::TZ_NAME)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(n)
}
