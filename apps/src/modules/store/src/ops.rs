//! 수집 운영 표: subscriptions · sync_state · collect_runs · watched_threads · link_refs · enrich_runs.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Subscription {
    pub id: String,
    pub source: String,
    pub account: String,
    pub kind: String,
    pub scope_id: String,
    pub person_id: Option<String>,
    pub enabled: bool,
    pub seeded_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

/// 구독 id 규칙: `<account>:<kind>:<scope>`.
fn sub_id(account: &str, kind: &str, scope: &str) -> String {
    format!("{account}:{kind}:{scope}")
}

pub async fn ensure_subscription(
    pool: &PgPool,
    account: &str,
    source: &str,
    kind: &str,
    scope_id: &str,
    person_id: Option<&str>,
) -> AppResult<Subscription> {
    let id = sub_id(account, kind, scope_id);
    sqlx::query_as(
        "INSERT INTO subscriptions (id, source, account, kind, scope_id, person_id) VALUES ($1,$2,$3,$4,$5,$6)
         ON CONFLICT (id) DO UPDATE SET person_id = COALESCE(EXCLUDED.person_id, subscriptions.person_id)
         RETURNING id, source, account, kind, scope_id, person_id, enabled, seeded_at, note",
    )
    .bind(&id)
    .bind(source)
    .bind(account)
    .bind(kind)
    .bind(scope_id)
    .bind(person_id)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// 그 계정 · 소스의 구독 중 `keep` 에 없는 scope 를 끈다 (설정에서 빠진 저장소, b06 §2-3).
pub async fn disable_subscriptions_except(
    pool: &PgPool,
    account: &str,
    source: &str,
    keep: &[String],
) -> AppResult<u64> {
    let r = sqlx::query(
        "UPDATE subscriptions SET enabled = (scope_id = ANY($3)) WHERE account = $1 AND source = $2 AND enabled <> (scope_id = ANY($3))",
    )
    .bind(account)
    .bind(source)
    .bind(keep)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected())
}

pub async fn mark_seeded(pool: &PgPool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE subscriptions SET seeded_at = now() WHERE id = $1 AND seeded_at IS NULL")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SubscriptionStatus {
    pub id: String,
    pub source: String,
    pub account: String,
    pub kind: String,
    pub scope_id: String,
    pub enabled: bool,
    pub seeded_at: Option<DateTime<Utc>>,
    pub cursor: Option<String>,
    pub synced_at: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
    pub sync_note: Option<String>,
}

pub async fn list_subscriptions(
    pool: &PgPool,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<SubscriptionStatus>> {
    sqlx::query_as(
        "SELECT s.id, s.source, s.account, s.kind, s.scope_id, s.enabled, s.seeded_at, t.cursor, t.synced_at, t.last_status, t.note AS sync_note
           FROM subscriptions s LEFT JOIN sync_state t ON t.subscription_id = s.id
          WHERE ($1::text IS NULL OR s.source = $1) ORDER BY s.source, s.id LIMIT $2",
    )
    .bind(source)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn get_cursor(pool: &PgPool, sub: &str) -> AppResult<Option<String>> {
    let r: Option<(Option<String>,)> =
        sqlx::query_as("SELECT cursor FROM sync_state WHERE subscription_id = $1")
            .bind(sub)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    Ok(r.and_then(|x| x.0))
}

/// 커서·상태 기록. `cursor` 가 None 이면 기존 커서 유지.
pub async fn set_sync(
    pool: &PgPool,
    sub: &str,
    cursor: Option<&str>,
    status: &str,
    note: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO sync_state (subscription_id, cursor, synced_at, last_status, note) VALUES ($1,$2, now(), $3, $4)
         ON CONFLICT (subscription_id) DO UPDATE SET cursor = COALESCE(EXCLUDED.cursor, sync_state.cursor),
           synced_at = now(), last_status = EXCLUDED.last_status, note = EXCLUDED.note",
    )
    .bind(sub)
    .bind(cursor)
    .bind(status)
    .bind(note.map(|n| tting_os_scrub::scrubbed_line(n, 400)))
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn start_collect_run(pool: &PgPool, sub: &str) -> AppResult<i64> {
    let (id,): (i64,) = sqlx::query_as("INSERT INTO collect_runs (subscription_id, status, started_at) VALUES ($1, 'running', now()) RETURNING id")
        .bind(sub)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok(id)
}

pub async fn finish_collect_run(
    pool: &PgPool,
    id: i64,
    status: &str,
    counts: &Value,
    error: Option<&str>,
) -> AppResult<()> {
    sqlx::query("UPDATE collect_runs SET status = $2, finished_at = now(), counts = $3, error = $4 WHERE id = $1")
        .bind(id)
        .bind(status)
        .bind(counts)
        .bind(error.map(|e| tting_os_scrub::scrubbed_line(e, 400)))
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CollectRun {
    pub id: i64,
    pub subscription_id: Option<String>,
    pub status: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub counts: Option<Value>,
    pub error: Option<String>,
}

async fn recent_collect_runs(pool: &PgPool, limit: i64) -> AppResult<Vec<CollectRun>> {
    sqlx::query_as("SELECT id, subscription_id, status, started_at, finished_at, counts, error FROM collect_runs ORDER BY id DESC LIMIT $1")
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WatchedThread {
    pub channel_id: String,
    pub thread_ts: String,
    pub account: Option<String>,
    pub person_id: Option<String>,
    pub watch_until: Option<DateTime<Utc>>,
    pub last_checked: Option<DateTime<Utc>>,
}

/// 감시 기한은 늘리기만 한다 (마지막 답글 기준 연장).
pub async fn watch_thread(
    pool: &PgPool,
    channel: &str,
    ts: &str,
    account: Option<&str>,
    person: Option<&str>,
    until: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO watched_threads (channel_id, thread_ts, account, person_id, watch_until) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (channel_id, thread_ts) DO UPDATE SET watch_until = GREATEST(watched_threads.watch_until, EXCLUDED.watch_until),
           person_id = COALESCE(watched_threads.person_id, EXCLUDED.person_id)",
    )
    .bind(channel)
    .bind(ts)
    .bind(account)
    .bind(person)
    .bind(until)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn watched_threads(
    pool: &PgPool,
    active_only: bool,
    limit: i64,
) -> AppResult<Vec<WatchedThread>> {
    sqlx::query_as(
        "SELECT channel_id, thread_ts, account, person_id, watch_until, last_checked FROM watched_threads
          WHERE NOT $1 OR watch_until > now() ORDER BY watch_until DESC NULLS LAST LIMIT $2",
    )
    .bind(active_only)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn touch_thread(pool: &PgPool, channel: &str, ts: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE watched_threads SET last_checked = now() WHERE channel_id = $1 AND thread_ts = $2",
    )
    .bind(channel)
    .bind(ts)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn add_link_ref(
    pool: &PgPool,
    message_id: &str,
    url: &str,
    target: Option<&str>,
) -> AppResult<()> {
    let status = if target.is_some() {
        "resolved"
    } else {
        "pending"
    };
    sqlx::query(
        "INSERT INTO link_refs (message_id, url, target_item_id, status, checked_at) VALUES ($1,$2,$3,$4, now())
         ON CONFLICT (message_id, url) DO UPDATE SET target_item_id = COALESCE(EXCLUDED.target_item_id, link_refs.target_item_id),
           status = CASE WHEN EXCLUDED.target_item_id IS NOT NULL THEN 'resolved' ELSE link_refs.status END, checked_at = now()",
    )
    .bind(message_id)
    .bind(url)
    .bind(target)
    .bind(status)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LinkRef {
    pub message_id: String,
    pub url: String,
    pub target_item_id: Option<String>,
    pub status: Option<String>,
}

pub async fn pending_link_refs(pool: &PgPool, limit: i64) -> AppResult<Vec<LinkRef>> {
    sqlx::query_as("SELECT message_id, url, target_item_id, status FROM link_refs WHERE status = 'pending' ORDER BY checked_at LIMIT $1")
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

pub async fn link_refs_of(pool: &PgPool, message_id: &str) -> AppResult<Vec<LinkRef>> {
    sqlx::query_as(
        "SELECT message_id, url, target_item_id, status FROM link_refs WHERE message_id = $1",
    )
    .bind(message_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn start_enrich_run(pool: &PgPool, stage: &str) -> AppResult<i64> {
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO enrich_runs (stage, status) VALUES ($1, 'running') RETURNING id",
    )
    .bind(stage)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(id)
}

pub async fn finish_enrich_run(
    pool: &PgPool,
    id: i64,
    calls: i32,
    cost_usd: f64,
    status: &str,
    note: Option<&str>,
) -> AppResult<()> {
    sqlx::query("UPDATE enrich_runs SET finished_at = now(), calls = $2, cost_usd = $3::float8::numeric(10,4), status = $4, note = $5 WHERE id = $1")
        .bind(id)
        .bind(calls)
        .bind(cost_usd)
        .bind(status)
        .bind(note.map(|n| tting_os_scrub::scrubbed_line(n, 400)))
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EnrichRun {
    pub id: i64,
    pub stage: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub calls: Option<i32>,
    pub cost_usd: Option<f64>,
    pub status: Option<String>,
    pub note: Option<String>,
}

async fn recent_enrich_runs(pool: &PgPool, limit: i64) -> AppResult<Vec<EnrichRun>> {
    sqlx::query_as("SELECT id, stage, started_at, finished_at, calls, cost_usd::float8 AS cost_usd, status, note FROM enrich_runs ORDER BY id DESC LIMIT $1")
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// 수집·보강 상태 묶음 (`memory.status` · `get_collect_status`).
pub async fn status_snapshot(pool: &PgPool) -> AppResult<Value> {
    let counts: Vec<(String, i64)> =
        sqlx::query_as("SELECT kind, count(*) FROM items GROUP BY kind ORDER BY kind")
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    let (acts,): (i64,) = sqlx::query_as("SELECT count(*) FROM activities")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    let (pending,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM items WHERE kind IN ('message','issue','doc','mail','event','commit') AND NOT (meta ? 'summary')",
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(json!({
        "items": counts.into_iter().map(|(k, n)| (k, json!(n))).collect::<serde_json::Map<_, _>>(),
        "activities": acts,
        "enrich_pending": pending,
        "subscriptions": list_subscriptions(pool, None, 100).await?,
        "collect_runs": recent_collect_runs(pool, 10).await?,
        "enrich_runs": recent_enrich_runs(pool, 10).await?,
    }))
}
