//! 지식 후보 · 판정 기록 · 그래프 내보내기와 가져오기.
//! 그래프는 vault 문서에서 만들어지므로, 가져온 노드는 문서로, 관계는 그 문서의 `relations` 로 쓴다.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml::{Mapping, Value as Yaml};
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_base::ids::new_id;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{
    Batch, Kind, Mode, Outcome, Page, PageBuilder, Tally, local_id, newer, resolve, set_alias,
};
use tting_task_manager_vault::transfer::place;
use tting_task_manager_vault::write::{edit_frontmatter, slugify, upsert_doc};
use tting_task_manager_vault::{fm, okf};

use crate::memory::{self, CAND_COLS, Candidate, ReviewCtx, SHORT_DAYS};
use crate::{nodes, service};

const ROWS: i64 = 200;
const ORIGIN: &str = "import";
const CAND: &str = "cand:";
const NODE_KINDS: &str = "kind IN ('concept', 'tag', 'url', 'placeholder')";

pub fn page(c: &Connection, kind: Kind, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let mut row: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = PageBuilder::new(kind, budget);
    let (sql, read): (String, fn(&tting_task_manager_db::rusqlite::Row<'_>) -> _) = match kind {
        Kind::Knowledge => (
            format!("SELECT {CAND_COLS}, rowid AS n FROM knowledge_candidates"),
            candidate_record,
        ),
        Kind::KnowledgeJudgment => (
            "SELECT rowid AS n, * FROM truth_judgments".into(),
            judgment_record,
        ),
        Kind::KnowledgeConflict => (
            "SELECT rowid AS n, * FROM knowledge_checks".into(),
            conflict_record,
        ),
        k => {
            return Err(AppError::invalid(format!(
                "not a knowledge record: {}",
                k.name()
            )));
        }
    };
    let sql = format!("{sql} WHERE rowid > ?1 ORDER BY rowid LIMIT ?2");
    loop {
        let rows = all(c, &sql, (row, ROWS), |r| {
            Ok((r.get::<_, i64>("n")?, read(r)?))
        })?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, v) in rows {
            row = n;
            if !out.push(v) {
                return Ok(out.finish(Some(row.to_string())));
            }
        }
    }
}

type Row<'a> = tting_task_manager_db::rusqlite::Row<'a>;

fn candidate_record(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Value> {
    let c: Candidate = memory::cand_row(r)?;
    Ok(json!({
        "id": c.id, "title": c.title, "body": c.body, "type": c.typ, "vault": c.vault, "bundle": c.bundle,
        "topic": c.topic, "person": c.person, "fact_key": c.fact_key, "value": c.value, "qualifiers": c.qualifiers,
        "sources": c.sources, "relations": c.relations, "quote": c.quote, "status": c.status, "tier": c.tier,
        "origin": c.origin, "origin_ref": c.origin_ref, "doc": c.file_path, "urn_id": c.urn_id,
        "supersedes": c.supersedes, "links": c.links, "phenomenon_at": c.phenomenon_at, "created_at": c.created_at,
        "expires_at": c.expires_at, "decided_at": c.decided_at, "decided_by": c.decided_by,
    }))
}

fn judgment_record(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Value> {
    Ok(json!({
        "subject": r.get::<_, String>("subject")?, "verdict": r.get::<_, String>("verdict")?,
        "decided_by": r.get::<_, String>("decided_by")?, "reason": r.get::<_, Option<String>>("reason")?,
        "other": r.get::<_, Option<String>>("other")?, "at": r.time("at")?,
    }))
}

fn conflict_record(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Value> {
    Ok(json!({
        "a": r.get::<_, String>("a")?, "b": r.get::<_, String>("b")?, "verdict": r.get::<_, String>("verdict")?,
        "stage": r.get::<_, i64>("stage")?, "state": r.get::<_, String>("state")?,
        "reason": r.get::<_, Option<String>>("reason")?, "resolution": r.get::<_, Option<String>>("resolution")?,
        "confidence": r.get::<_, Option<f64>>("confidence")?, "created_at": r.time("created_at")?,
        "resolved_at": r.time_opt("resolved_at")?,
    }))
}

pub fn graph_page(ctx: &Ctx, kind: Kind, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let idx = service::index(ctx)?;
    let mut out = PageBuilder::new(kind, budget);
    let after = after.unwrap_or_default().to_string();
    if kind == Kind::GraphNode {
        let list = idx
            .graph
            .read(|c| nodes::query(c, &format!("{NODE_KINDS} AND key > ?1"), [&after]))?;
        for n in list {
            let tags = n.frontmatter.get("tags").cloned();
            let go_on = out.push(json!({
                "id": n.key, "kind": n.kind, "type": n.typ, "title": n.title.as_deref().unwrap_or(&n.key),
                "description": n.description, "vault": n.vault, "path": n.path, "urn_id": n.urn_id,
                "fact_key": n.fact_key, "status": n.status, "rank": n.rank, "tags": tags.filter(Value::is_array),
                "properties": n.frontmatter,
            }));
            if !go_on {
                return Ok(out.finish(Some(n.key)));
            }
        }
        return Ok(out.finish(None));
    }
    let row: i64 = after.parse().unwrap_or(0);
    let list = idx.graph.read(|c| {
        all(
            c,
            &format!(
                "SELECT rowid, src, dst, kind, rel, inferred FROM edges
                  WHERE rowid > ?1 AND kind IN ('rel', 'ref', 'source', 'tag') AND {} ORDER BY rowid",
                nodes::KNOWLEDGE_EDGE
            ),
            [row],
            |r| {
                let rel: String = r.get("rel")?;
                Ok((
                    r.get::<_, i64>("rowid")?,
                    json!({
                        "from": r.get::<_, String>("src")?, "to": r.get::<_, String>("dst")?,
                        "kind": r.get::<_, String>("kind")?, "rel": (!rel.is_empty()).then_some(rel),
                        "inferred": r.get::<_, bool>("inferred")?,
                    }),
                ))
            },
        )
    })?;
    for (n, v) in list {
        if !out.push(v) {
            return Ok(out.finish(Some(n.to_string())));
        }
    }
    Ok(out.finish(None))
}

#[derive(Deserialize)]
struct In {
    id: String,
    title: String,
    body: Option<String>,
    #[serde(rename = "type")]
    typ: Option<String>,
    vault: Option<String>,
    bundle: Option<String>,
    topic: Option<String>,
    person: Option<String>,
    fact_key: Option<String>,
    value: Option<String>,
    #[serde(default)]
    qualifiers: Value,
    #[serde(default)]
    sources: Value,
    #[serde(default)]
    relations: Value,
    quote: Option<String>,
    status: Option<String>,
    tier: Option<String>,
    origin: Option<String>,
    origin_ref: Option<String>,
    doc: Option<String>,
    urn_id: Option<String>,
    supersedes: Option<String>,
    links: Option<i64>,
    phenomenon_at: Option<DateTime<Utc>>,
    created_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    decided_at: Option<DateTime<Utc>>,
    decided_by: Option<String>,
}

/// 지금 있는 vault 와 이 묶음이 만드는 vault.
pub fn vaults(ctx: &Ctx, batch: &Batch) -> AppResult<BTreeSet<String>> {
    let mut out: BTreeSet<String> = ctx.config().vaults.keys().cloned().collect();
    batch.each(Kind::VaultDoc, |v| {
        out.extend(v["vault"].as_str().map(str::to_string));
        Ok(())
    })?;
    Ok(out)
}

/// 후보 하나. 파일이 없는 확정 지식은 후보로 넣고 `confirm` 에 남긴다: 부르는 쪽이 커밋한 뒤 [`confirm`] 을 부른다.
pub fn import(
    ctx: &Ctx,
    tx: &Transaction<'_>,
    v: &Value,
    mode: Mode,
    vaults: &BTreeSet<String>,
    to_confirm: &mut Vec<String>,
) -> AppResult<Outcome> {
    let k: In = serde_json::from_value(tting_task_manager_scrub::scrub_value(v))?;
    let cfg = ctx.config();
    let vault = match &k.vault {
        Some(v) if vaults.contains(v) => v.clone(),
        Some(v) => return Err(AppError::invalid(format!("vault {v} is not here"))),
        None => cfg
            .default_vault()
            .ok_or_else(|| AppError::invalid("no vault is configured"))?
            .to_string(),
    };
    let typ = k.typ.as_deref().unwrap_or("claim");
    let hash = memory::content_hash(typ, &k.title, k.fact_key.as_deref(), k.value.as_deref());
    let id = resolve(tx, Kind::Knowledge, &k.id)?;
    let ours: Option<(String, String, Option<DateTime<Utc>>, String)> = first(
        tx,
        "SELECT id, status, decided_at, body FROM knowledge_candidates
          WHERE id = ?1 OR (content_hash = ?2 AND vault = ?3 AND status IN ('candidate', 'disputed', 'confirmed'))
          ORDER BY id <> ?1 LIMIT 1",
        (&id, &hash, &vault),
        |r| Ok((r.get(0)?, r.get(1)?, r.time_opt("decided_at")?, r.get(3)?)),
    )?;
    let mut status = k.status.as_deref().unwrap_or("candidate");
    if let Some((have, at_status, decided, body)) = &ours {
        set_alias(tx, Kind::Knowledge, &k.id, have)?;
        let same =
            at_status == status && k.body.as_deref().unwrap_or_default().trim() == body.trim();
        if same || (*have != id && status == "candidate") {
            return Ok(Outcome::Unchanged);
        }
        // 사람이 이미 판단한 것은 같은 쪽의 더 새 판단으로만 바뀐다
        if let Some(keep) = newer(mode, k.decided_at.or(k.created_at), *decided) {
            return Ok(keep);
        }
    }
    let doc = k
        .doc
        .filter(|d| ctx.paths.vault_dir(&vault).join(d).is_file());
    let id = ours.as_ref().map_or(id, |o| o.0.clone());
    if status == "confirmed" && doc.is_none() {
        status = "candidate";
        to_confirm.push(id.clone());
    }
    let now = Utc::now();
    // 다른 컴퓨터에서 오는 동안 지났으면 확인할 시간을 새로 준다
    let expires = match status {
        "candidate" => Some(
            k.expires_at
                .filter(|t| *t > now)
                .unwrap_or(now + Duration::days(SHORT_DAYS)),
        ),
        _ => k.expires_at,
    };
    let array = |v: Value| if v.is_array() { v } else { json!([]) };
    let object = |v: Value| if v.is_object() { v } else { json!({}) };
    exec(
        tx,
        "INSERT OR REPLACE INTO knowledge_candidates (id, vault, bundle, type, title, body, topic, person, fact_key, value, qualifiers,
           phenomenon_at, sources, tier, status, links, content_hash, origin, origin_ref, expires_at, file_path, created_at, decided_at,
           decided_by, quote, urn_id, relations, supersedes)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28)",
        params![
            id, vault, k.bundle.as_deref().unwrap_or("knowledge"), typ, k.title, k.body.unwrap_or_default(), k.topic,
            k.person, k.fact_key, k.value, Json(object(k.qualifiers)), k.phenomenon_at.map(Ms), Json(array(k.sources)),
            k.tier.as_deref().unwrap_or("short"), status, k.links.unwrap_or(0), hash, k.origin.as_deref().unwrap_or(ORIGIN),
            k.origin_ref, expires.map(Ms), doc, Ms(k.created_at.unwrap_or(now)), k.decided_at.map(Ms), k.decided_by,
            k.quote, k.urn_id, Json(array(k.relations)), k.supersedes
        ],
    )?;
    Ok(if ours.is_some() {
        Outcome::Updated
    } else {
        Outcome::Created
    })
}

/// 파일 없이 들어온 확정 지식을 vault 문서로 쓴다.
pub async fn confirm(ctx: &Ctx, ids: &[String], tally: &mut Tally) -> AppResult<()> {
    let app = ctx.app_sqlite()?;
    for id in ids {
        let c = memory::get_candidate(app, id).await?;
        let at = c.decided_at.unwrap_or(c.created_at);
        let by = c.decided_by.clone().unwrap_or_else(|| ORIGIN.into());
        let rc = ReviewCtx {
            app,
            kg: None,
            vault_root: &ctx.paths.vault_root(),
            runtime_dir: &ctx.paths.runtime_dir(),
            verified_by: match by.as_str() {
                "auto" => memory::AUTO_VERIFIED_BY.into(),
                _ => by.clone(),
            },
            now_iso: tting_task_manager_vault::kst_iso(at),
            rewriter: None,
        };
        if let Err(e) = memory::review(&rc, id, "confirm").await {
            tally.add(Kind::Knowledge, id, Err(e));
            continue;
        }
        let id = id.clone();
        app.write(move |tx| {
            exec(
                tx,
                "UPDATE knowledge_candidates SET decided_by = ?2, decided_at = ?3 WHERE id = ?1",
                params![id, by, Ms(at)],
            )
        })
        .await?;
    }
    Ok(())
}

/// `cand:<id>` 안의 id 를 이 컴퓨터의 것으로 바꾼다.
fn subject(tx: &Transaction<'_>, s: &str) -> AppResult<String> {
    match s.strip_prefix(CAND) {
        Some(id) => Ok(format!("{CAND}{}", resolve(tx, Kind::Knowledge, id)?)),
        None => Ok(s.to_string()),
    }
}

fn at(v: &Value, k: &str) -> Option<DateTime<Utc>> {
    v[k].as_str().and_then(|s| s.parse().ok())
}

pub fn import_judgment(tx: &Transaction<'_>, v: &Value) -> AppResult<Outcome> {
    let s = |k: &str| v[k].as_str();
    let n = exec(
        tx,
        "INSERT INTO truth_judgments (subject, verdict, decided_by, reason, other, at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6
          WHERE NOT EXISTS (SELECT 1 FROM truth_judgments WHERE subject = ?1 AND verdict = ?2 AND at = ?6)",
        params![
            subject(tx, s("subject").unwrap_or_default())?, s("verdict"), s("decided_by"),
            s("reason").map(tting_task_manager_scrub::scrub), s("other").map(|o| subject(tx, o)).transpose()?,
            Ms(at(v, "at").unwrap_or_else(Utc::now)),
        ],
    )?;
    Ok(added(n))
}

pub fn import_conflict(tx: &Transaction<'_>, v: &Value) -> AppResult<Outcome> {
    let s = |k: &str| v[k].as_str();
    let n = exec(
        tx,
        "INSERT INTO knowledge_checks (id, a, b, verdict, stage, state, reason, resolution, confidence, created_at, resolved_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT (a, b) DO NOTHING",
        params![
            format!("chk_{}", new_id()), subject(tx, s("a").unwrap_or_default())?, subject(tx, s("b").unwrap_or_default())?,
            s("verdict"), v["stage"].as_i64(), s("state").unwrap_or("open"), s("reason").map(tting_task_manager_scrub::scrub),
            s("resolution"), v["confidence"].as_f64(), Ms(at(v, "created_at").unwrap_or_else(Utc::now)),
            at(v, "resolved_at").map(Ms),
        ],
    )?;
    Ok(added(n))
}

fn added(n: usize) -> Outcome {
    if n == 1 {
        Outcome::Created
    } else {
        Outcome::Unchanged
    }
}

/// vault 문서 하나. 그래프 id · URN · 문서 id · 경로 어느 것으로도 찾는다.
#[derive(Clone)]
struct Place {
    /// `<vault>/<경로>`
    path: String,
    urn: Option<String>,
    /// 관계와 URN 을 적을 머리말이 있다.
    front: bool,
}

struct Docs(HashMap<String, Place>);

impl Docs {
    fn read(ctx: &Ctx) -> Self {
        let mut m = HashMap::new();
        for n in tting_task_manager_vault::export_all(ctx).nodes {
            let (Some(path), "concept") = (n.path, n.kind.as_str()) else {
                continue;
            };
            let p = Place {
                path: path.clone(),
                urn: n.urn_id.clone(),
                front: n.frontmatter.as_object().is_some_and(|m| !m.is_empty()),
            };
            for k in [Some(n.key), n.urn_id, n.doc_id, Some(path)]
                .into_iter()
                .flatten()
            {
                m.entry(k).or_insert_with(|| p.clone());
            }
        }
        Self(m)
    }

    /// 시험 삼아 돌릴 때는 같은 묶음의 문서가 아직 파일로 없다.
    fn add_batch(&mut self, batch: &Batch) -> AppResult<()> {
        batch.each(Kind::VaultDoc, |v| {
            let s = |k: &str| v[k].as_str().unwrap_or_default();
            let path = format!("{}/{}", s("vault"), s("path"));
            let (front, _) = fm::split(s("text"));
            let get = |k: &str| front.map().and_then(|m| fm::get_str(m, k));
            let p = Place {
                path: path.clone(),
                urn: get("urn_id"),
                front: front.map().is_some(),
            };
            let key = s("path")
                .split_once('/')
                .map(|(bundle, rest)| format!("{}/{bundle}:{rest}", s("vault")));
            for k in [Some(path), key, get("urn_id"), get("id")]
                .into_iter()
                .flatten()
            {
                self.0.entry(k).or_insert_with(|| p.clone());
            }
            Ok(())
        })
    }

    /// 남의 id 로 만든 문서는 머리말 `id` 가 [`local_id`] 다.
    fn find(&self, id: &str) -> Option<&Place> {
        self.0
            .get(id)
            .or_else(|| self.0.get(&local_id(Kind::GraphNode, id)))
    }
}

/// 노드는 문서로, 관계는 출발 문서의 `relations` 로 쓴다. vault 문서를 먼저 넣은 뒤 부른다.
pub fn import_graph(ctx: &Ctx, batch: &Batch, dry_run: bool) -> AppResult<Tally> {
    let mut tally = Tally::default();
    if !batch.has(Kind::GraphNode) && !batch.has(Kind::GraphEdge) {
        return Ok(tally);
    }
    let mut docs = Docs::read(ctx);
    if dry_run {
        docs.add_batch(batch)?;
    }
    let mut touched = BTreeSet::new();
    batch.each(Kind::GraphNode, |v| {
        let id = v["id"].as_str().unwrap_or_default();
        let concept = v["kind"].as_str().is_none_or(|k| k == "concept");
        let r = match concept {
            true => node(ctx, &mut docs, &v, dry_run),
            false => Ok(Outcome::Unchanged),
        };
        if matches!(r, Ok(Outcome::Created))
            && let Some(p) = docs.find(id)
        {
            touched.extend(p.path.split('/').next().map(str::to_string));
        }
        tally.add(Kind::GraphNode, id, r);
        Ok(())
    })?;
    // 문서마다 한 번만 고치도록 모은다
    let mut adds: BTreeMap<String, Vec<(String, Place)>> = BTreeMap::new();
    batch.each(Kind::GraphEdge, |v| {
        let s = |k: &str| v[k].as_str().unwrap_or_default();
        let rel = v["rel"].as_str().unwrap_or("related");
        let made = v["kind"].as_str().is_some_and(|k| k != "rel") || v["inferred"] == true;
        let r = if made {
            Ok(Outcome::Unchanged)
        } else {
            edge(ctx, &docs, s("from"), s("to"), rel, &mut adds)
        };
        let name = format!("{} {rel} {}", s("from"), s("to"));
        tally.add(Kind::GraphEdge, &name, r);
        Ok(())
    })?;
    if dry_run {
        return Ok(tally);
    }
    let root = ctx.paths.vault_root();
    for (from, list) in adds {
        let mut rels = Vec::new();
        for (rel, to) in list {
            rels.push(json!({"rel": rel, "to": urn_of(&root, &to)?}));
        }
        edit_frontmatter(&root, &from, |m| {
            let key = Yaml::String("relations".into());
            let mut all = m
                .get(&key)
                .and_then(Yaml::as_sequence)
                .cloned()
                .unwrap_or_default();
            all.extend(rels.iter().map(yaml));
            m.insert(key, Yaml::Sequence(all));
        })?;
        touched.extend(from.split('/').next().map(str::to_string));
    }
    tting_task_manager_vault::transfer::refresh(ctx, &touched)?;
    Ok(tally)
}

fn yaml(v: &Value) -> Yaml {
    serde_yaml::to_value(v).unwrap_or(Yaml::Null)
}

fn node(ctx: &Ctx, docs: &mut Docs, v: &Value, dry_run: bool) -> AppResult<Outcome> {
    let v = &tting_task_manager_scrub::scrub_value(v);
    let s = |k: &str| v[k].as_str().filter(|t| !t.trim().is_empty());
    let id = s("id").unwrap_or_default();
    let known = [Some(id), s("urn_id"), s("path")]
        .into_iter()
        .flatten()
        .any(|k| docs.find(k).is_some());
    if known {
        return Ok(Outcome::Unchanged);
    }
    let (title, typ) = (s("title").unwrap_or(id), s("type").unwrap_or("entity"));
    let mut front = match &v["properties"] {
        p @ Value::Object(_) => fm::from_json(p),
        _ => Mapping::new(),
    };
    let mut set = |k: &str, x: Value, keep: bool| {
        let key = Yaml::String(k.into());
        if !(keep && front.contains_key(&key)) {
            front.insert(key, yaml(&x));
        }
    };
    let doc_id = local_id(Kind::GraphNode, id);
    let urn = s("urn_id").map_or_else(|| urn_id(typ, id), str::to_string);
    set("type", json!(typ), false);
    set("id", json!(doc_id), true);
    set("urn_id", json!(urn), false);
    set("title", json!(title), false);
    for k in ["description", "fact_key", "status", "rank"] {
        if let Some(x) = s(k) {
            set(k, json!(x), false);
        }
    }
    if v["tags"].is_array() {
        set("tags", v["tags"].clone(), false);
    }
    set("status", json!("stable"), true);
    let by = json!({"by": tting_task_manager_vault::generated_by(), "at": tting_task_manager_vault::now_kst()});
    set("generated", by, true);

    let (vault, rel) = match s("path").and_then(|p| p.split_once('/')) {
        // 다른 tting-task-manager 의 노드는 같은 자리에 두어 관계가 그대로 맞는다
        Some((vault, rel)) => (vault.to_string(), rel.to_string()),
        None => new_place(ctx, docs, s("vault"), s("topic"), title)?,
    };
    place(ctx, &vault, &rel)?;
    if !dry_run {
        let body = s("body").or_else(|| s("description")).unwrap_or(title);
        let body = format!("{}\n", body.trim());
        upsert_doc(&ctx.paths.vault_root(), &vault, &rel, &front, &body)?;
    }
    let p = Place {
        path: format!("{vault}/{rel}"),
        urn: Some(urn.clone()),
        front: true,
    };
    for k in [id, urn.as_str(), doc_id.as_str(), p.path.as_str()] {
        docs.0.insert(k.to_string(), p.clone());
    }
    Ok(Outcome::Created)
}

/// 새 노드 문서의 자리 `knowledge/<topic>/<제목>.md`. 이름이 겹치면 번호를 붙인다.
fn new_place(
    ctx: &Ctx,
    docs: &Docs,
    vault: Option<&str>,
    topic: Option<&str>,
    title: &str,
) -> AppResult<(String, String)> {
    let cfg = ctx.config();
    let vault = vault
        .or_else(|| cfg.default_vault())
        .ok_or_else(|| AppError::invalid("no vault is configured"))?;
    let named = |s: &str, or: &str| match slugify(s) {
        n if n.is_empty() => or.to_string(),
        n => n,
    };
    let dir = named(topic.unwrap_or_default(), "imported");
    let slug = named(title, "node");
    let mut rel = format!("knowledge/{dir}/{slug}.md");
    let mut n = 2;
    while docs.0.contains_key(&format!("{vault}/{rel}"))
        || ctx.paths.vault_dir(vault).join(&rel).exists()
    {
        rel = format!("knowledge/{dir}/{slug}-{n}.md");
        n += 1;
    }
    Ok((vault.to_string(), rel))
}

fn edge(
    ctx: &Ctx,
    docs: &Docs,
    from: &str,
    to: &str,
    rel: &str,
    adds: &mut BTreeMap<String, Vec<(String, Place)>>,
) -> AppResult<Outcome> {
    let end = |k: &str| {
        docs.find(k)
            .ok_or_else(|| AppError::invalid(format!("node {k} is not here")))
    };
    let (from, to) = (end(from)?, end(to)?);
    if from.path == to.path {
        return Err(AppError::invalid("`from` and `to` are the same document"));
    }
    if let Some(p) = [from, to].into_iter().find(|p| !p.front) {
        return Err(AppError::invalid(format!(
            "{} has no front matter to write the relation in",
            p.path
        )));
    }
    let queued = adds.entry(from.path.clone()).or_default();
    // 시험 삼아 돌릴 때는 새 노드의 파일이 없다
    let text = std::fs::read_to_string(ctx.paths.vault_root().join(&from.path)).unwrap_or_default();
    if queued.iter().any(|(r, p)| r == rel && p.path == to.path)
        || has_relation(&text, from, to, rel)
    {
        return Ok(Outcome::Unchanged);
    }
    queued.push((rel.to_string(), to.clone()));
    Ok(Outcome::Created)
}

/// 다른 vault 의 문서도 가리킬 수 있게 URN 으로 잇는다. 없는 문서에는 달아 준다.
fn urn_of(root: &Path, to: &Place) -> AppResult<String> {
    if let Some(u) = &to.urn {
        return Ok(u.clone());
    }
    let urn = urn_id("entity", &to.path);
    edit_frontmatter(root, &to.path, |m| {
        m.entry(Yaml::String("urn_id".into()))
            .or_insert_with(|| Yaml::String(urn.clone()));
    })?;
    Ok(urn)
}

fn has_relation(text: &str, from: &Place, to: &Place, rel: &str) -> bool {
    let (front, _) = fm::split(text);
    let Some(list) = front
        .map()
        .and_then(|m| fm::get(m, "relations"))
        .and_then(Yaml::as_sequence)
    else {
        return false;
    };
    let (vault, inner) = from.path.split_once('/').unwrap_or_default();
    list.iter().filter_map(Yaml::as_mapping).any(|m| {
        let target = fm::get_str(m, "to").unwrap_or_default();
        let here = okf::resolve(okf::parent_dir(inner), &target).map(|p| format!("{vault}/{p}"));
        fm::get_str(m, "rel").as_deref() == Some(rel)
            && (Some(&target) == to.urn.as_ref() || here.as_ref() == Some(&to.path))
    })
}
