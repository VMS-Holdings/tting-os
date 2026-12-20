//! 모은 기억 내보내기와 가져오기. exchange 는 store 에 기대지 않으므로 RPC 이름으로 부른다.

use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, Transaction, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tting_task_manager_base::ids::new_id;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{
    Batch, Kind, Mode, Outcome, Page, PageBuilder, Tally, import_rows, is_own, newer, resolve,
    set_alias, trying,
};

use crate::items::{
    ITEM_COLS, Identity, Item, NewIdentity, NewItem, add_link_in, identities_in, one_item,
    upsert_identity_in, upsert_in,
};

const ROWS: i64 = 200;
const SUMMARY_MAX: usize = 200;
const ORIGIN: &str = "import";

#[derive(Deserialize)]
pub(crate) struct PageArgs {
    record: Kind,
    after: Option<String>,
    budget: usize,
}

pub(crate) async fn page(ctx: &Ctx, a: PageArgs) -> AppResult<Page> {
    ctx.memory_sqlite()?
        .read(move |c| {
            let after = a.after.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
            let out = PageBuilder::new(a.record, a.budget);
            match a.record {
                Kind::Memory => pages(c, after, out, ITEMS, item_record),
                Kind::MemoryLink => pages(c, after, out, LINKS, link_record),
                Kind::MemoryActivity => pages(c, after, out, ACTIVITIES, activity_record),
                k => Err(AppError::invalid(format!(
                    "not a memory record: {}",
                    k.name()
                ))),
            }
        })
        .await
}

const ITEMS: &str =
    "SELECT seq AS n, * FROM items WHERE seq > ?1 AND invalid_at IS NULL ORDER BY seq LIMIT ?2";
const LINKS: &str = "SELECT l.rowid AS n, l.src, l.dst, l.rel, l.origin, l.evidence FROM links l
  JOIN items s ON s.id = l.src AND s.invalid_at IS NULL JOIN items d ON d.id = l.dst AND d.invalid_at IS NULL
  WHERE l.rowid > ?1 ORDER BY l.rowid LIMIT ?2";
const ACTIVITIES: &str = "SELECT seq AS n, * FROM activities WHERE seq > ?1 ORDER BY seq LIMIT ?2";

fn pages(
    c: &Connection,
    mut after: i64,
    mut out: PageBuilder,
    sql: &str,
    record: fn(&Connection, &rusqlite::Row<'_>) -> rusqlite::Result<Value>,
) -> AppResult<Page> {
    loop {
        let rows = all(c, sql, (after, ROWS), |r| {
            Ok((r.get::<_, i64>("n")?, record(c, r)?))
        })?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, v) in rows {
            after = n;
            if !out.push(v) {
                return Ok(out.finish(Some(after.to_string())));
            }
        }
    }
}

fn item_record(c: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: String = r.get("id")?;
    let kind: String = r.get("kind")?;
    let people: Vec<Identity> = if kind == "person" {
        identities_in(c, &id)?
    } else {
        Vec::new()
    };
    let accounts: Vec<Value> = people
        .into_iter()
        .map(|p| {
            json!({
                "source": p.source, "account": p.account, "account_id": p.account_id, "handle": p.handle,
                "display_name": p.display_name, "email": p.email, "origin": p.origin, "confirmed": p.confirmed,
            })
        })
        .collect();
    Ok(json!({
        "id": id, "kind": kind, "source": r.get::<_, String>("source")?, "source_id": r.get::<_, String>("source_id")?,
        "account": r.get::<_, Option<String>>("account")?, "title": r.get::<_, Option<String>>("title")?,
        "body": r.get::<_, Option<String>>("body")?, "url": r.get::<_, Option<String>>("url")?,
        "status": r.get::<_, Option<String>>("status")?, "priority": r.get::<_, Option<String>>("priority")?,
        "due": r.get::<_, Option<NaiveDate>>("due")?, "tags": r.json::<Value>("tags")?,
        "meta": r.json::<Value>("meta")?, "identities": accounts, "created_at": r.time_opt("created_at")?,
        "updated_at": r.time_opt("updated_at")?, "done_at": r.time_opt("done_at")?,
    }))
}

fn link_record(_: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "from": r.get::<_, String>("src")?, "to": r.get::<_, String>("dst")?, "rel": r.get::<_, String>("rel")?,
        "origin": r.get::<_, String>("origin")?, "evidence": r.get::<_, Option<String>>("evidence")?,
    }))
}

fn activity_record(_: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "source": r.get::<_, String>("source")?, "source_event_id": r.get::<_, String>("source_event_id")?,
        "verb": r.get::<_, String>("verb")?, "actor": r.get::<_, Option<String>>("actor_id")?,
        "object": r.get::<_, Option<String>>("object_id")?, "target": r.get::<_, Option<String>>("target_id")?,
        "payload": r.json_opt::<Value>("payload")?, "occurred_at": r.time("occurred_at")?,
    }))
}

#[derive(Deserialize)]
pub(crate) struct ImportArgs {
    /// 앱 서버가 풀어 둔 묶음 폴더.
    dir: PathBuf,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    dry_run: bool,
    /// 바꾸기 전에 남길 사본.
    backup: Option<PathBuf>,
}

pub(crate) async fn import(ctx: &Ctx, a: ImportArgs) -> AppResult<Tally> {
    let store = ctx.memory_sqlite()?;
    if let Some(to) = a.backup.filter(|_| !a.dry_run) {
        store.backup_to(to).await?;
    }
    let (dir, mode, dry_run) = (a.dir, a.mode, a.dry_run);
    let tally = store
        .write(move |tx| {
            trying(tx, dry_run, || {
                let batch = Batch::open(&dir);
                let mut t = Tally::default();
                batch.each(Kind::Memory, |v| pair(tx, &v))?;
                import_rows(tx, &batch, Kind::Memory, &mut t, |v| item(tx, v, mode))?;
                import_rows(tx, &batch, Kind::MemoryLink, &mut t, |v| link(tx, v))?;
                import_rows(tx, &batch, Kind::MemoryActivity, &mut t, |v| {
                    activity(tx, v)
                })?;
                Ok(t)
            })
        })
        .await?;
    if !dry_run {
        ctx.events.changed("memory");
    }
    Ok(tally)
}

#[derive(Deserialize)]
struct In {
    id: Option<String>,
    kind: String,
    source: String,
    source_id: String,
    account: Option<String>,
    title: Option<String>,
    body: Option<String>,
    url: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    due: Option<NaiveDate>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    meta: Value,
    #[serde(default)]
    identities: Vec<InIdentity>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
    done_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct InIdentity {
    source: String,
    account: Option<String>,
    account_id: String,
    handle: Option<String>,
    display_name: Option<String>,
    email: Option<String>,
    origin: Option<String>,
    #[serde(default)]
    confirmed: bool,
}

fn natural(source: &str, source_id: &str) -> String {
    format!("{source}:{source_id}")
}

/// 같은 것이 이미 다른 id 로 있으면 짝을 남긴다. 서로 가리키는 레코드가 어느 순서로 와도 맞게 먼저 돈다.
fn pair(tx: &Transaction<'_>, v: &Value) -> AppResult<()> {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    let ours: Option<String> = first(
        tx,
        "SELECT id FROM items WHERE source = ?1 AND source_id = ?2",
        (s("source"), s("source_id")),
        |r| r.get(0),
    )?;
    let natural = natural(s("source"), s("source_id"));
    match ours {
        Some(id) => set_alias(tx, Kind::Memory, v["id"].as_str().unwrap_or(&natural), &id),
        None => Ok(()),
    }
}

/// `meta` 안에 적힌 다른 기억의 id(담당자 · 스레드 등)를 이 컴퓨터의 것으로 바꾼다.
fn remap(tx: &Transaction<'_>, v: &mut Value) -> AppResult<()> {
    match v {
        Value::String(s) if is_own(s) => *s = resolve(tx, Kind::Memory, s)?,
        Value::Array(a) => a.iter_mut().try_for_each(|x| remap(tx, x))?,
        Value::Object(m) => m.values_mut().try_for_each(|x| remap(tx, x))?,
        _ => {}
    }
    Ok(())
}

fn item(tx: &Transaction<'_>, v: &Value, mode: Mode) -> AppResult<Outcome> {
    let mut i: In = serde_json::from_value(v.clone())?;
    remap(tx, &mut i.meta)?;
    let given =
        i.id.clone()
            .unwrap_or_else(|| natural(&i.source, &i.source_id));
    let ours = one_item(
        tx,
        &format!("SELECT {ITEM_COLS} FROM items WHERE source = ?1 AND source_id = ?2"),
        (&i.source, &i.source_id),
    )?;
    let outcome = match &ours {
        None => Outcome::Created,
        Some(o) if same(o, &i) => Outcome::Unchanged,
        Some(o) => newer(
            mode,
            i.updated_at.or(i.created_at),
            o.updated_at.or(o.created_at),
        )
        .unwrap_or(Outcome::Updated),
    };
    let id = match (&outcome, &ours) {
        (Outcome::Created | Outcome::Updated, _) => {
            // tting-task-manager 에서 온 것은 보강이 남았으면 남은 대로 이어 간다
            let meta = match is_own(&given) {
                true => i.meta,
                false => quiet(i.meta, i.title.as_deref(), i.body.as_deref()),
            };
            let up = upsert_in(
                tx,
                &NewItem {
                    id: ours
                        .is_none()
                        .then(|| tting_task_manager_transfer::local_id(Kind::Memory, &given)),
                    kind: i.kind,
                    title: i.title,
                    body: i.body,
                    source: i.source.clone(),
                    source_id: i.source_id.clone(),
                    account: i.account,
                    url: i.url,
                    status: i.status,
                    priority: i.priority,
                    due: i.due,
                    tags: i.tags,
                    meta,
                    created_at: i.created_at,
                    updated_at: i.updated_at,
                    done_at: i.done_at,
                },
            )?;
            up.item.id
        }
        (_, Some(o)) => o.id.clone(),
        (_, None) => return Err(AppError::internal("memory item vanished")),
    };
    set_alias(tx, Kind::Memory, &given, &id)?;
    for p in i.identities {
        upsert_identity_in(
            tx,
            &NewIdentity {
                person_id: id.clone(),
                source: p.source,
                account: p.account,
                account_id: p.account_id,
                handle: p.handle,
                display_name: p.display_name,
                email: p.email,
                origin: p.origin.unwrap_or_else(|| ORIGIN.into()),
                confirmed: p.confirmed,
            },
        )?;
    }
    Ok(outcome)
}

fn same(o: &Item, i: &In) -> bool {
    let s = |x: &Option<String>| {
        x.as_deref()
            .map(tting_task_manager_scrub::scrub)
            .unwrap_or_default()
    };
    s(&o.title) == s(&i.title)
        && s(&o.body) == s(&i.body)
        && (i.status.is_none() || o.status == i.status)
        && (i.url.is_none() || s(&o.url) == s(&i.url))
}

/// 보강이 끝난 것으로 둔다. 남의 자료를 많이 가져온 것이 모델 호출로 이어지지 않게 한다.
fn quiet(meta: Value, title: Option<&str>, body: Option<&str>) -> Value {
    let mut m = match meta {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    let text = title.filter(|t| !t.trim().is_empty()).or(body);
    m.entry("summary")
        .or_insert_with(|| json!(clip_line(text.unwrap_or_default(), SUMMARY_MAX)));
    let now = json!(Utc::now());
    for k in ["enriched_at", "e4_at"] {
        m.entry(k).or_insert_with(|| now.clone());
    }
    Value::Object(m)
}

/// `id` 또는 `<source>:<source_id>` → 이 컴퓨터의 id.
fn find(tx: &Transaction<'_>, key: &str) -> AppResult<Option<String>> {
    let id = resolve(tx, Kind::Memory, key)?;
    let hit = first(tx, "SELECT id FROM items WHERE id = ?1", [&id], |r| {
        r.get(0)
    })?;
    if hit.is_some() {
        return Ok(hit);
    }
    match key.split_once(':') {
        Some((s, i)) => first(
            tx,
            "SELECT id FROM items WHERE source = ?1 AND source_id = ?2",
            (s, i),
            |r| r.get(0),
        ),
        None => Ok(None),
    }
}

fn link(tx: &Transaction<'_>, v: &Value) -> AppResult<Outcome> {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    let end = |k: &str| -> AppResult<String> {
        find(tx, s(k))?.ok_or_else(|| AppError::invalid(format!("memory {} is not here", s(k))))
    };
    let origin = v["origin"].as_str().unwrap_or(ORIGIN);
    let (src, dst) = (end("from")?, end("to")?);
    let added = add_link_in(tx, &src, &dst, s("rel"), origin, v["evidence"].as_str())?;
    Ok(if added {
        Outcome::Created
    } else {
        Outcome::Unchanged
    })
}

fn activity(tx: &Transaction<'_>, v: &Value) -> AppResult<Outcome> {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    let who = |k: &str| -> AppResult<Option<String>> {
        v[k].as_str()
            .map(|x| find(tx, x))
            .transpose()
            .map(Option::flatten)
    };
    let at: DateTime<Utc> = s("occurred_at")
        .parse()
        .map_err(|e| AppError::invalid(format!("occurred_at: {e}")))?;
    let payload =
        (!v["payload"].is_null()).then(|| tting_task_manager_scrub::scrub_value(&v["payload"]));
    let n = exec(
        tx,
        "INSERT INTO activities (id, source, source_event_id, verb, actor_id, object_id, target_id, occurred_at, observed_at, payload)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT (source, source_event_id) DO NOTHING",
        params![
            new_id(), s("source"), s("source_event_id"), s("verb"), who("actor")?, who("object")?, who("target")?,
            Ms(at), Ms::now(), payload.map(Json),
        ],
    )?;
    Ok(if n == 1 {
        Outcome::Created
    } else {
        Outcome::Unchanged
    })
}
