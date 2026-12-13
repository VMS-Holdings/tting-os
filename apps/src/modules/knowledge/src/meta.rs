//! 0원 복구 메타 — `judgments.jsonl` · `entity-links.jsonl` · reaccumulate 관계 재적재.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::cq1::issue_keys;
use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, judge_qualifier_compatibility};

pub const SEMANTIC_MIN: f64 = 0.86;
const SEMANTIC_TOP: i64 = 3;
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
        tracing::warn!(error = %e, "judgments.jsonl 기록 실패");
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
    pub vectors: usize,
}

/// `kg export-meta` — 원자적 덤프.
pub async fn export_meta(
    app: Option<&PgPool>,
    kg: &PgPool,
    runtime_dir: &Path,
) -> AppResult<MetaReport> {
    let mut rep = MetaReport::default();
    if let Some(app) = app {
        let rows: Vec<(i64, String, String, String, Option<String>, Option<String>, DateTime<Utc>)> =
            sqlx::query_as("SELECT id, subject, verdict, decided_by, reason, other, at FROM truth_judgments ORDER BY id").fetch_all(app).await.map_err(db_err)?;
        let v: Vec<Value> = rows.into_iter().map(|(id, s, v, b, r, o, at)| json!({"id": id, "subject": s, "verdict": v, "decided_by": b, "reason": r, "other": o, "at": at})).collect();
        rep.judgments = v.len();
        write_lines(&judgments_path(runtime_dir), &v)?;
    }
    let rels: Vec<String> = LINK_RELS.iter().map(|s| s.to_string()).collect();
    let rows: Vec<(String, String, String, bool, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT e.src, e.dst, e.rel, e.inferred, e.origin, s.urn_id, d.urn_id FROM edges e
         JOIN nodes s ON s.key = e.src JOIN nodes d ON d.key = e.dst
         WHERE e.kind = 'rel' AND e.rel = ANY($1) AND (e.origin = 'reaccumulate' OR NOT e.inferred) ORDER BY e.src, e.dst, e.rel",
    )
    .bind(&rels)
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let v: Vec<Value> = rows
        .into_iter()
        .map(|(s, d, r, i, o, su, du)| json!({"src": s, "dst": d, "rel": r, "inferred": i, "origin": o, "src_urn": su, "dst_urn": du}))
        .collect();
    rep.entity_links = v.len();
    write_lines(&entity_links_path(runtime_dir), &v)?;
    Ok(rep)
}

/// entity-links.jsonl 의 reaccumulate 간선 복원 (키가 바뀌었으면 urn 으로 다시 찾는다).
pub async fn restore_entity_links(kg: &PgPool, runtime_dir: &Path) -> AppResult<usize> {
    let lines = read_lines(&entity_links_path(runtime_dir));
    let urns: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT urn_id, key FROM nodes WHERE urn_id IS NOT NULL AND kind = 'concept'",
    )
    .fetch_all(kg)
    .await
    .map_err(db_err)?
    .into_iter()
    .collect();
    let keys: BTreeSet<String> = sqlx::query_scalar::<_, String>("SELECT key FROM nodes")
        .fetch_all(kg)
        .await
        .map_err(db_err)?
        .into_iter()
        .collect();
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
        rows.push(json!({"src": s, "dst": d, "rel": l.get("rel")}));
    }
    insert_reaccumulated(kg, &rows, false).await
}

async fn insert_reaccumulated(kg: &PgPool, rows: &[Value], replace: bool) -> AppResult<usize> {
    let mut tx = kg.begin().await.map_err(db_err)?;
    if replace {
        sqlx::query("DELETE FROM edges WHERE origin = 'reaccumulate'")
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    let mut n = 0;
    for chunk in rows.chunks(1000) {
        let r = sqlx::query(
            "INSERT INTO edges (src, dst, kind, rel, inferred, origin)
             SELECT x.src, x.dst, 'rel', x.rel, true, 'reaccumulate' FROM jsonb_to_recordset($1) AS x(src text, dst text, rel text)
             WHERE EXISTS (SELECT 1 FROM nodes WHERE key = x.src) AND EXISTS (SELECT 1 FROM nodes WHERE key = x.dst) AND x.src <> x.dst
             ON CONFLICT (src, dst, kind, rel) DO NOTHING",
        )
        .bind(Value::Array(chunk.to_vec()))
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        n += r.rows_affected() as usize;
    }
    tx.commit().await.map_err(db_err)?;
    Ok(n)
}

/// `judgments.jsonl` → truth_judgments (표가 비었을 때만, 0원 복원).
pub async fn restore_judgments(app: &PgPool, runtime_dir: &Path) -> AppResult<usize> {
    let have: i64 = sqlx::query_scalar("SELECT count(*) FROM truth_judgments")
        .fetch_one(app)
        .await
        .map_err(db_err)?;
    if have > 0 {
        return Ok(0);
    }
    let lines = read_lines(&judgments_path(runtime_dir));
    let mut n = 0;
    let mut seen = BTreeSet::new();
    for l in lines {
        let key = (
            l.get("subject").cloned(),
            l.get("verdict").cloned(),
            l.get("at").cloned(),
        )
            .clone();
        if !seen.insert(format!("{key:?}")) {
            continue;
        }
        let at = l
            .get("at")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
            .unwrap_or_else(Utc::now);
        let r = sqlx::query("INSERT INTO truth_judgments (subject, verdict, decided_by, reason, other, at) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(l.get("subject").and_then(Value::as_str))
            .bind(l.get("verdict").and_then(Value::as_str))
            .bind(l.get("decided_by").and_then(Value::as_str).unwrap_or("restore"))
            .bind(l.get("reason").and_then(Value::as_str))
            .bind(l.get("other").and_then(Value::as_str))
            .bind(at)
            .execute(app)
            .await;
        if r.is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReaccReport {
    pub issue_key_edges: usize,
    pub supersede_edges: usize,
    pub semantic_edges: usize,
    pub inserted: usize,
    pub promoted_runs: usize,
}

/// 공유 이슈키 → same_work_as/derived_from · 같은 fact_key+호환 env 시간순 supersedes · 코사인 ≥ 0.86 Top-3 related.
pub async fn reaccumulate(kg: &PgPool, tbox: &TBox) -> AppResult<ReaccReport> {
    #[derive(sqlx::FromRow)]
    struct Rw {
        key: String,
        #[sqlx(rename = "type")]
        typ: Option<String>,
        title: Option<String>,
        description: Option<String>,
        fact_key: Option<String>,
        qualifiers: Value,
        ts: Option<DateTime<Utc>>,
        urls: Vec<String>,
    }
    let rows: Vec<Rw> = sqlx::query_as(
        "SELECT n.key, n.type, n.title, n.description, n.fact_key, n.qualifiers, COALESCE(n.phenomenon_at, n.result_at) AS ts,
                COALESCE(array_agg(e.dst) FILTER (WHERE e.dst IS NOT NULL), '{}') AS urls
         FROM nodes n LEFT JOIN edges e ON e.src = n.key AND e.kind = 'source'
         WHERE n.kind = 'concept' GROUP BY n.key ORDER BY n.key",
    )
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let mut rep = ReaccReport::default();
    let mut out: BTreeSet<(String, String, String)> = BTreeSet::new();
    // 1) 공유 이슈 키
    let mut by_key: BTreeMap<String, Vec<&Rw>> = BTreeMap::new();
    for r in &rows {
        let text = format!(
            "{} {} {}",
            r.title.as_deref().unwrap_or(""),
            r.description.as_deref().unwrap_or(""),
            r.urls.join(" ")
        );
        for k in issue_keys(&text) {
            by_key.entry(k).or_default().push(r);
        }
    }
    for group in by_key.values().filter(|g| g.len() >= 2) {
        let ep: Vec<&&Rw> = group
            .iter()
            .filter(|r| r.typ.as_deref().is_some_and(|t| tbox.is_episode(t)))
            .collect();
        let cl: Vec<&&Rw> = group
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
    let mut by_fact: BTreeMap<&str, Vec<&Rw>> = BTreeMap::new();
    for r in &rows {
        if let Some(f) = r.fact_key.as_deref() {
            by_fact.entry(f).or_default().push(r);
        }
    }
    let before = out.len();
    for group in by_fact.values_mut() {
        group.sort_by_key(|r| r.ts);
        for (i, newer) in group.iter().enumerate() {
            // 바로 앞의 호환 진술 하나를 대체
            if let Some(older) = group[..i].iter().rev().find(|o| {
                o.ts.is_some()
                    && newer.ts > o.ts
                    && judge_qualifier_compatibility(&o.qualifiers, &newer.qualifiers)
                        == QualCompat::Same
            }) {
                out.insert((newer.key.clone(), older.key.clone(), "supersedes".into()));
                out.insert((older.key.clone(), newer.key.clone(), "superseded_by".into()));
            }
        }
    }
    rep.supersede_edges = out.len() - before;
    // 3) 시맨틱 related
    let model: Option<String> = sqlx::query_scalar(
        "SELECT model FROM kg_embeddings GROUP BY model ORDER BY count(*) DESC LIMIT 1",
    )
    .fetch_optional(kg)
    .await
    .map_err(db_err)?;
    if let Some(m) = model {
        let pairs: Vec<(String, String)> = sqlx::query_as(
            "SELECT a.node_key, b.node_key FROM kg_embeddings a
             CROSS JOIN LATERAL (SELECT node_key, vector FROM kg_embeddings b WHERE b.model = a.model AND b.node_key <> a.node_key AND b.index_tier = 'hot'
                                 ORDER BY b.vector <=> a.vector LIMIT $2) b
             WHERE a.model = $1 AND a.index_tier = 'hot' AND 1 - (a.vector <=> b.vector) >= $3",
        )
        .bind(&m)
        .bind(SEMANTIC_TOP)
        .bind(SEMANTIC_MIN)
        .fetch_all(kg)
        .await
        .map_err(db_err)?;
        let before = out.len();
        for (a, b) in pairs {
            out.insert((a.clone(), b.clone(), "related".into()));
            out.insert((b, a, "related".into()));
        }
        rep.semantic_edges = out.len() - before;
    }
    let rows: Vec<Value> = out
        .iter()
        .map(|(s, d, r)| json!({"src": s, "dst": d, "rel": r}))
        .collect();
    rep.inserted = insert_reaccumulated(kg, &rows, true).await?;
    Ok(rep)
}
