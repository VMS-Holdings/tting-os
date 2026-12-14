//! 읽기 전용 조회 (memory MCP 도구 · RPC · 보강이 쓴다).

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_base::time::day_range;
use tting_os_db::{Json, Ms, Store, all, like_pattern};
use tting_os_index::{Filters, TextIndex};

use crate::items::{Activity, ITEM_COLS, Item, at, cols, item_at, items, json_path, one_item};

/// memory 원본의 색인 키 접두사 (`memory:<표>:<행 키>`).
const MEMORY_ITEM_KEY: &str = "memory:items:";
/// 색인에는 app 원본도 섞여 있어 거른 뒤 모자라지 않게 넉넉히 받는다.
const OVERSAMPLE: usize = 4;

/// 전문 검색 색인에서 memory 원문 키를 BM25 순으로. 색인이 아직 없으면 `None`.
fn ranked_ids(
    text: Option<&TextIndex>,
    q: &str,
    kinds: &[&str],
    limit: i64,
) -> AppResult<Option<Vec<String>>> {
    let Some(text) = text else {
        return Ok(None);
    };
    let filters = Filters {
        kinds: kinds.iter().map(|k| k.to_string()).collect(),
        ..Default::default()
    };
    let hits = text.search(q, &filters, limit.max(1) as usize * OVERSAMPLE)?;
    Ok(Some(
        hits.into_iter()
            .filter_map(|h| h.id.strip_prefix(MEMORY_ITEM_KEY).map(str::to_string))
            .collect(),
    ))
}

/// SQL 이 거른 행을 색인 순위대로 세운다.
fn rank_order(ids: &[String], rows: Vec<Item>, limit: i64) -> Vec<Item> {
    let mut by: std::collections::HashMap<String, Item> =
        rows.into_iter().map(|i| (i.id.clone(), i)).collect();
    ids.iter()
        .filter_map(|id| by.remove(id))
        .take(limit.max(0) as usize)
        .collect()
}

/// 제목 · 본문 낱말 검색 (색인 순위). 색인이 없으면 제목 · 본문 · 요약 부분 일치.
pub async fn search_items(
    store: &Store,
    text: Option<&TextIndex>,
    q: &str,
    kind: Option<&str>,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let kinds: Vec<&str> = kind.into_iter().collect();
    let ranked = ranked_ids(text, q, &kinds, limit)?;
    let pat = like_pattern(q);
    let (kind, source) = (kind.map(str::to_string), source.map(str::to_string));
    store
        .read(move |c| match ranked {
            Some(ids) => {
                let rows = items(
                    c,
                    &format!(
                        "SELECT {ITEM_COLS} FROM items WHERE id IN (SELECT value FROM json_each(?1))
                           AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR source = ?3) AND invalid_at IS NULL"
                    ),
                    params![Json(&ids), kind, source],
                )?;
                Ok(rank_order(&ids, rows, limit))
            }
            None => items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items
                     WHERE (title LIKE ?1 ESCAPE '\\' OR body LIKE ?1 ESCAPE '\\' OR json_extract(meta, '$.summary') LIKE ?1 ESCAPE '\\')
                       AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR source = ?3) AND invalid_at IS NULL
                     ORDER BY (title LIKE ?1 ESCAPE '\\') DESC, updated_at DESC NULLS LAST LIMIT ?4"
                ),
                params![pat, kind, source, limit],
            ),
        })
        .await
}

/// id 또는 handle 로 사람 찾기.
pub async fn resolve_person(store: &Store, key: &str) -> AppResult<Option<Item>> {
    let key = key.to_string();
    store
        .read(move |c| {
            one_item(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = 'person'
                       AND (id = ?1 OR lower(source_id) = lower(?1) OR lower(json_extract(meta, '$.handle')) = lower(?1)) LIMIT 1"
                ),
                [&key],
            )
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct ActivityRow {
    #[serde(flatten)]
    pub activity: Activity,
    pub object_title: Option<String>,
    pub object_kind: Option<String>,
    pub actor_name: Option<String>,
}

pub async fn activities(
    store: &Store,
    person_id: Option<&str>,
    day: Option<NaiveDate>,
    verb: Option<&str>,
    limit: i64,
) -> AppResult<Vec<ActivityRow>> {
    let (from, to) = match day.map(day_range) {
        Some((a, b)) => (Some(Ms(a)), Some(Ms(b))),
        None => (None, None),
    };
    let (person_id, verb) = (person_id.map(str::to_string), verb.map(str::to_string));
    store
        .read(move |c| {
            all(
                c,
                "SELECT a.id, a.source, a.source_event_id, a.verb, a.actor_id, a.object_id, a.target_id, a.occurred_at, a.payload,
                        o.title, o.kind, p.title
                   FROM activities a LEFT JOIN items o ON o.id = a.object_id LEFT JOIN items p ON p.id = a.actor_id
                  WHERE (?1 IS NULL OR a.actor_id = ?1)
                    AND (?2 IS NULL OR a.occurred_at >= ?2) AND (?3 IS NULL OR a.occurred_at < ?3)
                    AND (?4 IS NULL OR a.verb = ?4)
                  ORDER BY a.occurred_at DESC LIMIT ?5",
                params![person_id, from, to, verb, limit],
                |r| {
                    Ok(ActivityRow {
                        activity: Activity {
                            id: r.get(0)?,
                            source: r.get(1)?,
                            source_event_id: r.get(2)?,
                            verb: r.get(3)?,
                            actor_id: r.get(4)?,
                            object_id: r.get(5)?,
                            target_id: r.get(6)?,
                            occurred_at: r.get::<_, Ms>(7)?.0,
                            payload: r.get::<_, Option<Json<Value>>>(8)?.map(|j| j.0),
                        },
                        object_title: r.get(9)?,
                        object_kind: r.get(10)?,
                        actor_name: r.get(11)?,
                    })
                },
            )
        })
        .await
}

/// 자동 트리거가 읽는 활동 피드: 받은 사람(`target_id`) · 종류로 거르고 `seq` 오름차순 (커서 `after`).
#[derive(Debug, Clone, Serialize)]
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
    store: &Store,
    target_id: Option<&str>,
    verb: Option<&str>,
    after: i64,
    limit: i64,
) -> AppResult<Vec<FeedRow>> {
    let (target_id, verb) = (target_id.map(str::to_string), verb.map(str::to_string));
    store
        .read(move |c| {
            all(
                c,
                "SELECT a.seq, a.id, a.source, a.verb, a.actor_id, a.object_id, a.target_id, a.occurred_at, a.payload,
                        o.title, o.kind, o.url, o.source, o.source_id, o.status, substr(o.body, 1, 4000), p.title
                   FROM activities a LEFT JOIN items o ON o.id = a.object_id LEFT JOIN items p ON p.id = a.actor_id
                  WHERE a.seq > ?1 AND (?2 IS NULL OR a.target_id = ?2) AND (?3 IS NULL OR a.verb = ?3)
                  ORDER BY a.seq ASC LIMIT ?4",
                params![after, target_id, verb, limit],
                |r| {
                    Ok(FeedRow {
                        seq: r.get(0)?,
                        id: r.get(1)?,
                        source: r.get(2)?,
                        verb: r.get(3)?,
                        actor_id: r.get(4)?,
                        object_id: r.get(5)?,
                        target_id: r.get(6)?,
                        occurred_at: r.get::<_, Ms>(7)?.0,
                        payload: r.get::<_, Option<Json<Value>>>(8)?.map(|j| j.0),
                        object_title: r.get(9)?,
                        object_kind: r.get(10)?,
                        object_url: r.get(11)?,
                        object_source: r.get(12)?,
                        object_source_id: r.get(13)?,
                        object_status: r.get(14)?,
                        object_body: r.get(15)?,
                        actor_name: r.get(16)?,
                    })
                },
            )
        })
        .await
}

/// 앱 시간대 하루에 들어온 원문 (사람·주제·프로젝트 제외).
pub async fn items_on_day(store: &Store, day: NaiveDate, limit: i64) -> AppResult<Vec<Item>> {
    let (from, to) = day_range(day);
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind NOT IN ('person','topic','project') AND invalid_at IS NULL
                       AND COALESCE(created_at, inserted_at) >= ?1 AND COALESCE(created_at, inserted_at) < ?2
                     ORDER BY COALESCE(created_at, inserted_at), seq LIMIT ?3"
                ),
                params![Ms(from), Ms(to), limit],
            )
        })
        .await
}

pub async fn list_kind(
    store: &Store,
    kind: &str,
    q: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let kind = kind.to_string();
    let pat = q.map(like_pattern);
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = ?1
                       AND (?2 IS NULL OR title LIKE ?2 ESCAPE '\\' OR source_id LIKE ?2 ESCAPE '\\')
                     ORDER BY updated_at DESC NULLS LAST, seq DESC LIMIT ?3"
                ),
                params![kind, pat, limit],
            )
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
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
pub async fn list_with_children(store: &Store, kind: &str, limit: i64) -> AppResult<Vec<Counted>> {
    let kind = kind.to_string();
    store
        .read(move |c| {
            all(
                c,
                "SELECT i.id, i.title, i.source, i.source_id, i.url, i.meta ->> '$.summary',
                        (SELECT count(*) FROM links l WHERE l.dst = i.id AND l.rel = 'part_of') AS members, i.updated_at
                   FROM items i WHERE i.kind = ?1 ORDER BY members DESC, i.updated_at DESC NULLS LAST LIMIT ?2",
                params![kind, limit],
                |r| {
                    Ok(Counted {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        source: r.get(2)?,
                        source_id: r.get(3)?,
                        url: r.get(4)?,
                        summary: r.get(5)?,
                        members: r.get(6)?,
                        updated_at: at(r, 7)?,
                    })
                },
            )
        })
        .await
}

pub async fn channel_messages(
    store: &Store,
    text: Option<&TextIndex>,
    channel: &str,
    q: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    const IN_CHANNEL: &str = "kind = 'message'
        AND (channel_id = ?1 OR lower(json_extract(meta, '$.channel_name')) = lower(ltrim(?1, '#')))";
    let ranked = match q {
        Some(q) => ranked_ids(text, q, &["message"], limit)?,
        None => None,
    };
    let channel = channel.to_string();
    let pat = q.map(like_pattern);
    store
        .read(move |c| match ranked {
            Some(ids) => {
                let rows = items(
                    c,
                    &format!(
                        "SELECT {ITEM_COLS} FROM items WHERE {IN_CHANNEL} AND id IN (SELECT value FROM json_each(?2))"
                    ),
                    params![channel, Json(&ids)],
                )?;
                Ok(rank_order(&ids, rows, limit))
            }
            None => items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE {IN_CHANNEL}
                       AND (?2 IS NULL OR body LIKE ?2 ESCAPE '\\' OR title LIKE ?2 ESCAPE '\\')
                     ORDER BY created_at DESC NULLS LAST LIMIT ?3"
                ),
                params![channel, pat, limit],
            ),
        })
        .await
}

pub async fn recent_changes(
    store: &Store,
    since: DateTime<Utc>,
    kind: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let kind = kind.map(str::to_string);
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE observed_at >= ?1 AND (?2 IS NULL OR kind = ?2)
                     ORDER BY observed_at DESC NULLS FIRST LIMIT ?3"
                ),
                params![Ms(since), kind, limit],
            )
        })
        .await
}

/// 원문의 스레드 키 (메타 없으면 자기 자신).
pub fn thread_key_of(item: &Item) -> String {
    item.meta_str("thread_key")
        .map(str::to_string)
        .unwrap_or_else(|| format!("item:{}", item.id))
}

/// 링크로 이어진 같은 종류 상위 항목 찾기 (`part_of`).
pub async fn parents(store: &Store, id: &str) -> AppResult<Vec<Item>> {
    let id = id.to_string();
    let sql = format!(
        "SELECT {} FROM links l JOIN items i ON i.id = l.dst WHERE l.src = ?1 AND l.rel = 'part_of'",
        cols("i")
    );
    store.read(move |c| items(c, &sql, [&id])).await
}

/// 사람이 연결된 최근 원문 (from · assigned_to · mentions · attendee · review_requested).
pub async fn person_items(
    store: &Store,
    person_id: &str,
    limit: i64,
) -> AppResult<Vec<(String, Item)>> {
    let person_id = person_id.to_string();
    let sql = format!(
        "SELECT l.rel, {} FROM links l JOIN items i ON i.id = l.src WHERE l.dst = ?1 ORDER BY i.updated_at DESC NULLS LAST LIMIT ?2",
        cols("i")
    );
    store
        .read(move |c| {
            all(c, &sql, params![person_id, limit], |r| {
                Ok((r.get(0)?, item_at(r, 1)?))
            })
        })
        .await
}

/// 명부 사람에게 맡겨진 작업 (요청 task · 이슈) 과 그 사람 handle. 여럿에게 맡겨졌으면 handle 이 앞서는 사람 하나.
pub async fn assigned_to_roster(store: &Store, limit: i64) -> AppResult<Vec<(Item, String)>> {
    let sql = format!(
        "SELECT {}, min(p.source_id)
         FROM items t JOIN links l ON l.src = t.id AND l.rel = 'assigned_to'
         JOIN items p ON p.id = l.dst AND p.kind = 'person' AND p.source = 'roster'
         WHERE t.kind IN ('task','issue') AND t.invalid_at IS NULL
         GROUP BY t.id ORDER BY t.id LIMIT ?1",
        cols("t")
    );
    store
        .read(move |c| {
            all(c, &sql, [limit], |r| {
                Ok((item_at(r, 0)?, r.get(ITEM_COLS.split(", ").count())?))
            })
        })
        .await
}

/// 그 종류 중 meta 에 `key` 가 있는 항목 (넣은 순).
pub async fn kind_with_meta(
    store: &Store,
    kind: &str,
    key: &str,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let (kind, key) = (kind.to_string(), json_path(key));
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = ?1 AND json_type(meta, ?2) IS NOT NULL
                       AND invalid_at IS NULL ORDER BY seq LIMIT ?3"
                ),
                params![kind, key, limit],
            )
        })
        .await
}

pub fn briefs(items: &[Item]) -> Vec<Value> {
    items.iter().map(Item::brief).collect()
}
