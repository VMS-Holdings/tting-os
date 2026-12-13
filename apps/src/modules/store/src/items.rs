//! items · activities · links · 사람 · 요청(ask) · 주제. 삭제 메서드는 두지 않는다 (append-only).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::hash::sha256_hex;
use tting_os_base::ids::new_id;
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::rel::check_rel;

pub const ITEM_COLS: &str = "id, kind, title, body, source, source_id, account, url, status, priority, due, tags, meta, content_hash, created_at, updated_at, done_at, observed_at, invalid_at";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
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
            "snippet": self.body.as_deref().map(|b| snippet(b, 240)),
        })
    }
}

/// JSON 안의 문자열 값을 모두 scrub.
pub fn scrub_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(tting_os_scrub::scrub(s)),
        Value::Array(a) => Value::Array(a.iter().map(scrub_value).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, x)| (k.clone(), scrub_value(x))).collect())
        }
        o => o.clone(),
    }
}

pub fn snippet(text: &str, max: usize) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        one
    } else {
        one.chars().take(max).collect::<String>() + "…"
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewItem {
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

/// `(source, source_id)` 기준 넣기/갱신. 제목·본문은 반드시 scrub 을 거친다. meta 는 합친다.
pub async fn upsert_item(pool: &PgPool, n: NewItem) -> AppResult<Upserted> {
    if n.source_id.is_empty() || n.kind.is_empty() {
        return Err(AppError::invalid("kind and source_id are required"));
    }
    let title = n.title.as_deref().map(tting_os_scrub::scrub);
    let body = n.body.as_deref().map(tting_os_scrub::scrub);
    let hash = sha256_hex(format!(
        "{}\u{1}{}",
        title.as_deref().unwrap_or(""),
        body.as_deref().unwrap_or("")
    ))[..24]
        .to_string();
    let prev: Option<(Option<String>,)> =
        sqlx::query_as("SELECT content_hash FROM items WHERE source = $1 AND source_id = $2")
            .bind(&n.source)
            .bind(&n.source_id)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    let changed = matches!(&prev, Some((Some(h),)) if *h != hash);
    let meta = if n.meta.is_null() {
        json!({})
    } else {
        scrub_value(&n.meta)
    };
    let strip: Vec<String> = if changed {
        ENRICH_KEYS.iter().map(|s| s.to_string()).collect()
    } else {
        vec![]
    };
    let sql = format!(
        "INSERT INTO items (id, kind, title, body, source, source_id, account, url, status, priority, due, tags, meta, content_hash, created_at, updated_at, done_at, observed_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,COALESCE($16,$15),$17, now())
         ON CONFLICT (source, source_id) DO UPDATE SET
           title = EXCLUDED.title, body = COALESCE(EXCLUDED.body, items.body), account = COALESCE(EXCLUDED.account, items.account),
           url = COALESCE(EXCLUDED.url, items.url), status = COALESCE(EXCLUDED.status, items.status),
           priority = COALESCE(EXCLUDED.priority, items.priority), due = COALESCE(EXCLUDED.due, items.due),
           tags = (SELECT ARRAY(SELECT DISTINCT unnest(items.tags || EXCLUDED.tags))),
           meta = (items.meta - $18::text[]) || EXCLUDED.meta, content_hash = EXCLUDED.content_hash,
           updated_at = COALESCE(EXCLUDED.updated_at, items.updated_at), done_at = EXCLUDED.done_at, observed_at = now()
         RETURNING {ITEM_COLS}"
    );
    let item: Item = sqlx::query_as(&sql)
        .bind(new_id())
        .bind(&n.kind)
        .bind(&title)
        .bind(&body)
        .bind(&n.source)
        .bind(&n.source_id)
        .bind(&n.account)
        .bind(&n.url)
        .bind(&n.status)
        .bind(&n.priority)
        .bind(n.due)
        .bind(&n.tags)
        .bind(&meta)
        .bind(&hash)
        .bind(n.created_at)
        .bind(n.updated_at)
        .bind(n.done_at)
        .bind(&strip)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok(Upserted {
        item,
        inserted: prev.is_none(),
        changed,
    })
}

pub async fn get_item(pool: &PgPool, id: &str) -> AppResult<Item> {
    sqlx::query_as(&format!("SELECT {ITEM_COLS} FROM items WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found(format!("item {id}")))
}

pub async fn find_by_source(
    pool: &PgPool,
    source: &str,
    source_id: &str,
) -> AppResult<Option<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE source = $1 AND source_id = $2"
    ))
    .bind(source)
    .bind(source_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn find_by_url(pool: &PgPool, url: &str) -> AppResult<Option<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE url = $1 ORDER BY seq LIMIT 1"
    ))
    .bind(url)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// meta 일부 키를 합친다 (보강 결과 기록).
pub async fn merge_meta(pool: &PgPool, id: &str, patch: &Value) -> AppResult<()> {
    let n = sqlx::query("UPDATE items SET meta = meta || $2 WHERE id = $1")
        .bind(id)
        .bind(patch)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if n.rows_affected() == 0 {
        return Err(AppError::not_found(format!("item {id}")));
    }
    Ok(())
}

pub async fn set_status(pool: &PgPool, id: &str, status: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE items SET status = $2, updated_at = now(),
           done_at = CASE WHEN $2 IN ('done','canceled') THEN COALESCE(done_at, now()) ELSE NULL END WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 보강 대기 원문 (meta.summary 없음).
pub async fn pending_enrich(pool: &PgPool, kinds: &[&str], limit: i64) -> AppResult<Vec<Item>> {
    let kinds: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = ANY($1) AND NOT (meta ? 'summary') AND invalid_at IS NULL ORDER BY seq LIMIT $2"
    ))
    .bind(&kinds)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// meta 키가 없는 항목 (`flag`) — 단계별 대기열.
pub async fn pending_flag(
    pool: &PgPool,
    kinds: &[&str],
    require: &str,
    flag: &str,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let kinds: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = ANY($1) AND meta ? $2 AND NOT (meta ? $3) AND invalid_at IS NULL ORDER BY seq LIMIT $4"
    ))
    .bind(&kinds)
    .bind(require)
    .bind(flag)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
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

#[derive(Debug, Clone, Serialize, FromRow)]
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
    pool: &PgPool,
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
    let payload = a.payload.as_ref().map(scrub_value);
    let r = sqlx::query(
        "INSERT INTO activities (id, source, source_event_id, verb, actor_id, object_id, target_id, occurred_at, observed_at, payload)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8, now(), $9) ON CONFLICT (source, source_event_id) DO NOTHING",
    )
    .bind(new_id())
    .bind(&a.source)
    .bind(&a.source_event_id)
    .bind(&a.verb)
    .bind(&a.actor_id)
    .bind(&a.object_id)
    .bind(&a.target_id)
    .bind(a.occurred_at)
    .bind(&payload)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

#[derive(Debug, Clone, Serialize, FromRow)]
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
    pool: &PgPool,
    src: &str,
    dst: &str,
    rel: &str,
    origin: &str,
    evidence: Option<&str>,
) -> AppResult<bool> {
    let kinds: Vec<(String, String)> =
        sqlx::query_as("SELECT id, kind FROM items WHERE id = ANY($1)")
            .bind(vec![src.to_string(), dst.to_string()])
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    let kind_of = |id: &str| kinds.iter().find(|(i, _)| i == id).map(|(_, k)| k.clone());
    let sk = kind_of(src).ok_or_else(|| AppError::not_found(format!("link src {src}")))?;
    let dk = kind_of(dst).ok_or_else(|| AppError::not_found(format!("link dst {dst}")))?;
    let spec = check_rel(rel, &sk, &dk)?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    if spec.one {
        let old: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT dst, origin, evidence FROM links WHERE src = $1 AND rel = $2 AND dst <> $3",
        )
        .bind(src)
        .bind(rel)
        .bind(dst)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_err)?;
        for (odst, oorigin, oev) in old {
            sqlx::query("INSERT INTO link_history (src, dst, rel, origin, evidence, invalid_at, reason) VALUES ($1,$2,$3,$4,$5, now(), 'replaced')")
                .bind(src)
                .bind(&odst)
                .bind(rel)
                .bind(&oorigin)
                .bind(&oev)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            sqlx::query("DELETE FROM links WHERE src = $1 AND rel = $2 AND dst = $3")
                .bind(src)
                .bind(rel)
                .bind(&odst)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
    }
    let ev = evidence.map(tting_os_scrub::scrub);
    let r = sqlx::query("INSERT INTO links (src, dst, rel, origin, evidence, observed_at) VALUES ($1,$2,$3,$4,$5, now()) ON CONFLICT DO NOTHING")
        .bind(src)
        .bind(dst)
        .bind(rel)
        .bind(origin)
        .bind(&ev)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

pub async fn links_of(pool: &PgPool, id: &str) -> AppResult<Vec<LinkRow>> {
    sqlx::query_as(
        "SELECT l.rel, 'out' AS dir, i.id AS other_id, i.kind AS other_kind, i.title AS other_title, l.origin, l.evidence
           FROM links l JOIN items i ON i.id = l.dst WHERE l.src = $1
         UNION ALL
         SELECT l.rel, 'in', i.id, i.kind, i.title, l.origin, l.evidence
           FROM links l JOIN items i ON i.id = l.src WHERE l.dst = $1
         LIMIT 200",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 명부 사람 노드. source='roster', source_id=handle.
pub async fn ensure_person(
    pool: &PgPool,
    handle: &str,
    name: Option<&str>,
    me: bool,
) -> AppResult<Item> {
    let up = upsert_item(
        pool,
        NewItem {
            kind: "person".into(),
            title: Some(name.unwrap_or(handle).to_string()),
            source: "roster".into(),
            source_id: handle.to_string(),
            meta: json!({"handle": handle, "me": me}),
            ..Default::default()
        },
    )
    .await?;
    Ok(up.item)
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

#[derive(Debug, Clone, Serialize, FromRow)]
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
pub async fn upsert_identity(pool: &PgPool, n: NewIdentity) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO identities (person_id, source, account, account_id, handle, display_name, email, origin, confirmed)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
         ON CONFLICT (source, account_id) DO UPDATE SET
           person_id = CASE WHEN identities.confirmed AND NOT EXCLUDED.confirmed THEN identities.person_id ELSE EXCLUDED.person_id END,
           handle = COALESCE(EXCLUDED.handle, identities.handle), display_name = COALESCE(EXCLUDED.display_name, identities.display_name),
           email = COALESCE(EXCLUDED.email, identities.email), confirmed = identities.confirmed OR EXCLUDED.confirmed",
    )
    .bind(&n.person_id)
    .bind(&n.source)
    .bind(&n.account)
    .bind(&n.account_id)
    .bind(&n.handle)
    .bind(&n.display_name)
    .bind(&n.email)
    .bind(&n.origin)
    .bind(n.confirmed)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 소스 계정 id(또는 handle·email) → 사람 items.id.
pub async fn person_for(pool: &PgPool, source: &str, key: &str) -> AppResult<Option<String>> {
    let r: Option<(String,)> = sqlx::query_as(
        "SELECT person_id FROM identities WHERE source = $1 AND (account_id = $2 OR lower(handle) = lower($2) OR lower(email) = lower($2))
         ORDER BY confirmed DESC LIMIT 1",
    )
    .bind(source)
    .bind(key)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    Ok(r.map(|x| x.0))
}

pub async fn identities_of(pool: &PgPool, person_id: &str) -> AppResult<Vec<Identity>> {
    sqlx::query_as(
        "SELECT person_id, source, account, account_id, handle, display_name, email, origin, confirmed FROM identities WHERE person_id = $1 ORDER BY source",
    )
    .bind(person_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// config.yml `people` 명부를 사람 노드 + 확정 매핑으로 넣는다.
pub async fn seed_roster(pool: &PgPool, people: &[tting_os_config::Person]) -> AppResult<usize> {
    for p in people {
        let item = ensure_person(pool, &p.handle, p.name.as_deref(), p.me).await?;
        let pairs = [
            ("github", &p.github),
            ("linear", &p.linear),
            ("slack", &p.slack),
            ("mail", &p.email),
        ];
        for (source, v) in pairs {
            if let Some(acc) = v.as_ref().filter(|s| !s.is_empty()) {
                upsert_identity(
                    pool,
                    NewIdentity {
                        person_id: item.id.clone(),
                        source: source.into(),
                        account_id: acc.clone(),
                        handle: Some(p.handle.clone()),
                        display_name: p.name.clone(),
                        email: p.email.clone(),
                        origin: "roster".into(),
                        confirmed: true,
                        ..Default::default()
                    },
                )
                .await?;
            }
        }
        if let Some(e) = p.email.as_ref() {
            // 캘린더 참석자 매칭용
            upsert_identity(
                pool,
                NewIdentity {
                    person_id: item.id.clone(),
                    source: "calendar".into(),
                    account_id: e.clone(),
                    handle: Some(p.handle.clone()),
                    email: Some(e.clone()),
                    origin: "roster".into(),
                    confirmed: true,
                    ..Default::default()
                },
            )
            .await?;
        }
    }
    Ok(people.len())
}

pub async fn me_person(pool: &PgPool) -> AppResult<Option<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'person' AND meta->>'me' = 'true' LIMIT 1"
    ))
    .fetch_optional(pool)
    .await
    .map_err(db_err)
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
pub async fn save_ask(pool: &PgPool, a: NewAsk) -> AppResult<(Item, bool)> {
    if let Some(open) = open_ask_for_thread(pool, &a.thread_key).await? {
        return Ok((open, false));
    }
    let res = upsert_ask_row(pool, &a).await;
    let item = match res {
        Ok(up) if up.inserted => up.item,
        Ok(up) => return Ok((up.item, false)),
        Err(AppError::Conflict(_)) => {
            let open = open_ask_for_thread(pool, &a.thread_key)
                .await?
                .ok_or_else(|| AppError::conflict("open request conflict"))?;
            return Ok((open, false));
        }
        Err(e) => return Err(e),
    };
    add_link(
        pool,
        &item.id,
        &a.origin_item_id,
        "follow_up",
        "enrich",
        a.quote.as_deref(),
    )
    .await?;
    if let Some(p) = &a.assignee {
        add_link(pool, &item.id, p, "assigned_to", "enrich", None).await?;
    }
    Ok((item, true))
}

async fn upsert_ask_row(pool: &PgPool, a: &NewAsk) -> AppResult<Upserted> {
    // 같은 원문에서 다시 만든 요청이 닫혀 있으면 새 행으로 (source_id 에 회차 표시)
    let base = format!("ask:{}", a.origin_item_id);
    let existing = find_by_source(pool, "agent", &base).await?;
    let source_id = match existing {
        Some(e) if matches!(e.status.as_deref(), Some("done") | Some("canceled")) => {
            return Ok(Upserted {
                item: e,
                inserted: false,
                changed: false,
            });
        }
        Some(e) => {
            return Ok(Upserted {
                item: e,
                inserted: false,
                changed: false,
            });
        }
        None => base,
    };
    upsert_item(
        pool,
        NewItem {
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
    .await
}

pub async fn open_ask_for_thread(pool: &PgPool, thread_key: &str) -> AppResult<Option<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'task' AND tags @> ARRAY['ask'] AND status NOT IN ('done','canceled') AND meta->>'thread_key' = $1 LIMIT 1"
    ))
    .bind(thread_key)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn open_asks(pool: &PgPool, person_id: Option<&str>, limit: i64) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'task' AND tags @> ARRAY['ask'] AND status NOT IN ('done','canceled')
           AND ($1::text IS NULL OR meta->>'assignee' = $1 OR meta->>'requester' = $1) ORDER BY created_at DESC LIMIT $2"
    ))
    .bind(person_id)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 자동 닫기 (스레드 재판정). Today Done 에서 다시 열 수 있게 meta.auto_closed 를 남긴다.
pub async fn close_ask(pool: &PgPool, id: &str, reason: &str, auto: bool) -> AppResult<()> {
    set_status(pool, id, "done").await?;
    merge_meta(pool, id, &json!({"auto_closed": auto, "close_reason": tting_os_scrub::scrub(reason), "closed_at": Utc::now()})).await
}

pub async fn reopen_ask(pool: &PgPool, id: &str) -> AppResult<()> {
    let it = get_item(pool, id).await?;
    if let Some(open) = open_ask_for_thread(pool, it.meta_str("thread_key").unwrap_or("")).await?
        && open.id != id
    {
        return Err(AppError::conflict(format!(
            "an open request already exists in this thread: {}",
            open.id
        )));
    }
    set_status(pool, id, "todo").await?;
    merge_meta(
        pool,
        id,
        &json!({"auto_closed": false, "reopened_at": Utc::now()}),
    )
    .await
}

/// 같은 스레드의 글 (시간순).
pub async fn thread_messages(pool: &PgPool, thread_key: &str, limit: i64) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'message' AND meta->>'thread_key' = $1 ORDER BY created_at, seq LIMIT $2"
    ))
    .bind(thread_key)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn ensure_topic(pool: &PgPool, slug: &str, title: &str) -> AppResult<Item> {
    Ok(upsert_item(
        pool,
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
pub async fn topic_items(pool: &PgPool, topic_id: &str, limit: i64) -> AppResult<Vec<Item>> {
    let cols = ITEM_COLS
        .split(", ")
        .map(|c| format!("i.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    sqlx::query_as(&format!(
        "SELECT {cols} FROM items i WHERE i.kind NOT IN ('person','topic','project','task') AND (
            EXISTS (SELECT 1 FROM links l JOIN topic_rules r ON r.project_id = l.dst AND r.enabled
                    WHERE l.src = i.id AND l.rel = 'part_of' AND r.topic_id = $1)
            OR EXISTS (SELECT 1 FROM links l WHERE l.src = i.id AND l.dst = $1 AND l.rel = 'part_of')
            OR EXISTS (SELECT 1 FROM topic_overrides o WHERE o.item_id = i.id AND o.topic_id = $1 AND o.action = 'include'))
          AND NOT EXISTS (SELECT 1 FROM topic_overrides o WHERE o.item_id = i.id AND o.topic_id = $1 AND o.action = 'exclude')
        ORDER BY i.updated_at DESC NULLS LAST LIMIT $2"
    ))
    .bind(topic_id)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// meta 키 지우기 (보강 표시 정리용 — 원문 자체는 지우지 않는다).
pub async fn clear_meta_keys(pool: &PgPool, id: &str, keys: &[&str]) -> AppResult<()> {
    let keys: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
    sqlx::query("UPDATE items SET meta = meta - $2::text[] WHERE id = $1")
        .bind(id)
        .bind(&keys)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// meta 에 `key` 가 있는 항목.
pub async fn with_meta_key(pool: &PgPool, key: &str, limit: i64) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE meta ? $1 AND invalid_at IS NULL ORDER BY seq LIMIT $2"
    ))
    .bind(key)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 시각 이후 스레드 글.
pub async fn thread_messages_after(
    pool: &PgPool,
    thread_key: &str,
    after: DateTime<Utc>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind IN ('message','issue','mail') AND meta->>'thread_key' = $1 AND COALESCE(created_at, inserted_at) > $2
         ORDER BY created_at, seq LIMIT $3"
    ))
    .bind(thread_key)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 원문 작성자 (`from` 링크의 사람).
pub async fn author_of(pool: &PgPool, id: &str) -> AppResult<Option<Item>> {
    let cols = ITEM_COLS
        .split(", ")
        .map(|c| format!("p.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    sqlx::query_as(&format!("SELECT {cols} FROM links l JOIN items p ON p.id = l.dst WHERE l.src = $1 AND l.rel = 'from' LIMIT 1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

/// handle → 사람 id.
pub async fn person_by_handle(pool: &PgPool, handle: &str) -> AppResult<Option<String>> {
    let r: Option<(String,)> = sqlx::query_as("SELECT id FROM items WHERE kind = 'person' AND (lower(source_id) = lower($1) OR lower(title) = lower($1)) LIMIT 1")
        .bind(handle)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    Ok(r.map(|x| x.0))
}

pub async fn list_topics(pool: &PgPool, limit: i64) -> AppResult<Vec<Item>> {
    sqlx::query_as(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE kind = 'topic' ORDER BY seq LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}
