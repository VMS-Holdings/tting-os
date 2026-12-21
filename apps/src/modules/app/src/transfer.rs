//! 할 일 · 메모 · 댓글 내보내기와 가져오기.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first};
use tting_task_manager_transfer::{
    Kind, Mode, Outcome, Page, PageBuilder, newer, resolve, set_alias,
};

use crate::layouts;
use crate::tasks::{self, ITEM_COLUMNS, Item};

const ROWS: i64 = 200;
const DEFAULT_SOURCE: &str = "import";

pub fn page(c: &Connection, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let mut seq: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = PageBuilder::new(Kind::Task, budget);
    loop {
        let rows = all(
            c,
            &format!(
                "SELECT seq, {ITEM_COLUMNS} FROM items WHERE seq > ?1 AND invalid_at IS NULL ORDER BY seq LIMIT ?2"
            ),
            (seq, ROWS),
            |r| Ok((r.get::<_, i64>("seq")?, Item::from_row(r)?)),
        )?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, item) in rows {
            seq = n;
            if !out.push(record(c, item)?) {
                return Ok(out.finish(Some(seq.to_string())));
            }
        }
    }
}

fn record(c: &Connection, t: Item) -> AppResult<Value> {
    let mut meta = t.meta.clone();
    let mut lift = |k: &str| meta.as_object_mut().and_then(|m| m.shift_remove(k));
    let (parent, assignee) = (lift("task_id"), lift("assignee"));
    let refs = all(
        c,
        "SELECT rel, ref, url, title, created_at FROM external_ref WHERE item_id = ?1 ORDER BY created_at",
        [&t.id],
        |r| {
            Ok(json!({
                "rel": r.get::<_, String>("rel")?, "ref": r.get::<_, String>("ref")?,
                "url": r.get::<_, Option<String>>("url")?, "title": r.get::<_, Option<String>>("title")?,
                "at": r.time("created_at")?,
            }))
        },
    )?;
    let decision = first(
        c,
        "SELECT action, until, basis_status, reason, decided_at FROM item_decisions WHERE item_id = ?1",
        [&t.id],
        |r| {
            Ok(json!({
                "action": r.get::<_, String>("action")?, "until": r.get::<_, Option<String>>("until")?,
                "basis_status": r.get::<_, Option<String>>("basis_status")?,
                "reason": r.get::<_, Option<String>>("reason")?, "at": r.time("decided_at")?,
            }))
        },
    )?;
    let activity = all(
        c,
        "SELECT action, actor, origin, detail, at FROM item_activity WHERE item_id = ?1 ORDER BY seq",
        [&t.id],
        |r| {
            Ok(json!({
                "action": r.get::<_, String>("action")?, "actor": r.get::<_, String>("actor")?,
                "origin": r.get::<_, Option<String>>("origin")?, "detail": r.json::<Value>("detail")?,
                "at": r.time("at")?,
            }))
        },
    )?;
    let mut v = serde_json::to_value(&t)?;
    if let Value::Object(m) = &mut v {
        m.shift_remove("tier");
        m.extend(Map::from_iter([
            ("meta".to_string(), meta),
            ("parent".to_string(), parent.unwrap_or_default()),
            ("assignee".to_string(), assignee.unwrap_or_default()),
            ("refs".to_string(), json!(refs)),
            ("decision".to_string(), json!(decision)),
            ("activity".to_string(), json!(activity)),
        ]));
        if let Some(layout) = layouts::read(c, &t.id)? {
            m.insert("layout".into(), layout);
        }
    }
    Ok(v)
}

#[derive(Deserialize)]
struct In {
    id: String,
    kind: Option<String>,
    title: String,
    body: Option<String>,
    source: Option<String>,
    source_id: Option<String>,
    url: Option<String>,
    workspace: Option<String>,
    project: Option<String>,
    status: Option<String>,
    priority_level: Option<String>,
    priority: Option<String>,
    due: Option<NaiveDate>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    meta: Value,
    parent: Option<String>,
    assignee: Option<String>,
    #[serde(default)]
    refs: Vec<Ref>,
    decision: Option<Decision>,
    #[serde(default)]
    activity: Vec<Activity>,
    layout: Option<Value>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
    done_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Ref {
    rel: String,
    #[serde(rename = "ref")]
    target: String,
    url: Option<String>,
    title: Option<String>,
    at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Decision {
    action: String,
    until: Option<String>,
    basis_status: Option<String>,
    reason: Option<String>,
    at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Activity {
    action: String,
    actor: Option<String>,
    origin: Option<String>,
    #[serde(default)]
    detail: Value,
    at: DateTime<Utc>,
}

/// 같은 할 일이 이미 다른 id 로 있으면 짝을 남긴다. 댓글이 할 일보다 먼저 와도 맞게 먼저 돈다.
pub fn pair(tx: &Transaction<'_>, v: &Value) -> AppResult<()> {
    let id = v["id"].as_str().unwrap_or_default();
    let ours: Option<String> = first(
        tx,
        "SELECT id FROM items WHERE source = ?1 AND source_id = ?2",
        (
            v["source"].as_str().unwrap_or(DEFAULT_SOURCE),
            v["source_id"].as_str().unwrap_or(id),
        ),
        |r| r.get(0),
    )?;
    match ours {
        Some(o) if resolve(tx, Kind::Task, id)? != o => set_alias(tx, Kind::Task, id, &o),
        _ => Ok(()),
    }
}

/// `workspace` 는 레코드에 없을 때 넣을 곳.
pub fn import(tx: &Transaction<'_>, v: &Value, mode: Mode, workspace: &str) -> AppResult<Outcome> {
    let t: In = serde_json::from_value(v.clone())?;
    let kind = t.kind.as_deref().unwrap_or("task");
    let workspace = t.workspace.as_deref().unwrap_or(workspace);
    tasks::check_workspace_name(workspace)?;
    let source = t.source.as_deref().unwrap_or(DEFAULT_SOURCE);
    let source_id = t.source_id.as_deref().unwrap_or(&t.id);
    let id = resolve(tx, Kind::Task, &t.id)?;
    let ours = first(
        tx,
        &format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1 AND invalid_at IS NULL"),
        [&id],
        Item::from_row,
    )?;

    let mut meta = match t.meta {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    if let Some(p) = &t.parent {
        meta.insert("task_id".into(), json!(resolve(tx, Kind::Task, p)?));
    }
    if let Some(a) = &t.assignee {
        meta.insert("assignee".into(), json!(a.trim_start_matches('@')));
    }
    let status = t.status.or_else(|| (kind == "task").then(|| "todo".into()));
    let now = Utc::now();
    let item = Item {
        id: id.clone(),
        kind: kind.into(),
        title: Some(tting_task_manager_scrub::scrub(t.title.trim())),
        body: t.body.as_deref().map(tting_task_manager_scrub::scrub),
        source: source.into(),
        source_id: source_id.into(),
        url: t.url,
        workspace: workspace.into(),
        project: t.project,
        done_at: t.done_at.or_else(|| {
            let closed = matches!(status.as_deref(), Some("done" | "canceled"));
            closed.then(|| t.updated_at.unwrap_or(now))
        }),
        status,
        priority_level: t.priority_level,
        priority: t.priority,
        due: t.due,
        tier: ours.as_ref().and_then(|o| o.tier.clone()),
        tags: t.tags,
        meta: tting_task_manager_scrub::scrub_value(&Value::Object(meta)),
        created_at: t.created_at.or(t.updated_at).or(Some(now)),
        updated_at: t.updated_at.or(t.created_at).or(Some(now)),
    };
    let outcome = match &ours {
        None => Outcome::Created,
        Some(o) if same(o, &item) => Outcome::Unchanged,
        Some(o) => newer(mode, t.updated_at, o.updated_at).unwrap_or(Outcome::Updated),
    };
    let write = matches!(outcome, Outcome::Created | Outcome::Updated);
    if write {
        put(tx, &item)?;
    }

    // 연결과 기록은 더하기만 하므로 겹쳐도 함께 넣는다
    let mut added = 0;
    for r in &t.refs {
        added += exec(
            tx,
            "INSERT INTO external_ref (item_id, rel, ref, url, title, created_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT DO NOTHING",
            params![id, r.rel, r.target, r.url, r.title, Ms(r.at.unwrap_or(now))],
        )?;
    }
    for a in &t.activity {
        added += exec(
            tx,
            "INSERT INTO item_activity (item_id, action, actor, origin, detail, at)
             SELECT ?1,?2,?3,?4,?5,?6
              WHERE NOT EXISTS (SELECT 1 FROM item_activity WHERE item_id = ?1 AND action = ?2 AND at = ?6)",
            params![
                id,
                a.action,
                a.actor.as_deref().unwrap_or(DEFAULT_SOURCE),
                a.origin,
                Json(if a.detail.is_object() { a.detail.clone() } else { json!({}) }),
                Ms(a.at),
            ],
        )?;
    }
    if let Some(d) = &t.decision {
        let sql = if write {
            "INSERT OR REPLACE INTO item_decisions (item_id, action, until, basis_status, reason, decided_at) VALUES (?1,?2,?3,?4,?5,?6)"
        } else {
            "INSERT OR IGNORE INTO item_decisions (item_id, action, until, basis_status, reason, decided_at) VALUES (?1,?2,?3,?4,?5,?6)"
        };
        let n = exec(
            tx,
            sql,
            params![
                id,
                d.action,
                d.until,
                d.basis_status,
                d.reason,
                Ms(d.at.unwrap_or(now))
            ],
        )?;
        added += if write { 0 } else { n };
    }
    if let Some(l) = &t.layout {
        layouts::put(tx, &id, l, write)?;
    }
    Ok(match outcome {
        Outcome::Unchanged if added > 0 && mode != Mode::AddOnly => Outcome::Updated,
        o => o,
    })
}

/// 시각을 뺀 내용이 같은가. 내보낼 때 비밀값이 가려졌을 수 있어 이쪽도 가린 글로 견준다.
fn same(ours: &Item, theirs: &Item) -> bool {
    let key = |i: &Item| {
        let mut v =
            tting_task_manager_scrub::scrub_value(&serde_json::to_value(i).unwrap_or_default());
        if let Value::Object(m) = &mut v {
            for k in ["tier", "created_at", "updated_at", "done_at"] {
                m.shift_remove(k);
            }
            if m["body"].as_str() == Some("") {
                m["body"] = Value::Null;
            }
        }
        v
    };
    key(ours) == key(theirs)
}

fn put(tx: &Transaction<'_>, i: &Item) -> AppResult<()> {
    exec(
        tx,
        "INSERT INTO items (id, kind, title, body, source, source_id, url, workspace, project, status, priority_level, priority, due, tier, tags, meta, created_at, updated_at, done_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
         ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, title = excluded.title, body = excluded.body, url = excluded.url,
           workspace = excluded.workspace, project = excluded.project, status = excluded.status, priority_level = excluded.priority_level,
           priority = excluded.priority, due = excluded.due, tags = excluded.tags, meta = excluded.meta,
           updated_at = excluded.updated_at, done_at = excluded.done_at, invalid_at = NULL",
        params![
            i.id, i.kind, i.title, i.body, i.source, i.source_id, i.url, i.workspace, i.project, i.status,
            i.priority_level, i.priority, i.due, i.tier, Json(&i.tags), Json(&i.meta), i.created_at.map(Ms),
            i.updated_at.map(Ms), i.done_at.map(Ms),
        ],
    )?;
    tasks::touched(tx, &i.id)
}
