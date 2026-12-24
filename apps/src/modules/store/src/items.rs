//! items · activities · links · 사람 · 요청(ask) · 주제. 삭제 메서드는 두지 않는다 (append-only).

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::ids::new_id;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::{Json, Ms, Op, Store, all, db_err, first, outbox};

use crate::notices::FROM_PEOPLE;
use crate::rel::check_rel;

pub const ITEM_COLS: &str = "id, kind, title, body, source, source_id, account, url, status, priority, due, tags, meta, content_hash, created_at, updated_at, done_at, observed_at, invalid_at";

/// 검색 색인이 다시 읽는 표 (outbox `table_name`).
pub const ITEMS_TABLE: &str = "items";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub source: String,
    pub source_id: String,
    pub account: Option<String>,
    pub url: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub meta: Value,
    pub content_hash: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
    pub observed_at: Option<DateTime<Utc>>,
    pub invalid_at: Option<DateTime<Utc>>,
}

impl Item {
    pub fn meta_str(&self, key: &str) -> Option<&str> {
        self.meta.get(key).and_then(Value::as_str)
    }

    /// 목록용 짧은 모양 (본문은 앞부분만).
    pub fn brief(&self) -> Value {
        json!({
            "id": self.id, "kind": self.kind, "source": self.source, "account": self.account,
            "title": self.title, "summary": self.meta.get("summary"), "status": self.status,
            "url": self.url, "tags": self.tags, "created_at": self.created_at, "updated_at": self.updated_at,
            "snippet": self.body.as_deref().map(|b| clip_line(b, 240)),
        })
    }
}

pub(crate) fn at(r: &Row<'_>, i: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    Ok(r.get::<_, Option<Ms>>(i)?.map(|m| m.0))
}

/// `ITEM_COLS` 순서로 `o` 번째 열부터 읽는다.
pub(crate) fn item_at(r: &Row<'_>, o: usize) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(o)?,
        kind: r.get(o + 1)?,
        title: r.get(o + 2)?,
        body: r.get(o + 3)?,
        source: r.get(o + 4)?,
        source_id: r.get(o + 5)?,
        account: r.get(o + 6)?,
        url: r.get(o + 7)?,
        status: r.get(o + 8)?,
        priority: r.get(o + 9)?,
        due: r.get(o + 10)?,
        tags: r.get::<_, Json<Vec<String>>>(o + 11)?.0,
        meta: r.get::<_, Json<Value>>(o + 12)?.0,
        content_hash: r.get(o + 13)?,
        created_at: at(r, o + 14)?,
        updated_at: at(r, o + 15)?,
        done_at: at(r, o + 16)?,
        observed_at: at(r, o + 17)?,
        invalid_at: at(r, o + 18)?,
    })
}

fn item_row(r: &Row<'_>) -> rusqlite::Result<Item> {
    item_at(r, 0)
}

/// `t.id, t.kind, ...` 처럼 별칭을 붙인 열 목록.
pub(crate) fn cols(prefix: &str) -> String {
    ITEM_COLS
        .split(", ")
        .map(|c| format!("{prefix}.{c}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn items(c: &Connection, sql: &str, p: impl Params) -> AppResult<Vec<Item>> {
    all(c, sql, p, item_row)
}

pub(crate) fn one_item(c: &Connection, sql: &str, p: impl Params) -> AppResult<Option<Item>> {
    first(c, sql, p, item_row)
}

/// JSON 경로 `$."key"` (키에 점이 있어도 한 키로).
pub(crate) fn json_path(key: &str) -> String {
    format!("$.\"{}\"", key.replace('"', "\\\""))
}

#[derive(Debug, Clone, Default)]
pub struct NewItem {
    /// 새로 넣을 때 쓸 id. 비우면 새로 만든다.
    pub id: Option<String>,
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub source: String,
    pub source_id: String,
    pub account: Option<String>,
    pub url: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub meta: Value,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Upserted {
    pub item: Item,
    pub inserted: bool,
    /// 제목·본문이 바뀌었다 (보강 다시 대상).
    pub changed: bool,
}

/// 보강 결과 키. 내용이 바뀌면 지워 다시 보강하게 한다.
const ENRICH_KEYS: [&str; 4] = ["summary", "enriched_at", "e4_at", "digest"];

/// 위 단계의 키만 바꾼다 (중첩 객체는 통째로 갈아 끼운다).
fn merge_top(base: &mut Value, patch: &Value) {
    if !base.is_object() {
        *base = Value::Object(Map::new());
    }
    if let (Value::Object(b), Value::Object(p)) = (base, patch) {
        for (k, v) in p {
            b.insert(k.clone(), v.clone());
        }
    }
}

/// `(source, source_id)` 기준 넣기/갱신. 제목·본문은 반드시 scrub 을 거친다. meta 는 합친다.
pub async fn upsert_item(store: &Store, n: NewItem) -> AppResult<Upserted> {
    store.write(move |tx| upsert_in(tx, &n)).await
}

pub(crate) fn upsert_in(tx: &Transaction<'_>, n: &NewItem) -> AppResult<Upserted> {
    if n.source_id.is_empty() || n.kind.is_empty() {
        return Err(AppError::invalid("kind and source_id are required"));
    }
    let title = n.title.as_deref().map(tting_task_manager_scrub::scrub);
    let body = n.body.as_deref().map(tting_task_manager_scrub::scrub);
    let hash = sha256_hex(format!(
        "{}\u{1}{}",
        title.as_deref().unwrap_or(""),
        body.as_deref().unwrap_or("")
    ))[..24]
        .to_string();
    let meta = if n.meta.is_null() {
        json!({})
    } else {
        tting_task_manager_scrub::scrub_value(&n.meta)
    };
    let prev = one_item(
        tx,
        &format!("SELECT {ITEM_COLS} FROM items WHERE source = ?1 AND source_id = ?2"),
        (&n.source, &n.source_id),
    )?;
    let changed = prev
        .as_ref()
        .and_then(|p| p.content_hash.as_deref())
        .is_some_and(|h| h != hash);
    let now = Ms::now();
    let item = match &prev {
        None => tx.query_row(
            &format!(
                "INSERT INTO items (id, kind, title, body, source, source_id, account, url, status, priority, due, tags, meta, content_hash, created_at, updated_at, done_at, observed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18) RETURNING {ITEM_COLS}"
            ),
            params![
                n.id.clone().unwrap_or_else(new_id), n.kind, title, body, n.source, n.source_id, n.account, n.url, n.status,
                n.priority, n.due, Json(&n.tags), Json(&meta), hash, n.created_at.map(Ms),
                n.updated_at.or(n.created_at).map(Ms), n.done_at.map(Ms), now,
            ],
            item_row,
        ),
        Some(p) => {
            let mut tags = p.tags.clone();
            for t in &n.tags {
                if !tags.contains(t) {
                    tags.push(t.clone());
                }
            }
            let mut m = p.meta.clone();
            if changed && let Value::Object(o) = &mut m {
                for k in ENRICH_KEYS {
                    o.remove(k);
                }
            }
            if let Value::Object(o) = &mut m {
                o.remove("retired");
            }
            merge_top(&mut m, &meta);
            tx.query_row(
                &format!(
                    "UPDATE items SET title = ?2, body = COALESCE(?3, body), account = COALESCE(?4, account),
                       url = COALESCE(?5, url), status = COALESCE(?6, status), priority = COALESCE(?7, priority),
                       due = COALESCE(?8, due), tags = ?9, meta = ?10, content_hash = ?11, invalid_at = NULL,
                       updated_at = COALESCE(?12, updated_at), done_at = ?13, observed_at = ?14
                     WHERE id = ?1 RETURNING {ITEM_COLS}"
                ),
                params![
                    p.id, title, body, n.account, n.url, n.status, n.priority, n.due, Json(&tags),
                    Json(&m), hash, n.updated_at.map(Ms), n.done_at.map(Ms), now,
                ],
                item_row,
            )
        }
    }
    .map_err(db_err)?;
    outbox(tx, ITEMS_TABLE, &item.id, Op::Upsert)?;
    Ok(Upserted {
        item,
        inserted: prev.is_none(),
        changed,
    })
}

pub async fn get_item(store: &Store, id: &str) -> AppResult<Item> {
    let id = id.to_string();
    store
        .read(move |c| {
            one_item(
                c,
                &format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1"),
                [&id],
            )?
            .ok_or_else(|| AppError::not_found(format!("item {id}")))
        })
        .await
}

pub async fn find_by_source(
    store: &Store,
    source: &str,
    source_id: &str,
) -> AppResult<Option<Item>> {
    let (source, source_id) = (source.to_string(), source_id.to_string());
    store
        .read(move |c| find_by_source_in(c, &source, &source_id))
        .await
}

pub(crate) fn find_by_source_in(
    c: &Connection,
    source: &str,
    source_id: &str,
) -> AppResult<Option<Item>> {
    one_item(
        c,
        &format!("SELECT {ITEM_COLS} FROM items WHERE source = ?1 AND source_id = ?2"),
        (source, source_id),
    )
}

pub async fn find_by_url(store: &Store, url: &str) -> AppResult<Option<Item>> {
    let url = url.to_string();
    store.read(move |c| crate::origin::find_in(c, &url)).await
}

pub(crate) fn by_url_in(c: &Connection, url: &str) -> AppResult<Option<Item>> {
    one_item(
        c,
        &format!("SELECT {ITEM_COLS} FROM items WHERE url = ?1 ORDER BY seq LIMIT 1"),
        [url],
    )
}

/// meta 를 읽어 `f` 로 고친 뒤 다시 쓴다.
fn patch_meta_in(tx: &Transaction<'_>, id: &str, f: impl FnOnce(&mut Value)) -> AppResult<()> {
    let Json(mut meta): Json<Value> = tx
        .query_row("SELECT meta FROM items WHERE id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found(format!("item {id}")))?;
    f(&mut meta);
    tx.execute(
        "UPDATE items SET meta = ?2 WHERE id = ?1",
        params![id, Json(&meta)],
    )
    .map_err(db_err)?;
    outbox(tx, ITEMS_TABLE, id, Op::Upsert)
}

/// 원본에서 사라졌거나 다른 길로 들어온 원문을 거둔다. 지우지 않고, 다시 들어오면 되살아난다.
pub async fn retire(store: &Store, id: &str, why: &'static str) -> AppResult<()> {
    let id = id.to_string();
    store
        .write(move |tx| {
            patch_meta_in(tx, &id, |m| merge_top(m, &json!({"retired": why})))?;
            tx.execute(
                "UPDATE items SET invalid_at = ?2 WHERE id = ?1 AND invalid_at IS NULL",
                params![id, Ms::now()],
            )
            .map_err(db_err)?;
            outbox(tx, ITEMS_TABLE, &id, Op::Delete)
        })
        .await
}

/// 같은 일정(`ical_key`) · 메일(`message_id`)의 살아 있는 원문.
pub async fn same_key(
    store: &Store,
    field: &'static str,
    kind: &'static str,
    value: &str,
) -> AppResult<Vec<Item>> {
    let value = value.to_string();
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE json_extract(meta, '$.{field}') = ?1
                       AND kind = ?2 AND invalid_at IS NULL ORDER BY seq"
                ),
                params![value, kind],
            )
        })
        .await
}

/// 이 계정의 앞으로의 원문.
pub async fn upcoming(
    store: &Store,
    account: &str,
    kind: &'static str,
    from: DateTime<Utc>,
) -> AppResult<Vec<Item>> {
    let account = account.to_string();
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE account = ?1 AND kind = ?2
                       AND created_at >= ?3 AND invalid_at IS NULL"
                ),
                params![account, kind, Ms(from)],
            )
        })
        .await
}

/// meta 일부 키를 합친다 (보강 결과 기록).
pub async fn merge_meta(store: &Store, id: &str, patch: &Value) -> AppResult<()> {
    let (id, patch) = (id.to_string(), patch.clone());
    store
        .write(move |tx| patch_meta_in(tx, &id, |m| merge_top(m, &patch)))
        .await
}

fn set_status_in(tx: &Transaction<'_>, id: &str, status: &str) -> AppResult<()> {
    tx.execute(
        "UPDATE items SET status = ?2, updated_at = ?3,
           done_at = CASE WHEN ?2 IN ('done','canceled') THEN COALESCE(done_at, ?3) ELSE NULL END WHERE id = ?1",
        params![id, status, Ms::now()],
    )
    .map_err(db_err)?;
    outbox(tx, ITEMS_TABLE, id, Op::Upsert)
}

/// 원문을 모델에 보내 요약하지 않는 소스. 사적인 대화라 할 일 판정(Task MCP)을 켠 때만 모델이 읽는다.
const NOT_ENRICHED: [&str; 3] = ["kakaotalk", "teams", "line"];

/// 보강 대기 원문 (meta.summary 없음).
pub async fn pending_enrich(store: &Store, kinds: &[&str], limit: i64) -> AppResult<Vec<Item>> {
    let kinds = Json(kinds.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind IN (SELECT value FROM json_each(?1))
                       AND json_type(meta, '$.summary') IS NULL AND invalid_at IS NULL 
                       AND source NOT IN (SELECT value FROM json_each(?3))
                     ORDER BY seq LIMIT ?2"
                ),
                params![kinds, limit, Json(&NOT_ENRICHED)],
            )
        })
        .await
}

/// meta 키가 없는 항목 (`flag`) — 단계별 대기열.
pub async fn pending_flag(
    store: &Store,
    kinds: &[&str],
    require: &str,
    flag: &str,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let kinds = Json(kinds.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let (require, flag) = (json_path(require), json_path(flag));
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind IN (SELECT value FROM json_each(?1))
                       AND json_type(meta, ?2) IS NOT NULL AND json_type(meta, ?3) IS NULL AND invalid_at IS NULL
                     ORDER BY seq LIMIT ?4"
                ),
                params![kinds, require, flag, limit],
            )
        })
        .await
}

#[derive(Debug, Clone, Default)]
pub struct NewActivity {
    pub source: String,
    pub source_event_id: String,
    pub verb: String,
    pub actor_id: Option<String>,
    pub object_id: Option<String>,
    pub target_id: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub payload: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub id: String,
    pub source: String,
    pub source_event_id: String,
    pub verb: String,
    pub actor_id: Option<String>,
    pub object_id: Option<String>,
    pub target_id: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub payload: Option<Value>,
}

/// `collect_from` 이전 활동은 거부한다. 같은 이벤트는 한 번만 (반환 false).
pub async fn insert_activity(
    store: &Store,
    a: NewActivity,
    collect_from: Option<DateTime<Utc>>,
) -> AppResult<bool> {
    if let Some(from) = collect_from
        && a.occurred_at < from
    {
        return Err(AppError::invalid(format!(
            "activities before collect_from({from}) are skipped"
        )));
    }
    let payload = a
        .payload
        .as_ref()
        .map(tting_task_manager_scrub::scrub_value);
    store
        .write(move |tx| {
            let n = tx
                .execute(
                    "INSERT INTO activities (id, source, source_event_id, verb, actor_id, object_id, target_id, occurred_at, observed_at, payload)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT (source, source_event_id) DO NOTHING",
                    params![
                        new_id(), a.source, a.source_event_id, a.verb, a.actor_id, a.object_id,
                        a.target_id, Ms(a.occurred_at), Ms::now(), payload.map(Json),
                    ],
                )
                .map_err(db_err)?;
            Ok(n == 1)
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkRow {
    pub rel: String,
    pub dir: String,
    pub other_id: String,
    pub other_kind: String,
    pub other_title: Option<String>,
    pub origin: String,
    pub evidence: Option<String>,
}

/// REL_SPECS 검사 후 연결. `one` 관계는 기존 연결을 이력으로 옮기고 바꾼다.
pub async fn add_link(
    store: &Store,
    src: &str,
    dst: &str,
    rel: &str,
    origin: &str,
    evidence: Option<&str>,
) -> AppResult<bool> {
    let (src, dst, rel, origin) = (
        src.to_string(),
        dst.to_string(),
        rel.to_string(),
        origin.to_string(),
    );
    let evidence = evidence.map(str::to_string);
    store
        .write(move |tx| add_link_in(tx, &src, &dst, &rel, &origin, evidence.as_deref()))
        .await
}

pub(crate) fn add_link_in(
    tx: &Transaction<'_>,
    src: &str,
    dst: &str,
    rel: &str,
    origin: &str,
    evidence: Option<&str>,
) -> AppResult<bool> {
    let kinds = all(
        tx,
        "SELECT id, kind FROM items WHERE id IN (?1, ?2)",
        (src, dst),
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )?;
    let kind_of = |id: &str| kinds.iter().find(|(i, _)| i == id).map(|(_, k)| k.clone());
    let sk = kind_of(src).ok_or_else(|| AppError::not_found(format!("link src {src}")))?;
    let dk = kind_of(dst).ok_or_else(|| AppError::not_found(format!("link dst {dst}")))?;
    let spec = check_rel(rel, &sk, &dk)?;
    let now = Ms::now();
    let mut changed = false;
    if spec.one {
        let old = all(
            tx,
            "SELECT dst, origin, evidence FROM links WHERE src = ?1 AND rel = ?2 AND dst <> ?3",
            (src, rel, dst),
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )?;
        for (odst, oorigin, oev) in old {
            tx.execute(
                "INSERT INTO link_history (src, dst, rel, origin, evidence, invalid_at, reason) VALUES (?1,?2,?3,?4,?5,?6, 'replaced')",
                params![src, odst, rel, oorigin, oev, now],
            )
            .map_err(db_err)?;
            tx.execute(
                "DELETE FROM links WHERE src = ?1 AND rel = ?2 AND dst = ?3",
                (src, rel, &odst),
            )
            .map_err(db_err)?;
            changed = true;
        }
    }
    let ev = evidence.map(tting_task_manager_scrub::scrub);
    let n = tx
        .execute(
            "INSERT INTO links (src, dst, rel, origin, evidence, observed_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT DO NOTHING",
            params![src, dst, rel, origin, ev, now],
        )
        .map_err(db_err)?;
    if n == 1 || changed {
        // 간선의 주인은 src 노드라서 src 를 다시 색인하면 간선이 따라 바뀐다.
        outbox(tx, ITEMS_TABLE, src, Op::Upsert)?;
    }
    Ok(n == 1)
}

pub async fn links_of(store: &Store, id: &str) -> AppResult<Vec<LinkRow>> {
    let id = id.to_string();
    store
        .read(move |c| {
            all(
                c,
                "SELECT l.rel, 'out' AS dir, i.id AS other_id, i.kind AS other_kind, i.title AS other_title, l.origin, l.evidence
                   FROM links l JOIN items i ON i.id = l.dst WHERE l.src = ?1
                 UNION ALL
                 SELECT l.rel, 'in', i.id, i.kind, i.title, l.origin, l.evidence
                   FROM links l JOIN items i ON i.id = l.src WHERE l.dst = ?1
                 LIMIT 200",
                [&id],
                |r| {
                    Ok(LinkRow {
                        rel: r.get(0)?,
                        dir: r.get(1)?,
                        other_id: r.get(2)?,
                        other_kind: r.get(3)?,
                        other_title: r.get(4)?,
                        origin: r.get(5)?,
                        evidence: r.get(6)?,
                    })
                },
            )
        })
        .await
}

fn person_item(handle: &str, name: Option<&str>, me: bool) -> NewItem {
    NewItem {
        kind: "person".into(),
        title: Some(name.unwrap_or(handle).to_string()),
        source: "roster".into(),
        source_id: handle.to_string(),
        meta: json!({"handle": handle, "me": me}),
        ..Default::default()
    }
}

/// 명부 사람 노드. source='roster', source_id=handle.
pub async fn ensure_person(
    store: &Store,
    handle: &str,
    name: Option<&str>,
    me: bool,
) -> AppResult<Item> {
    Ok(upsert_item(store, person_item(handle, name, me))
        .await?
        .item)
}

#[derive(Debug, Clone, Default)]
pub struct NewIdentity {
    pub person_id: String,
    pub source: String,
    pub account: Option<String>,
    pub account_id: String,
    pub handle: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub origin: String,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Identity {
    pub person_id: String,
    pub source: String,
    pub account: Option<String>,
    pub account_id: String,
    pub handle: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub origin: String,
    pub confirmed: bool,
}

/// 계정 매핑. 확정(confirmed) 매핑은 추정 매핑으로 덮어쓰지 않는다.
pub async fn upsert_identity(store: &Store, n: NewIdentity) -> AppResult<()> {
    store.write(move |tx| upsert_identity_in(tx, &n)).await
}

pub(crate) fn upsert_identity_in(tx: &Transaction<'_>, n: &NewIdentity) -> AppResult<()> {
    tx.execute(
        "INSERT INTO identities (person_id, source, account, account_id, handle, display_name, email, origin, confirmed)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT (source, account_id) DO UPDATE SET
           person_id = CASE WHEN identities.confirmed AND NOT excluded.confirmed THEN identities.person_id ELSE excluded.person_id END,
           handle = COALESCE(excluded.handle, identities.handle), display_name = COALESCE(excluded.display_name, identities.display_name),
           email = COALESCE(excluded.email, identities.email), confirmed = identities.confirmed OR excluded.confirmed",
        params![
            n.person_id, n.source, n.account, n.account_id, n.handle, n.display_name, n.email,
            n.origin, n.confirmed,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

/// 소스 계정 id(또는 handle·email) → 명부 사람 items.id. 수집 자료에서만 본 사람은 [`crate::people::person_seen`] 이 찾는다.
pub async fn person_for(store: &Store, source: &str, key: &str) -> AppResult<Option<String>> {
    let (source, key) = (source.to_string(), key.to_string());
    store
        .read(move |c| {
            c.query_row(
                "SELECT person_id FROM identities WHERE source = ?1 AND origin <> 'collect'
                    AND (account_id = ?2 OR lower(handle) = lower(?2) OR lower(email) = lower(?2))
                 ORDER BY confirmed DESC LIMIT 1",
                (&source, &key),
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)
        })
        .await
}

pub async fn identities_of(store: &Store, person_id: &str) -> AppResult<Vec<Identity>> {
    let person_id = person_id.to_string();
    store
        .read(move |c| identities_in(c, &person_id).map_err(db_err))
        .await
}

pub(crate) fn identities_in(c: &Connection, person_id: &str) -> rusqlite::Result<Vec<Identity>> {
    let mut st = c.prepare_cached(
        "SELECT person_id, source, account, account_id, handle, display_name, email, origin, confirmed FROM identities WHERE person_id = ?1 ORDER BY source",
    )?;
    let rows = st.query_map([person_id], |r| {
        Ok(Identity {
            person_id: r.get(0)?,
            source: r.get(1)?,
            account: r.get(2)?,
            account_id: r.get(3)?,
            handle: r.get(4)?,
            display_name: r.get(5)?,
            email: r.get(6)?,
            origin: r.get(7)?,
            confirmed: r.get(8)?,
        })
    })?;
    rows.collect()
}

/// config.yml `people` 명부를 사람 노드 + 확정 매핑으로 넣는다. 명부에서 지우거나 바꾼 id 의 매핑은 뺀다.
pub async fn seed_roster(
    store: &Store,
    people: &[tting_task_manager_config::Person],
) -> AppResult<usize> {
    let people = people.to_vec();
    store
        .write(move |tx| {
            for p in &people {
                let item = upsert_in(tx, &person_item(&p.handle, p.name.as_deref(), p.me))?.item;
                let ids: Vec<(&str, &str)> = tting_task_manager_config::PERSON_ID_FIELDS
                    .iter()
                    .filter_map(|f| Some((*f, p.id(f).filter(|v| !v.is_empty())?)))
                    .collect();
                for (source, acc) in &ids {
                    upsert_identity_in(
                        tx,
                        &NewIdentity {
                            person_id: item.id.clone(),
                            source: source.to_string(),
                            account_id: acc.to_string(),
                            handle: Some(p.handle.clone()),
                            display_name: p.name.clone(),
                            email: p.email.clone(),
                            origin: "roster".into(),
                            confirmed: true,
                            ..Default::default()
                        },
                    )?;
                }
                drop_stale_roster_ids(tx, &item.id, &ids)?;
            }
            Ok(people.len())
        })
        .await
}

fn drop_stale_roster_ids(
    tx: &Transaction<'_>,
    person_id: &str,
    keep: &[(&str, &str)],
) -> AppResult<()> {
    let rows = all(
        tx,
        "SELECT id, source, account_id FROM identities WHERE person_id = ?1 AND origin = 'roster'",
        [person_id],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?;
    for (id, source, acc) in rows {
        if !keep.contains(&(source.as_str(), acc.as_str())) {
            tx.execute("DELETE FROM identities WHERE id = ?1", [id])
                .map_err(db_err)?;
        }
    }
    Ok(())
}

pub async fn me_person(store: &Store) -> AppResult<Option<Item>> {
    store
        .read(|c| {
            one_item(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = 'person' AND json_type(meta, '$.me') = 'true' LIMIT 1"
                ),
                [],
            )
        })
        .await
}

#[derive(Debug, Clone, Default)]
pub struct NewAsk {
    pub origin_item_id: String,
    pub thread_key: String,
    pub title: String,
    pub body: Option<String>,
    pub requester: Option<String>,
    pub assignee: Option<String>,
    pub due: Option<NaiveDate>,
    pub account: Option<String>,
    pub quote: Option<String>,
}

/// 열린 요청은 스레드마다 하나 (DB 부분 유일 색인). 이미 있으면 그것을 돌려주고 created=false.
pub async fn save_ask(store: &Store, a: NewAsk) -> AppResult<(Item, bool)> {
    store.write(move |tx| save_ask_in(tx, &a)).await
}

fn save_ask_in(tx: &Transaction<'_>, a: &NewAsk) -> AppResult<(Item, bool)> {
    if let Some(open) = open_ask_in(tx, &a.thread_key)? {
        return Ok((open, false));
    }
    let item = match upsert_ask_row(tx, a) {
        Ok(up) if up.inserted => up.item,
        Ok(up) => return Ok((up.item, false)),
        Err(AppError::Conflict(_)) => {
            let open = open_ask_in(tx, &a.thread_key)?
                .ok_or_else(|| AppError::conflict("open request conflict"))?;
            return Ok((open, false));
        }
        Err(e) => return Err(e),
    };
    add_link_in(
        tx,
        &item.id,
        &a.origin_item_id,
        "follow_up",
        "enrich",
        a.quote.as_deref(),
    )?;
    if let Some(p) = &a.assignee {
        add_link_in(tx, &item.id, p, "assigned_to", "enrich", None)?;
    }
    Ok((item, true))
}

/// 같은 원문에서 이미 만든 요청이 있으면 (닫혀 있어도) 그것을 돌려준다.
fn upsert_ask_row(tx: &Transaction<'_>, a: &NewAsk) -> AppResult<Upserted> {
    let source_id = format!("ask:{}", a.origin_item_id);
    if let Some(e) = find_by_source_in(tx, "agent", &source_id)? {
        return Ok(Upserted {
            item: e,
            inserted: false,
            changed: false,
        });
    }
    upsert_in(
        tx,
        &NewItem {
            kind: "task".into(),
            title: Some(a.title.clone()),
            body: a.body.clone(),
            source: "agent".into(),
            source_id,
            account: a.account.clone(),
            status: Some("todo".into()),
            due: a.due,
            tags: vec!["ask".into()],
            meta: json!({"thread_key": a.thread_key, "requester": a.requester, "assignee": a.assignee, "origin": a.origin_item_id}),
            created_at: Some(Utc::now()),
            ..Default::default()
        },
    )
}

const OPEN_ASK: &str = "kind = 'task' AND EXISTS (SELECT 1 FROM json_each(tags) WHERE value = 'ask') AND status NOT IN ('done','canceled')";

fn open_ask_in(c: &Connection, thread_key: &str) -> AppResult<Option<Item>> {
    one_item(
        c,
        &format!("SELECT {ITEM_COLS} FROM items WHERE {OPEN_ASK} AND thread_key = ?1 LIMIT 1"),
        [thread_key],
    )
}

pub async fn open_ask_for_thread(store: &Store, thread_key: &str) -> AppResult<Option<Item>> {
    let thread_key = thread_key.to_string();
    store.read(move |c| open_ask_in(c, &thread_key)).await
}

pub async fn open_asks(store: &Store, person_id: Option<&str>, limit: i64) -> AppResult<Vec<Item>> {
    let person_id = person_id.map(str::to_string);
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE {OPEN_ASK}
                       AND (?1 IS NULL OR json_extract(meta, '$.assignee') = ?1 OR json_extract(meta, '$.requester') = ?1)
                     ORDER BY created_at DESC NULLS FIRST LIMIT ?2"
                ),
                params![person_id, limit],
            )
        })
        .await
}

/// `account` 로 `me` 에게 온 글: 나를 부른 메시지 · 사람이 보낸 메일 · Notion 알림 메일. 최근 것부터.
/// `keep` 에 든 `source_id` 는 오래됐어도 낸다.
pub async fn calls_to(
    store: &Store,
    account: &str,
    me: &str,
    since: DateTime<Utc>,
    keep: Vec<String>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let (account, me) = (account.to_string(), me.to_string());
    let keep = serde_json::to_string(&keep)?;
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items
                     WHERE account = ?1 AND invalid_at IS NULL AND kind IN ('message', 'mail')
                       AND {FROM_PEOPLE}
                       AND json_extract(meta, '$.sent') IS NULL
                       AND NOT EXISTS (SELECT 1 FROM links WHERE src = items.id AND rel = 'from' AND dst = ?2)
                       AND (kind = 'mail' OR EXISTS (SELECT 1 FROM links WHERE src = items.id AND rel = 'mentions' AND dst = ?2))
                       AND (COALESCE(created_at, inserted_at) > ?3
                            OR source_id IN (SELECT value FROM json_each(?4)))
                     ORDER BY source_id IN (SELECT value FROM json_each(?4)) DESC, created_at DESC NULLS LAST LIMIT ?5"
                ),
                params![account, me, Ms(since), keep, limit],
            )
        })
        .await
}

/// 자동 닫기 (스레드 재판정). Today Done 에서 다시 열 수 있게 meta.auto_closed 를 남긴다.
pub async fn close_ask(store: &Store, id: &str, reason: &str, auto: bool) -> AppResult<()> {
    let id = id.to_string();
    let patch = json!({"auto_closed": auto, "close_reason": tting_task_manager_scrub::scrub(reason), "closed_at": Utc::now()});
    store
        .write(move |tx| {
            set_status_in(tx, &id, "done")?;
            patch_meta_in(tx, &id, |m| merge_top(m, &patch))
        })
        .await
}

/// 같은 스레드의 글 (시간순).
pub async fn thread_messages(store: &Store, thread_key: &str, limit: i64) -> AppResult<Vec<Item>> {
    let thread_key = thread_key.to_string();
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = 'message' AND thread_key = ?1 ORDER BY created_at NULLS LAST, seq LIMIT ?2"
                ),
                params![thread_key, limit],
            )
        })
        .await
}

#[cfg(feature = "testing")]
pub async fn ensure_topic(store: &Store, slug: &str, title: &str) -> AppResult<Item> {
    Ok(upsert_item(
        store,
        NewItem {
            kind: "topic".into(),
            title: Some(title.into()),
            source: "agent".into(),
            source_id: format!("topic:{slug}"),
            meta: json!({"slug": slug}),
            ..Default::default()
        },
    )
    .await?
    .item)
}

/// 주제에 속한 원문: 규칙(프로젝트 part_of) + include − exclude.
pub async fn topic_items(store: &Store, topic_id: &str, limit: i64) -> AppResult<Vec<Item>> {
    let topic_id = topic_id.to_string();
    let sql = format!(
        "SELECT {} FROM items i WHERE i.kind NOT IN ('person','topic','project','task') AND (
            EXISTS (SELECT 1 FROM links l JOIN topic_rules r ON r.project_id = l.dst AND r.enabled
                    WHERE l.src = i.id AND l.rel = 'part_of' AND r.topic_id = ?1)
            OR EXISTS (SELECT 1 FROM links l WHERE l.src = i.id AND l.dst = ?1 AND l.rel = 'part_of')
            OR EXISTS (SELECT 1 FROM topic_overrides o WHERE o.item_id = i.id AND o.topic_id = ?1 AND o.action = 'include'))
          AND NOT EXISTS (SELECT 1 FROM topic_overrides o WHERE o.item_id = i.id AND o.topic_id = ?1 AND o.action = 'exclude')
        ORDER BY i.updated_at DESC NULLS LAST LIMIT ?2",
        cols("i")
    );
    store
        .read(move |c| items(c, &sql, params![topic_id, limit]))
        .await
}

/// meta 키 지우기 (보강 표시 정리용 — 원문 자체는 지우지 않는다).
pub async fn clear_meta_keys(store: &Store, id: &str, keys: &[&str]) -> AppResult<()> {
    let id = id.to_string();
    let keys: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
    store
        .write(move |tx| {
            patch_meta_in(tx, &id, |m| {
                if let Value::Object(o) = m {
                    for k in &keys {
                        o.remove(k);
                    }
                }
            })
        })
        .await
}

/// meta 에 `key` 가 있는 항목.
pub async fn with_meta_key(store: &Store, key: &str, limit: i64) -> AppResult<Vec<Item>> {
    let key = json_path(key);
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE json_type(meta, ?1) IS NOT NULL AND invalid_at IS NULL ORDER BY seq LIMIT ?2"
                ),
                params![key, limit],
            )
        })
        .await
}

/// 시각 이후 스레드 글.
pub async fn thread_messages_after(
    store: &Store,
    thread_key: &str,
    after: DateTime<Utc>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let thread_key = thread_key.to_string();
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind IN ('message','issue','mail') AND thread_key = ?1
                       AND COALESCE(created_at, inserted_at) > ?2
                     ORDER BY created_at NULLS LAST, seq LIMIT ?3"
                ),
                params![thread_key, Ms(after), limit],
            )
        })
        .await
}

/// 주소나 본문에 `part` 가 든 글과 그 시각. 최근 것부터.
pub async fn texts_with(
    store: &Store,
    part: &str,
    limit: i64,
) -> AppResult<Vec<(String, DateTime<Utc>)>> {
    let part = part.to_string();
    store
        .read(move |c| {
            all(
                c,
                "SELECT COALESCE(url, '') || ' ' || COALESCE(body, ''), COALESCE(updated_at, created_at, inserted_at)
                 FROM items WHERE invalid_at IS NULL AND (instr(body, ?1) > 0 OR instr(url, ?1) > 0)
                 ORDER BY 2 DESC LIMIT ?2",
                params![part, limit],
                |r| Ok((r.get(0)?, r.get::<_, Ms>(1)?.0)),
            )
        })
        .await
}

/// 원문 작성자 (`from` 링크의 사람).
pub async fn author_of(store: &Store, id: &str) -> AppResult<Option<Item>> {
    let id = id.to_string();
    let sql = format!(
        "SELECT {} FROM links l JOIN items p ON p.id = l.dst WHERE l.src = ?1 AND l.rel = 'from' LIMIT 1",
        cols("p")
    );
    store.read(move |c| one_item(c, &sql, [&id])).await
}

/// handle → 사람 id.
pub async fn person_by_handle(store: &Store, handle: &str) -> AppResult<Option<String>> {
    let handle = handle.to_string();
    store
        .read(move |c| {
            c.query_row(
                "SELECT id FROM items WHERE kind = 'person' AND (lower(source_id) = lower(?1) OR lower(title) = lower(?1)) LIMIT 1",
                [&handle],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)
        })
        .await
}

pub async fn list_topics(store: &Store, limit: i64) -> AppResult<Vec<Item>> {
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items WHERE kind = 'topic' ORDER BY seq LIMIT ?1"
                ),
                [limit],
            )
        })
        .await
}
