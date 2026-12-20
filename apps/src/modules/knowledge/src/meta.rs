//! 0원 복구 메타 — `judgments.jsonl` · `entity-links.jsonl` · reaccumulate 관계 재적재.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Ms, Store, db_err};
use tting_task_manager_index::{IndexSet, Indexes};

use crate::cq1::issue_keys;
use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, judge_qualifier_compatibility};

pub const SEMANTIC_MIN: f64 = 0.86;
const SEMANTIC_TOP: usize = 3;
/// 엔티티 링크로 남기는 관계.
const LINK_RELS: [&str; 6] = [
    "same_work_as",
    "supersedes",
    "superseded_by",
    "duplicate_of",
    "derived_from",
    "related",
];

pub fn judgments_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("judgments.jsonl")
}

pub fn entity_links_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("entity-links.jsonl")
}

/// 판정 1건 추가 (append-only). 실패해도 판정은 DB 에 남는다.
pub fn append_judgment(runtime_dir: &Path, row: &Value) {
    let _ = std::fs::create_dir_all(runtime_dir);
    let r = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(judgments_path(runtime_dir))
        .and_then(|mut f| writeln!(f, "{row}"));
    if let Err(e) = r {
        tracing::warn!(error = %e, "judgments.jsonl append failed");
    }
}

fn write_lines(path: &Path, rows: &[Value]) -> AppResult<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    let tmp = path.with_extension("jsonl.tmp");
    let mut s = String::new();
    for r in rows {
        s.push_str(&r.to_string());
        s.push('\n');
    }
    std::fs::write(&tmp, s).map_err(AppError::internal)?;
    std::fs::rename(&tmp, path).map_err(AppError::internal)
}

pub fn read_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MetaReport {
    pub judgments: usize,
    pub entity_links: usize,
}

/// `kg export-meta` — 원자적 덤프.
pub async fn export_meta(
    app: Option<&Store>,
    kg: &Indexes,
    runtime_dir: &Path,
) -> AppResult<MetaReport> {
    let mut rep = MetaReport::default();
    if let Some(app) = app {
        let v: Vec<Value> = app
            .read(|c| {
                let mut st = c
                    .prepare("SELECT id, subject, verdict, decided_by, reason, other, at FROM truth_judgments ORDER BY id")
                    .map_err(db_err)?;
                let rows = st
                    .query_map([], |r| {
                        Ok(json!({
                            "id": r.get::<_, i64>(0)?, "subject": r.get::<_, String>(1)?, "verdict": r.get::<_, String>(2)?,
                            "decided_by": r.get::<_, String>(3)?, "reason": r.get::<_, Option<String>>(4)?,
                            "other": r.get::<_, Option<String>>(5)?, "at": r.get::<_, Ms>(6)?.0,
                        }))
                    })
                    .map_err(db_err)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
            })
            .await?;
        rep.judgments = v.len();
        write_lines(&judgments_path(runtime_dir), &v)?;
    }
    let rels = serde_json::to_string(&LINK_RELS)?;
    let v: Vec<Value> = kg.graph.read(|c| {
        let mut st = c
            .prepare(
                "SELECT e.src, e.dst, e.rel, e.inferred, e.origin, json_extract(s.attrs, '$.urn_id'), json_extract(d.attrs, '$.urn_id')
                   FROM edges e JOIN nodes s ON s.key = e.src JOIN nodes d ON d.key = e.dst
                  WHERE e.kind = 'rel' AND e.rel IN (SELECT value FROM json_each(?1))
                    AND (e.origin = 'reaccumulate' OR (NOT e.inferred AND e.origin <> 'outbox'))
                  ORDER BY e.src, e.dst, e.rel",
            )
            .map_err(db_err)?;
        let rows = st
            .query_map([&rels], |r| {
                Ok(json!({
                    "src": r.get::<_, String>(0)?, "dst": r.get::<_, String>(1)?, "rel": r.get::<_, String>(2)?,
                    "inferred": r.get::<_, bool>(3)?, "origin": r.get::<_, String>(4)?,
                    "src_urn": r.get::<_, Option<String>>(5)?, "dst_urn": r.get::<_, Option<String>>(6)?,
                }))
            })
            .map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    })?;
    rep.entity_links = v.len();
    write_lines(&entity_links_path(runtime_dir), &v)?;
    Ok(rep)
}

/// entity-links.jsonl 의 reaccumulate 간선 복원 (키가 바뀌었으면 urn 으로 다시 찾는다).
pub fn restore_entity_links(kg: &Indexes, runtime_dir: &Path) -> AppResult<usize> {
    let lines = read_lines(&entity_links_path(runtime_dir));
    let concepts = crate::nodes::of_kind(&kg.graph, "concept")?;
    let urns: HashMap<String, String> = concepts
        .iter()
        .filter_map(|n| n.urn_id.clone().map(|u| (u, n.key.clone())))
        .collect();
    let keys: BTreeSet<String> = kg.graph.read(|c| {
        let mut st = c
            .prepare(&format!(
                "SELECT key FROM nodes WHERE {}",
                crate::nodes::KNOWLEDGE_NODE
            ))
            .map_err(db_err)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(db_err)?;
        rows.collect::<Result<_, _>>().map_err(db_err)
    })?;
    let resolve = |k: Option<&str>, u: Option<&str>| -> Option<String> {
        if let Some(k) = k.filter(|k| keys.contains(*k)) {
            return Some(k.to_string());
        }
        u.and_then(|u| urns.get(u)).cloned()
    };
    let mut rows = Vec::new();
    for l in lines
        .iter()
        .filter(|l| l.get("origin").and_then(Value::as_str) == Some("reaccumulate"))
    {
        let (Some(s), Some(d)) = (
            resolve(
                l.get("src").and_then(Value::as_str),
                l.get("src_urn").and_then(Value::as_str),
            ),
            resolve(
                l.get("dst").and_then(Value::as_str),
                l.get("dst_urn").and_then(Value::as_str),
            ),
        ) else {
            continue;
        };
        let rel = l.get("rel").and_then(Value::as_str).unwrap_or_default();
        rows.push((s, d, rel.to_string()));
    }
    insert_reaccumulated(kg, &rows, false)
}

fn insert_reaccumulated(
    kg: &Indexes,
    rows: &[(String, String, String)],
    replace: bool,
) -> AppResult<usize> {
    kg.graph.write(|tx| {
        if replace {
            tx.execute("DELETE FROM edges WHERE origin = 'reaccumulate'", [])
                .map_err(db_err)?;
        }
        let mut st = tx
            .prepare_cached(
                "INSERT INTO edges (src, dst, kind, rel, inferred, origin)
                 SELECT ?1, ?2, 'rel', ?3, 1, 'reaccumulate'
                  WHERE ?1 <> ?2
                    AND EXISTS (SELECT 1 FROM nodes WHERE key = ?1 AND json_extract(attrs, '$.index_source') IS NULL)
                    AND EXISTS (SELECT 1 FROM nodes WHERE key = ?2 AND json_extract(attrs, '$.index_source') IS NULL)
                 ON CONFLICT (src, dst, kind, rel) DO NOTHING",
            )
            .map_err(db_err)?;
        let mut n = 0;
        for (s, d, r) in rows {
            n += st.execute(params![s, d, r]).map_err(db_err)?;
        }
        Ok(n)
    })
}

/// `judgments.jsonl` → truth_judgments (표가 비었을 때만, 0원 복원).
pub async fn restore_judgments(app: &Store, runtime_dir: &Path) -> AppResult<usize> {
    let lines = read_lines(&judgments_path(runtime_dir));
    app.write(move |tx| {
        let have: i64 = tx
            .query_row("SELECT count(*) FROM truth_judgments", [], |r| r.get(0))
            .map_err(db_err)?;
        if have > 0 {
            return Ok(0);
        }
        let mut n = 0;
        let mut seen = BTreeSet::new();
        for l in lines {
            let key = (l.get("subject"), l.get("verdict"), l.get("at"));
            if !seen.insert(format!("{key:?}")) {
                continue;
            }
            let at = l
                .get("at")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<DateTime<Utc>>().ok())
                .unwrap_or_else(Utc::now);
            n += tx
                .execute(
                    "INSERT INTO truth_judgments (subject, verdict, decided_by, reason, other, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        l.get("subject").and_then(Value::as_str),
                        l.get("verdict").and_then(Value::as_str),
                        l.get("decided_by").and_then(Value::as_str).unwrap_or("restore"),
                        l.get("reason").and_then(Value::as_str),
                        l.get("other").and_then(Value::as_str),
                        Ms(at)
                    ],
                )
                .map_err(db_err)?;
        }
        Ok(n)
    })
    .await
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReaccReport {
    pub issue_key_edges: usize,
    pub supersede_edges: usize,
    pub semantic_edges: usize,
    pub inserted: usize,
}

/// 공유 이슈키 → same_work_as/derived_from · 같은 fact_key+호환 env 시간순 supersedes · 코사인 ≥ 0.86 Top-3 related.
pub fn reaccumulate(set: &IndexSet, kg: &Indexes, tbox: &TBox) -> AppResult<ReaccReport> {
    let rows = crate::nodes::of_kind(&kg.graph, "concept")?;
    let mut urls: HashMap<String, Vec<String>> = HashMap::new();
    for e in crate::nodes::edges(&kg.graph, &["source"])? {
        urls.entry(e.src).or_default().push(e.dst);
    }
    let mut rep = ReaccReport::default();
    let mut out: BTreeSet<(String, String, String)> = BTreeSet::new();
    // 1) 공유 이슈 키
    let mut by_key: BTreeMap<String, Vec<&crate::nodes::KgNode>> = BTreeMap::new();
    for r in &rows {
        let text = format!(
            "{} {} {}",
            r.title.as_deref().unwrap_or(""),
            r.description.as_deref().unwrap_or(""),
            urls.get(&r.key).map(|u| u.join(" ")).unwrap_or_default()
        );
        for k in issue_keys(&text) {
            by_key.entry(k).or_default().push(r);
        }
    }
    for group in by_key.values().filter(|g| g.len() >= 2) {
        let ep: Vec<_> = group
            .iter()
            .filter(|r| r.typ.as_deref().is_some_and(|t| tbox.is_episode(t)))
            .collect();
        let cl: Vec<_> = group
            .iter()
            .filter(|r| r.typ.as_deref().is_some_and(|t| tbox.is_claim(t)))
            .collect();
        for a in &ep {
            for b in &ep {
                if a.key != b.key {
                    out.insert((a.key.clone(), b.key.clone(), "same_work_as".into()));
                }
            }
        }
        for c in &cl {
            for e in &ep {
                out.insert((c.key.clone(), e.key.clone(), "derived_from".into()));
            }
        }
    }
    rep.issue_key_edges = out.len();
    // 2) 같은 fact_key + 호환 qualifiers → 시간순 supersedes
    let mut by_fact: BTreeMap<&str, Vec<&crate::nodes::KgNode>> = BTreeMap::new();
    for r in &rows {
        if let Some(f) = r.fact_key.as_deref() {
            by_fact.entry(f).or_default().push(r);
        }
    }
    let before = out.len();
    for group in by_fact.values_mut() {
        group.sort_by_key(|r| r.ts());
        for (i, newer) in group.iter().enumerate() {
            // 바로 앞의 호환 진술 하나를 대체
            if let Some(older) = group[..i].iter().rev().find(|o| {
                o.ts().is_some()
                    && newer.ts() > o.ts()
                    && judge_qualifier_compatibility(&o.qualifiers, &newer.qualifiers)
                        == QualCompat::Same
            }) {
                out.insert((newer.key.clone(), older.key.clone(), "supersedes".into()));
                out.insert((older.key.clone(), newer.key.clone(), "superseded_by".into()));
            }
        }
    }
    rep.supersede_edges = out.len() - before;
    // 3) 시맨틱 related: hot 개념마다 벡터 색인의 가까운 hot 개념
    if let Some(model) = set.embedding_model() {
        let hot: BTreeSet<&str> = rows
            .iter()
            .filter(|r| r.index_tier == "hot")
            .map(|r| r.key.as_str())
            .collect();
        let before = out.len();
        for r in rows.iter().filter(|r| hot.contains(r.key.as_str())) {
            let Some(v) = r
                .embed_text_hash
                .as_deref()
                .map(|h| set.cache().get(model, h))
                .transpose()?
                .flatten()
            else {
                continue;
            };
            for (b, sim) in kg
                .vectors
                .nearest(&v, SEMANTIC_TOP + 1)?
                .into_iter()
                .filter(|(b, _)| b != &r.key && hot.contains(b.as_str()))
                .take(SEMANTIC_TOP)
            {
                if f64::from(sim) >= SEMANTIC_MIN {
                    out.insert((r.key.clone(), b.clone(), "related".into()));
                    out.insert((b, r.key.clone(), "related".into()));
                }
            }
        }
        rep.semantic_edges = out.len() - before;
    }
    let rows: Vec<(String, String, String)> = out.into_iter().collect();
    rep.inserted = insert_reaccumulated(kg, &rows, true)?;
    Ok(rep)
}
