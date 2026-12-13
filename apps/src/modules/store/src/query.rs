//! 읽기 전용 조회 (memory MCP 도구 · RPC 가 쓴다).

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::items::{Activity, ITEM_COLS, Item};

/// KST 하루 [시작, 끝) 을 UTC 로.
pub fn kst_day_range(day: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    let start = day.and_time(NaiveTime::MIN).and_utc() - Duration::hours(9);
    (start, start + Duration::days(1))
}

pub fn parse_day(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| AppError::invalid(format!("date must be YYYY-MM-DD: {s}")))
}

fn cols(prefix: &str) -> String {
    ITEM_COLS
        .split(", ")
        .map(|c| format!("{prefix}.{c}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// 제목·본문 부분 일치 (pg_trgm 색인).
pub async fn search_items(
    pool: &PgPool,
    q: &str,
    kind: Option<&str>,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let pat = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE (title ILIKE $1 OR body ILIKE $1 OR meta->>'summary' ILIKE $1)
           AND ($2::text IS NULL OR kind = $2) AND ($3::text IS NULL OR source = $3) AND invalid_at IS NULL
         ORDER BY (title ILIKE $1) DESC, updated_at DESC NULLS LAST LIMIT $4"
    ))
    .bind(&pat)
    .bind(kind)
    .bind(source)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// id 또는 handle 로 사람 찾기.
pub async fn resolve_person(pool: &PgPool, key: &str) -> AppResult<Option<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'person' AND (id = $1 OR lower(source_id) = lower($1) OR lower(meta->>'handle') = lower($1)) LIMIT 1"
    ))
    .bind(key)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ActivityRow {
    #[sqlx(flatten)]
    #[serde(flatten)]
    pub activity: Activity,
    pub object_title: Option<String>,
    pub object_kind: Option<String>,
    pub actor_name: Option<String>,
}

pub async fn activities(
    pool: &PgPool,
    person_id: Option<&str>,
    day: Option<NaiveDate>,
    verb: Option<&str>,
    limit: i64,
) -> AppResult<Vec<ActivityRow>> {
    let (from, to) = match day {
        Some(d) => {
            let (a, b) = kst_day_range(d);
            (Some(a), Some(b))
        }
        None => (None, None),
    };
    sqlx::query_as(
        "SELECT a.id, a.source, a.source_event_id, a.verb, a.actor_id, a.object_id, a.target_id, a.occurred_at, a.payload,
                o.title AS object_title, o.kind AS object_kind, p.title AS actor_name
           FROM activities a LEFT JOIN items o ON o.id = a.object_id LEFT JOIN items p ON p.id = a.actor_id
          WHERE ($1::text IS NULL OR a.actor_id = $1)
            AND ($2::timestamptz IS NULL OR a.occurred_at >= $2) AND ($3::timestamptz IS NULL OR a.occurred_at < $3)
            AND ($4::text IS NULL OR a.verb = $4)
          ORDER BY a.occurred_at DESC LIMIT $5",
    )
    .bind(person_id)
    .bind(from)
    .bind(to)
    .bind(verb)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 자동 트리거가 읽는 활동 피드: 받은 사람(`target_id`) · 종류로 거르고 `seq` 오름차순 (커서 `after`).
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FeedRow {
    pub seq: i64,
    pub id: String,
    pub source: String,
    pub verb: String,
    pub actor_id: Option<String>,
    pub object_id: Option<String>,
    pub target_id: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub payload: Option<Value>,
    pub object_title: Option<String>,
    pub object_kind: Option<String>,
    pub object_url: Option<String>,
    pub object_source: Option<String>,
    pub object_source_id: Option<String>,
    pub object_status: Option<String>,
    pub object_body: Option<String>,
    pub actor_name: Option<String>,
}

pub async fn activity_feed(
    pool: &PgPool,
    target_id: Option<&str>,
    verb: Option<&str>,
    after: i64,
    limit: i64,
) -> AppResult<Vec<FeedRow>> {
    sqlx::query_as(
        "SELECT a.seq, a.id, a.source, a.verb, a.actor_id, a.object_id, a.target_id, a.occurred_at, a.payload,
                o.title AS object_title, o.kind AS object_kind, o.url AS object_url, o.source AS object_source,
                o.source_id AS object_source_id, o.status AS object_status, left(o.body, 4000) AS object_body,
                p.title AS actor_name
           FROM activities a LEFT JOIN items o ON o.id = a.object_id LEFT JOIN items p ON p.id = a.actor_id
          WHERE a.seq > $1 AND ($2::text IS NULL OR a.target_id = $2) AND ($3::text IS NULL OR a.verb = $3)
          ORDER BY a.seq ASC LIMIT $4",
    )
    .bind(after)
    .bind(target_id)
    .bind(verb)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// KST 하루에 들어온 원문 (사람·주제·프로젝트 제외).
pub async fn items_on_day(pool: &PgPool, day: NaiveDate, limit: i64) -> AppResult<Vec<Item>> {
    let (from, to) = kst_day_range(day);
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind NOT IN ('person','topic','project') AND invalid_at IS NULL
           AND COALESCE(created_at, inserted_at) >= $1 AND COALESCE(created_at, inserted_at) < $2
         ORDER BY COALESCE(created_at, inserted_at), seq LIMIT $3"
    ))
    .bind(from)
    .bind(to)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn list_kind(
    pool: &PgPool,
    kind: &str,
    q: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let pat = q.map(|q| format!("%{q}%"));
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = $1 AND ($2::text IS NULL OR title ILIKE $2 OR source_id ILIKE $2)
         ORDER BY updated_at DESC NULLS LAST, seq DESC LIMIT $3"
    ))
    .bind(kind)
    .bind(pat)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Counted {
    pub id: String,
    pub title: Option<String>,
    pub source: String,
    pub source_id: String,
    pub url: Option<String>,
    pub summary: Option<String>,
    pub members: i64,
    pub updated_at: Option<DateTime<Utc>>,
}

/// 프로젝트·주제 목록 + 딸린 원문 수 (`part_of`).
pub async fn list_with_children(pool: &PgPool, kind: &str, limit: i64) -> AppResult<Vec<Counted>> {
    sqlx::query_as(
        "SELECT i.id, i.title, i.source, i.source_id, i.url, i.meta->>'summary' AS summary,
                (SELECT count(*) FROM links l WHERE l.dst = i.id AND l.rel = 'part_of') AS members, i.updated_at
           FROM items i WHERE i.kind = $1 ORDER BY members DESC, i.updated_at DESC NULLS LAST LIMIT $2",
    )
    .bind(kind)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn channel_messages(
    pool: &PgPool,
    channel: &str,
    q: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let pat = q.map(|q| format!("%{q}%"));
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'message'
           AND (meta->>'channel_id' = $1 OR lower(meta->>'channel_name') = lower(ltrim($1, '#')))
           AND ($2::text IS NULL OR body ILIKE $2 OR title ILIKE $2)
         ORDER BY created_at DESC NULLS LAST LIMIT $3"
    ))
    .bind(channel)
    .bind(pat)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn recent_changes(
    pool: &PgPool,
    since: DateTime<Utc>,
    kind: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE observed_at >= $1 AND ($2::text IS NULL OR kind = $2) ORDER BY observed_at DESC LIMIT $3"
    ))
    .bind(since)
    .bind(kind)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 원문의 스레드 키 (메타 없으면 자기 자신).
pub fn thread_key_of(item: &Item) -> String {
    item.meta_str("thread_key")
        .map(str::to_string)
        .unwrap_or_else(|| format!("item:{}", item.id))
}

/// 링크로 이어진 같은 종류 상위 항목 찾기 (`part_of`).
pub async fn parents(pool: &PgPool, id: &str) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {} FROM links l JOIN items i ON i.id = l.dst WHERE l.src = $1 AND l.rel = 'part_of'",
        cols("i")
    ))
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 사람이 연결된 최근 원문 (from · assigned_to · mentions · attendee · review_requested).
pub async fn person_items(
    pool: &PgPool,
    person_id: &str,
    limit: i64,
) -> AppResult<Vec<(String, Item)>> {
    #[derive(FromRow)]
    struct Row {
        rel: String,
        #[sqlx(flatten)]
        item: Item,
    }
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT l.rel, {} FROM links l JOIN items i ON i.id = l.src WHERE l.dst = $1 ORDER BY i.updated_at DESC NULLS LAST LIMIT $2",
        cols("i")
    ))
    .bind(person_id)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    Ok(rows.into_iter().map(|r| (r.rel, r.item)).collect())
}

pub fn briefs(items: &[Item]) -> Vec<Value> {
    items.iter().map(Item::brief).collect()
}
