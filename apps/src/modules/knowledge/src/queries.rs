//! CQ-2 `get_team_memory` · CQ-3 `trace_history` · `memory_health` · 그래프/노드 보기.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, Store, db_err};
use tting_task_manager_index::{Dir, Edge, GraphView, IndexSet, Indexes, Layer};
use tting_task_manager_search::trgm;

use crate::nodes::{self, KgEdge, KgNode};
use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, env_compatible, judge_qualifier_compatibility};

/// CQ-3 계보에 쓰는 관계.
const LINEAGE_RELS: [&str; 10] = [
    "supersedes",
    "superseded_by",
    "same_work_as",
    "derived_from",
    "produced_by",
    "caused_by",
    "follow_up_of",
    "occurred_in",
    "subtask_of",
    "duplicate_of",
];
const TEAM_MEMORY_SCAN: usize = 300;
const CANDIDATES_SCAN: usize = 50;
const TITLE_SIMILAR: f64 = 0.15;
const WORD_SIMILAR: f64 = 0.4;
const GRAPH_TITLE_SIMILAR: f64 = 0.1;
const GRAPH_MAX_NODES: usize = 3000;
const NEIGHBORS_MAX: usize = 200;
const HUBS: usize = 10;

/// audience 별 허용 vault. personal = 전부(None), team/external = 개인 vault 차단.
pub fn allowed_vaults(cfg: &Config, audience: &str) -> Option<Vec<String>> {
    if audience == "personal" {
        return None;
    }
    Some(
        cfg.vaults
            .iter()
            .filter(|(_, v)| !v.personal)
            .map(|(k, _)| k.clone())
            .collect(),
    )
}

fn sources_of(fm: &Value) -> Vec<Value> {
    fm.get("sources")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|s| json!({"id": s.get("id"), "resource": s.get("resource"), "title": s.get("title")})).collect())
        .unwrap_or_default()
}

fn item(n: &KgNode, truth: &str, now: DateTime<Utc>) -> Value {
    let stale = n.stale_after.is_some_and(|s| s < now);
    json!({
        "key": n.key, "urn_id": n.urn_id, "type": n.typ, "title": n.title, "description": n.description,
        "status": n.status, "rank": n.rank, "truth": truth, "qualifiers": n.qualifiers,
        "fact_key": n.fact_key, "value": n.frontmatter.get("value"), "pinned": n.pinned,
        "stale": stale, "needs_reverify": stale, "stale_after": n.stale_after,
        "phenomenon_at": n.phenomenon_at, "result_at": n.result_at,
        "sources": sources_of(&n.frontmatter), "path": n.path, "vault": n.vault,
    })
}

/// jsonb `?` 와 같은 뜻: 배열이면 원소로, 글이면 같은지.
fn json_has(v: Option<&Value>, s: &str) -> bool {
    match v {
        Some(Value::Array(a)) => a.iter().any(|x| x.as_str() == Some(s)),
        Some(Value::String(x)) => x == s,
        Some(Value::Object(o)) => o.contains_key(s),
        _ => false,
    }
}

fn qstr<'a>(q: &'a Value, k: &str) -> Option<&'a str> {
    q.get(k).and_then(Value::as_str)
}

fn title_matches(title: &str, q: &str) -> bool {
    trgm::similarity(title, q) > TITLE_SIMILAR || trgm::word_similarity(q, title) > WORD_SIMILAR
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TeamMemoryArgs {
    pub repo: Option<String>,
    pub topic: Option<String>,
    pub env: Option<String>,
    pub query: Option<String>,
    pub audience: Option<String>,
    pub limit: Option<i64>,
}

/// `applies_to` · `about` 간선이 가리키는 대상 (이름들 · urn_id · 키). 엔티티는 별칭으로도 찾는다.
type AppliesTo = HashMap<String, Vec<(Vec<String>, Option<String>, String)>>;

fn applies_to(idx: &Indexes) -> AppResult<AppliesTo> {
    let edges: Vec<KgEdge> = idx
        .graph
        .read(|c| nodes::edges_where(c, "rel IN ('applies_to', 'about')", []))?;
    let dst: Vec<String> = edges.iter().map(|e| e.dst.clone()).collect();
    let targets: HashMap<String, KgNode> = nodes::get_many(&idx.graph, &dst)?
        .into_iter()
        .map(|n| (n.key.clone(), n))
        .collect();
    let mut out: AppliesTo = HashMap::new();
    for e in edges {
        if let Some(t) = targets.get(&e.dst) {
            let aliases = t.frontmatter["aliases"].as_array().into_iter().flatten();
            let names = t
                .title
                .iter()
                .cloned()
                .chain(aliases.filter_map(|a| a.as_str().map(str::to_string)))
                .collect();
            out.entry(e.src)
                .or_default()
                .push((names, t.urn_id.clone(), t.key.clone()));
        }
    }
    Ok(out)
}

/// repo · topic 일치: qualifiers · 경로 · `applies_to` · `about` 대상(엔티티의 이름 · 별칭).
fn scope_matches(n: &KgNode, v: &str, with_repo: bool, at: &AppliesTo) -> bool {
    let q = &n.qualifiers;
    (with_repo && qstr(q, "repo") == Some(v))
        || qstr(q, "scope") == Some(v)
        || json_has(q.get("applies_to"), v)
        || n.path
            .as_deref()
            .is_some_and(|p| p.contains(&format!("/knowledge/{v}/")))
        || at.get(&n.key).is_some_and(|ts| {
            ts.iter().any(|(names, urn, key)| {
                names.iter().any(|n| n.eq_ignore_ascii_case(v))
                    || urn
                        .as_deref()
                        .is_some_and(|u| u.ends_with(&format!(":{v}")))
                    || key.contains(v)
            })
        })
}

fn query_matches(n: &KgNode, q: &str) -> bool {
    let title = n.title.as_deref().unwrap_or_default();
    let hay = format!(
        "{title} {} {}",
        n.description.as_deref().unwrap_or_default(),
        n.fact_key.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    title_matches(title, q) || hay.contains(&q.to_lowercase())
}

struct OpenCandidate {
    id: String,
    typ: String,
    title: String,
    body: String,
    topic: Option<String>,
    fact_key: Option<String>,
    qualifiers: Value,
    status: String,
    vault: String,
    expires_at: Option<DateTime<Utc>>,
}

async fn open_candidates(app: &Store, now: DateTime<Utc>) -> AppResult<Vec<OpenCandidate>> {
    app.read(move |c| {
        let mut st = c
            .prepare_cached(
                "SELECT id, type, title, body, topic, fact_key, qualifiers, status, vault, expires_at
                   FROM knowledge_candidates
                  WHERE status IN ('candidate', 'disputed') AND (expires_at IS NULL OR expires_at > ?1)
                  ORDER BY created_at DESC",
            )
            .map_err(db_err)?;
        let rows = st
            .query_map(params![Ms(now)], |r| {
                Ok(OpenCandidate {
                    id: r.get(0)?,
                    typ: r.get(1)?,
                    title: r.get(2)?,
                    body: r.get(3)?,
                    topic: r.get(4)?,
                    fact_key: r.get(5)?,
                    qualifiers: r.get::<_, Json<Value>>(6)?.0,
                    status: r.get(7)?,
                    vault: r.get(8)?,
                    expires_at: r.get::<_, Option<Ms>>(9)?.map(|m| m.0),
                })
            })
            .map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    })
    .await
}

/// 열린 충돌 (`contradict` · `pending`) 의 양쪽 키 → 판정 id.
async fn open_check_keys(app: &Store) -> AppResult<BTreeMap<String, String>> {
    app.read(|c| {
        let mut st = c
            .prepare_cached(
                "SELECT id, a, b FROM knowledge_checks WHERE state = 'open' AND verdict IN ('contradict', 'pending')",
            )
            .map_err(db_err)?;
        let mut out = BTreeMap::new();
        for r in st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .map_err(db_err)?
        {
            let (id, a, b) = r.map_err(db_err)?;
            out.insert(a, id.clone());
            out.insert(b, id);
        }
        Ok(out)
    })
    .await
}

/// CQ-2. `semantic` = 질의 임베딩 시맨틱 보강으로 찾은 노드 키 (없으면 빈 목록).
pub async fn team_memory(
    idx: &Indexes,
    app: Option<&Store>,
    cfg: &Config,
    tbox: &TBox,
    a: &TeamMemoryArgs,
    semantic: &[String],
    now: DateTime<Utc>,
) -> AppResult<Value> {
    let audience = a
        .audience
        .clone()
        .filter(|s| ["personal", "team", "external"].contains(&s.as_str()))
        .unwrap_or_else(|| "team".into());
    let vaults = allowed_vaults(cfg, &audience);
    let limit = a.limit.unwrap_or(20).clamp(1, 100) as usize;
    let none = a.repo.is_none() && a.topic.is_none() && a.query.is_none();
    let at = applies_to(idx)?;
    let mut rows: Vec<KgNode> = nodes::of_kind(&idx.graph, "concept")?
        .into_iter()
        .filter(|n| n.typ.as_deref().is_some_and(|t| tbox.is_claim(t)))
        .filter(|n| n.in_vaults(vaults.as_deref()) && !n.is_deprecated())
        .filter(|n| {
            n.pinned
                || none
                || semantic.contains(&n.key)
                || a.repo
                    .as_deref()
                    .is_some_and(|r| scope_matches(n, r, true, &at))
                || a.topic
                    .as_deref()
                    .is_some_and(|t| scope_matches(n, t, false, &at))
                || a.query.as_deref().is_some_and(|q| query_matches(n, q))
        })
        .filter(|n| env_compatible(&n.qualifiers, a.env.as_deref()))
        .collect();
    rows.sort_by(|x, y| {
        y.pinned
            .cmp(&x.pinned)
            .then_with(|| match (x.ts(), y.ts()) {
                (Some(p), Some(q)) => q.cmp(&p),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
    });
    rows.truncate(TEAM_MEMORY_SCAN);

    // fact_key 별 충돌/공존
    let mut disputed_keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut coexist: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_fact: HashMap<&str, Vec<&KgNode>> = HashMap::new();
    for n in &rows {
        if let Some(f) = n.fact_key.as_deref() {
            by_fact.entry(f).or_default().push(n);
        }
    }
    let value = |n: &KgNode| {
        n.frontmatter
            .get("value")
            .map(|v| v.to_string().to_lowercase())
    };
    for group in by_fact.values() {
        for (i, x) in group.iter().enumerate() {
            for y in &group[i + 1..] {
                let pair = match judge_qualifier_compatibility(&x.qualifiers, &y.qualifiers) {
                    QualCompat::ScopedCoexist => &mut coexist,
                    QualCompat::Same if value(x) != value(y) => &mut disputed_keys,
                    _ => continue,
                };
                pair.entry(x.key.clone()).or_default().push(y.key.clone());
                pair.entry(y.key.clone()).or_default().push(x.key.clone());
            }
        }
    }
    let mut open_checks = BTreeMap::new();
    let mut candidates = Vec::new();
    if let Some(app) = app {
        open_checks = open_check_keys(app).await?;
        for c in open_candidates(app, now).await? {
            let vault_ok = vaults.as_ref().is_none_or(|vs| vs.contains(&c.vault));
            let repo_ok = a.repo.as_deref().is_none_or(|r| {
                c.topic.as_deref() == Some(r)
                    || qstr(&c.qualifiers, "repo") == Some(r)
                    || qstr(&c.qualifiers, "scope") == Some(r)
            });
            let topic_ok = a.topic.as_deref().is_none_or(|t| {
                c.topic.as_deref() == Some(t) || qstr(&c.qualifiers, "scope") == Some(t)
            });
            let query_ok = a.query.as_deref().is_none_or(|q| {
                trgm::similarity(&c.title, q) > TITLE_SIMILAR
                    || format!("{} {}", c.title, c.body)
                        .to_lowercase()
                        .contains(&q.to_lowercase())
            });
            if !(vault_ok && repo_ok && topic_ok && query_ok)
                || !env_compatible(&c.qualifiers, a.env.as_deref())
            {
                continue;
            }
            let truth = if c.status == "disputed" {
                "disputed"
            } else {
                "candidate"
            };
            candidates.push(json!({"id": c.id, "type": c.typ, "title": c.title, "topic": c.topic, "fact_key": c.fact_key, "qualifiers": c.qualifiers, "truth": truth, "vault": c.vault, "expires_at": c.expires_at}));
            if candidates.len() >= CANDIDATES_SCAN {
                break;
            }
        }
    }
    let mut confirmed = Vec::new();
    let mut disputed = Vec::new();
    for n in &rows {
        if let Some(others) = disputed_keys.get(&n.key) {
            let mut v = item(n, "disputed", now);
            v["conflicts_with"] = json!(others);
            disputed.push(v);
        } else if let Some(chk) = open_checks.get(&n.key) {
            let mut v = item(n, "disputed", now);
            v["check"] = json!(chk);
            disputed.push(v);
        } else {
            let mut v = item(n, "confirmed", now);
            if let Some(c) = coexist.get(&n.key) {
                v["scoped_coexist_with"] = json!(c);
            }
            confirmed.push(v);
        }
    }
    confirmed.truncate(limit);
    disputed.truncate(limit);
    candidates.truncate(limit);
    Ok(json!({
        "audience": audience,
        "filters": {"repo": a.repo, "topic": a.topic, "env": a.env, "query": a.query, "vaults": vaults},
        "confirmed": confirmed,
        "candidates": candidates,
        "disputed": disputed,
        "schema_version": tbox.version,
    }))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraceArgs {
    pub query: Option<String>,
    pub node_key: Option<String>,
    pub as_of: Option<String>,
    pub limit: Option<i64>,
    pub hops: Option<i64>,
}

const SEED_LIMIT: usize = 5;

/// 질의 → 씨앗 노드 (키 · urn_id · fact_key 일치, 없으면 낱말 검색 상위).
pub fn seed_nodes(idx: &Indexes, query: &str, vaults: Option<&[String]>) -> AppResult<Vec<String>> {
    let exact: Vec<String> = nodes::exact(&idx.graph, query)?
        .into_iter()
        .filter(|n| n.in_vaults(vaults))
        .map(|n| n.key)
        .collect();
    if !exact.is_empty() {
        return Ok(exact);
    }
    Ok(crate::fetch::kg_keyword(idx, query, vaults, SEED_LIMIT)?
        .into_iter()
        .map(|n| n.key)
        .collect())
}

pub fn trace_history(
    idx: &Indexes,
    a: &TraceArgs,
    seeds: &[String],
    vaults: Option<&[String]>,
) -> AppResult<Value> {
    let as_of = a
        .as_of
        .as_deref()
        .and_then(tting_task_manager_vault::okf::parse_time);
    let hops = a.hops.unwrap_or(5).clamp(1, 5) as usize;
    let limit = a.limit.unwrap_or(50).clamp(1, 200) as usize;
    let mut keys: BTreeSet<String> = seeds.iter().cloned().collect();
    for s in seeds {
        for step in idx
            .graph
            .walk(Layer::Knowledge, s, &LINEAGE_RELS, Dir::Both, hops)?
        {
            keys.insert(step.key);
        }
    }
    let keys: Vec<String> = keys.into_iter().collect();
    let mut found: Vec<KgNode> = nodes::get_many(&idx.graph, &keys)?
        .into_iter()
        .filter(|n| ["concept", "placeholder"].contains(&n.kind.as_str()))
        .filter(|n| n.vault.is_none() || n.in_vaults(vaults))
        .filter(|n| as_of.is_none_or(|t| n.ts().is_some_and(|x| x <= t)))
        .collect();
    found.sort_by(|x, y| match (x.ts(), y.ts()) {
        (Some(p), Some(q)) => p.cmp(&q).then(x.key.cmp(&y.key)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => x.key.cmp(&y.key),
    });
    found.truncate(limit);
    let inset: BTreeSet<&str> = found.iter().map(|n| n.key.as_str()).collect();
    let rels = serde_json::to_string(&LINEAGE_RELS)?;
    let edges: Vec<KgEdge> = idx
        .graph
        .read(|c| {
            nodes::edges_where(
                c,
                "kind = 'rel' AND rel IN (SELECT value FROM json_each(?1))",
                [rels],
            )
        })?
        .into_iter()
        .filter(|e| inset.contains(e.src.as_str()) && inset.contains(e.dst.as_str()))
        .collect();
    let timeline: Vec<Value> = found
        .iter()
        .map(|n| {
            let toward = |own: &str, inverse: &str| -> BTreeSet<&str> {
                edges
                    .iter()
                    .filter(|e| e.src == n.key && e.rel == own)
                    .map(|e| e.dst.as_str())
                    .chain(
                        edges
                            .iter()
                            .filter(|e| e.dst == n.key && e.rel == inverse)
                            .map(|e| e.src.as_str()),
                    )
                    .collect()
            };
            json!({
                "key": n.key, "urn_id": n.urn_id, "type": n.typ, "title": n.title, "status": n.status, "rank": n.rank,
                "phenomenon_at": n.phenomenon_at, "result_at": n.result_at,
                "supersedes": toward("supersedes", "superseded_by"),
                "superseded_by": toward("superseded_by", "supersedes"),
                "seed": seeds.contains(&n.key),
"change": n.frontmatter.get("change"),
            })
        })
        .collect();
    let lineage: Vec<Value> = edges
        .iter()
        .map(|e| json!({"src": e.src, "dst": e.dst, "rel": e.rel, "inferred": e.inferred}))
        .collect();
    Ok(
        json!({"query": a.query.clone().or(a.node_key.clone()), "as_of": as_of, "timeline": timeline, "lineage_edges": lineage}),
    )
}

pub async fn memory_health(
    set: &IndexSet,
    idx: &Indexes,
    app: Option<&Store>,
    now: DateTime<Utc>,
) -> AppResult<Value> {
    let (errors, warnings): (i64, i64) = idx.graph.read(|c| {
        c.query_row(
            "SELECT count(*) FILTER (WHERE severity = 'error'), count(*) FILTER (WHERE severity = 'warn') FROM validation_issues",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(db_err)
    })?;
    let open_conflicts: i64 = match app {
        Some(s) => {
            s.read(|c| {
                c.query_row(
                    "SELECT count(*) FROM knowledge_checks WHERE state = 'open' AND verdict <> 'pending'",
                    [],
                    |r| r.get(0),
                )
                .map_err(db_err)
            })
            .await?
        }
        None => 0,
    };
    let concepts = nodes::of_kind(&idx.graph, "concept")?;
    let linked: BTreeSet<String> = nodes::edges(&idx.graph, &["ref", "rel"])?
        .into_iter()
        .flat_map(|e| [e.src, e.dst])
        .collect();
    let model = set.embedding_model();
    let mut embedded = 0;
    for n in &concepts {
        if let (Some(m), Some(h)) = (model, n.embed_text_hash.as_deref())
            && set.cache().get(m, h)?.is_some()
        {
            embedded += 1;
        }
    }
    let count = |f: &dyn Fn(&KgNode) -> bool| concepts.iter().filter(|n| f(n)).count();
    let total = concepts.len();
    let rate = |x: usize| {
        if total == 0 {
            0.0
        } else {
            ((x as f64 / total as f64) * 1000.0).round() / 1000.0
        }
    };
    let tier = |t: &str| count(&|n| n.index_tier == t);
    Ok(json!({
        "checked_at": now,
        "accuracy": {"validation_errors": errors, "validation_warnings": warnings, "open_conflicts": open_conflicts},
        "completeness": {
            "total_concepts": total,
            "urn_id_fill_rate": rate(count(&|n| n.urn_id.is_some())),
            "time_axis_fill_rate": rate(count(&|n| n.ts().is_some())),
            "qualifiers_fill_rate": rate(count(&|n| n.qualifiers.as_object().is_some_and(|o| !o.is_empty()))),
            "orphan_node_rate": rate(count(&|n| !linked.contains(&n.key))),
            "embedding_coverage_rate": rate(embedded),
        },
        "timeliness": {
            "stale_concepts": count(&|n| n.stale_after.is_some_and(|s| s < now)),
            "tiers": {"hot": tier("hot"), "warm": tier("warm"), "cold": tier("cold")},
        },
    }))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GraphArgs {
    pub types: Option<Vec<String>>,
    pub tier: Option<String>,
    pub q: Option<String>,
}

/// 결정론적 토픽 클러스터 = `vault/bundle/첫 폴더`.
pub fn cluster_of(path: Option<&str>) -> String {
    let p = path.unwrap_or("");
    let parts: Vec<&str> = p.split('/').collect();
    match parts.len() {
        0..=2 => parts.first().copied().unwrap_or("").to_string(),
        3 => format!("{}/{}", parts[0], parts[1]),
        _ => format!("{}/{}/{}", parts[0], parts[1], parts[2]),
    }
}

pub(crate) fn view_edges(edges: &[KgEdge]) -> Vec<Edge> {
    edges
        .iter()
        .map(|e| Edge {
            src: e.src.clone(),
            dst: e.dst.clone(),
            kind: e.kind.clone(),
            rel: e.rel.clone(),
            inferred: e.inferred,
        })
        .collect()
}

pub fn graph(idx: &Indexes, a: &GraphArgs) -> AppResult<Value> {
    let concepts = nodes::of_kind(&idx.graph, "concept")?;
    let rows: Vec<&KgNode> = concepts
        .iter()
        .filter(|n| {
            a.types
                .as_ref()
                .is_none_or(|ts| n.typ.as_ref().is_some_and(|t| ts.contains(t)))
        })
        .filter(|n| a.tier.as_ref().is_none_or(|t| &n.index_tier == t))
        .filter(|n| {
            a.q.as_deref().is_none_or(|q| {
                let title = n.title.as_deref().unwrap_or_default();
                trgm::similarity(title, q) > GRAPH_TITLE_SIMILAR
                    || format!("{title} {}", n.description.as_deref().unwrap_or_default())
                        .to_lowercase()
                        .contains(&q.to_lowercase())
            })
        })
        .take(GRAPH_MAX_NODES)
        .collect();
    let keys: BTreeSet<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    let edges: Vec<KgEdge> = nodes::edges(&idx.graph, &["ref", "rel"])?
        .into_iter()
        .filter(|e| keys.contains(e.src.as_str()) && keys.contains(e.dst.as_str()))
        .collect();
    // GraphRAG 커뮤니티 요약 (knowledge/community/*.md) — 구성원 경로 → 커뮤니티
    let mut comm_of: HashMap<String, String> = HashMap::new();
    let mut communities: Vec<Value> = Vec::new();
    let mut comm_summary: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for n in &concepts {
        let Some(c) = n.frontmatter.get("community") else {
            continue;
        };
        let Some(id) = c.get("id").and_then(Value::as_str) else {
            continue;
        };
        for m in c
            .get("members")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(p) = m.as_str() {
                comm_of.insert(p.to_string(), id.to_string());
            }
        }
        comm_summary.insert(id.to_string(), (n.title.clone(), n.description.clone()));
        communities.push(json!({"id": id, "key": n.key, "label": n.title, "summary": n.description, "size": c.get("size"), "cluster": c.get("cluster")}));
    }
    let mut clusters: BTreeMap<String, usize> = BTreeMap::new();
    let mut cluster_comm: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let nodes_out: Vec<Value> = rows
        .iter()
        .map(|r| {
            let c = cluster_of(r.path.as_deref());
            *clusters.entry(c.clone()).or_default() += 1;
            let cm = r.path.as_deref().and_then(|p| comm_of.get(p)).cloned();
            if let Some(id) = &cm {
                *cluster_comm.entry(c.clone()).or_default().entry(id.clone()).or_default() += 1;
            }
            json!({"key": r.key, "type": r.typ, "title": r.title, "cluster": c, "tier": r.index_tier, "community": cm})
        })
        .collect();
    let hubs = GraphView::new(
        keys.iter().map(|k| k.to_string()).collect(),
        view_edges(&edges),
    )
    .hubs(HUBS);
    let clusters: Vec<Value> = clusters
        .iter()
        .map(|(k, n)| {
            // 이 클러스터에 구성원이 가장 많은 커뮤니티의 요약
            let best = cluster_comm.get(k).and_then(|m| {
                m.iter()
                    .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                    .map(|x| x.0.clone())
            });
            let (ctitle, summary) = best
                .as_ref()
                .and_then(|id| comm_summary.get(id).cloned())
                .unwrap_or((None, None));
            json!({"id": k, "label": k.rsplit('/').next().unwrap_or(k), "size": n,
                   "community": best, "community_label": ctitle, "summary": summary})
        })
        .collect();
    Ok(json!({
        "nodes": nodes_out,
        "edges": edges.iter().map(|e| json!({"src": e.src, "dst": e.dst, "kind": e.kind, "rel": e.rel, "inferred": e.inferred})).collect::<Vec<_>>(),
        "clusters": clusters,
        "communities": communities,
        // 화면 계약: { key, title, degree }
        "hubs": hubs.into_iter().map(|(k, d)| {
            let title = rows.iter().find(|r| r.key == k).and_then(|r| r.title.clone()).unwrap_or_else(|| k.clone());
            json!({"key": k, "title": title, "degree": d})
        }).collect::<Vec<_>>(),
    }))
}

/// 주제 = 지식 번들의 첫 폴더 (`vault/knowledge/<주제>/파일`).
pub(crate) fn topic_of(path: Option<&str>) -> Option<String> {
    let mut parts = path?.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(_), Some("knowledge"), Some(topic), Some(_)) => Some(topic.to_string()),
        _ => None,
    }
}

fn source_label(resource: &str) -> (String, &'static str) {
    let Some(rest) = resource
        .strip_prefix("https://")
        .or_else(|| resource.strip_prefix("http://"))
    else {
        let kind = match resource.split_once(':').map(|x| x.0) {
            Some("run") => "run",
            Some("task") => "task",
            Some("output") => "output",
            Some("memory") => "memory",
            _ => "ref",
        };
        return (resource.to_string(), kind);
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let parts: Vec<&str> = path
        .split(['/', '?', '#'])
        .filter(|p| !p.is_empty())
        .collect();
    let after = |word: &str| {
        parts
            .iter()
            .position(|p| *p == word)
            .and_then(|i| parts.get(i + 1))
    };
    if host.ends_with("github.com") {
        let name = match (after("pull"), after("issues")) {
            (Some(n), _) => format!("PR #{n}"),
            (_, Some(n)) => format!("Issue #{n}"),
            _ => parts.iter().take(2).copied().collect::<Vec<_>>().join("/"),
        };
        (name, "github")
    } else if host.ends_with("linear.app") {
        (
            after("issue").map_or_else(|| "Linear".into(), |k| format!("Linear {k}")),
            "linear",
        )
    } else if host.ends_with("slack.com") {
        ("Slack".into(), "slack")
    } else if host.ends_with("notion.so") || host.ends_with("notion.site") {
        ("Notion".into(), "notion")
    } else if host.ends_with("atlassian.net") {
        (
            after("browse").map_or_else(|| "Jira".into(), |k| format!("Jira {k}")),
            "jira",
        )
    } else {
        (host.to_string(), "web")
    }
}

/// 수집한 원문(`memory:<id>`)을 근거로 단 것의 이름: 그 원문의 제목, 제목이 없으면 종류와 그 일이 있던 날.
/// 내부 id 를 그대로 보이지 않게 한다.
fn collected_title(idx: &Indexes, resource: &str, said_in: &KgNode) -> Option<String> {
    let id = resource.strip_prefix("memory:")?;
    let item = idx.graph.node(&format!("memory:items:{id}")).ok()??;
    let title = item.title.filter(|t| !t.trim().is_empty());
    title
        .map(|t| tting_task_manager_base::text::clip_line(&t, 80))
        .or_else(|| {
            let day = said_in.ts()?.format("%Y-%m-%d");
            Some(format!("{} · {day}", item.typ?))
        })
}

/// 한 대상의 Statement 계보에서 따라가는 깊이.
const LINEAGE_HOPS: usize = 12;

fn body_of(vault_root: &std::path::Path, n: &KgNode) -> Option<String> {
    let text = std::fs::read_to_string(vault_root.join(n.path.as_deref()?)).ok()?;
    Some(
        tting_task_manager_vault::fm::split(&text)
            .1
            .trim()
            .to_string(),
    )
}

/// `n` 과 `supersedes` 로 이어진 Statement 들 (자신 포함). 새것부터.
fn lineage(idx: &Indexes, n: &KgNode) -> AppResult<Vec<KgNode>> {
    let mut keys = vec![n.key.clone()];
    let rels = ["supersedes", "superseded_by"];
    for step in idx
        .graph
        .walk(Layer::Knowledge, &n.key, &rels, Dir::Both, LINEAGE_HOPS)?
    {
        keys.push(step.key);
    }
    let mut rows: Vec<KgNode> = nodes::get_many(&idx.graph, &keys)?
        .into_iter()
        .filter(|o| o.kind == "concept")
        .collect();
    rows.sort_by(|a, b| b.ts().cmp(&a.ts()).then_with(|| a.key.cmp(&b.key)));
    Ok(rows)
}

/// 이 지식이 대체한 앞의 진술들. 새것부터 `(언제, 그때 한 말)`.
/// 읽는 쪽(Run · 검색 도구)이 지금 맞는 것과 지난 것을 가려 읽게 한다.
pub(crate) fn earlier(idx: &Indexes, key: &str) -> AppResult<Vec<(Option<DateTime<Utc>>, String)>> {
    let Some(n) = nodes::get(&idx.graph, key)? else {
        return Ok(Vec::new());
    };
    if n.kind != "concept" || n.is_deprecated() {
        return Ok(Vec::new());
    }
    let said = |o: &KgNode| {
        o.description
            .clone()
            .filter(|d| !d.trim().is_empty())
            .or_else(|| value_text(&o.frontmatter))
            .or_else(|| o.title.clone())
            .unwrap_or_default()
    };
    // 종류가 다른 앞의 말(결정이 닫은 제안 · 요청)은 그 종류를 꼬리표로 단다
    Ok(lineage(idx, &n)?
        .into_iter()
        .filter(|o| o.key != n.key && o.is_deprecated())
        .map(|o| {
            let text = said(&o);
            match &o.typ {
                Some(t) if o.typ != n.typ && !text.is_empty() => (o.ts(), format!("[{t}] {text}")),
                _ => (o.ts(), text),
            }
        })
        .filter(|(_, text)| !text.is_empty())
        .collect())
}

/// 시험 문제(`eval.build`)의 재료: 지금 맞는 진술 하나.
#[derive(Debug, Clone, Serialize)]
pub struct Statement {
    pub key: String,
    pub urn_id: Option<String>,
    pub typ: String,
    pub title: String,
    /// 지금 하는 말.
    pub now: String,
    /// 대체한 앞의 말 (새것부터).
    pub was: Vec<String>,
    /// 제안 · 목표 · 요청.
    pub unsettled: bool,
}

/// 지금 맞는 진술 모두 (대체당한 것 · 일화 · 사람 · 문서는 빼고). 키 순.
pub(crate) fn statements(
    idx: &Indexes,
    tbox: &TBox,
    vaults: Option<&[String]>,
) -> AppResult<Vec<Statement>> {
    let mut out = Vec::new();
    for n in nodes::of_kind(&idx.graph, "concept")? {
        let Some(typ) = n.typ.clone() else { continue };
        if !tbox.is_claim(&typ) || n.is_deprecated() || !n.in_vaults(vaults) {
            continue;
        }
        let title = n.title.clone().unwrap_or_default();
        let now = n
            .description
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| title.clone());
        if now.trim().is_empty() {
            continue;
        }
        out.push(Statement {
            was: earlier(idx, &n.key)?
                .into_iter()
                .map(|(_, said)| said)
                .collect(),
            unsettled: tbox.is_unsettled(&typ),
            key: n.key,
            urn_id: n.urn_id,
            typ,
            title,
            now,
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}

fn value_text(fm: &Value) -> Option<String> {
    fm.get("value").map(|v| {
        v.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string())
    })
}

/// 지식 한 건의 보기. 고른 Statement 의 계보를 모아 낸다: 「지금」은 계보 맨 앞(지금 맞는 것)의 본문,
/// 「바뀐 것」은 계보의 각 대체, 「만든 작업」 · 「근거」 · 「사람」은 계보 전체에서 모은 것. 본문은 vault 파일에서 읽는다.
pub fn node(idx: &Indexes, vault_root: &std::path::Path, key: &str) -> AppResult<Value> {
    let n =
        nodes::get(&idx.graph, key)?.ok_or_else(|| AppError::not_found(format!("node {key}")))?;
    let line = lineage(idx, &n)?;
    let head = line.iter().find(|s| !s.is_deprecated()).unwrap_or(&n);
    let fm_str = |o: &KgNode, k: &str| {
        o.frontmatter
            .get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let mut works: Vec<Value> = Vec::new();
    let mut made_by: Vec<String> = Vec::new();
    let mut sources: Vec<Value> = Vec::new();
    let mut people: Vec<Value> = Vec::new();
    let mut changes: Vec<Value> = Vec::new();
    for s in &line {
        let touching = nodes::edges_of(&idx.graph, &s.key)?;
        let dst: Vec<String> = touching
            .iter()
            .filter(|e| e.src == s.key)
            .map(|e| e.dst.clone())
            .collect();
        let other: HashMap<String, KgNode> = nodes::get_many(&idx.graph, &dst)?
            .into_iter()
            .map(|o| (o.key.clone(), o))
            .collect();
        let out = |rels: &[&str]| -> Vec<(&KgEdge, &KgNode)> {
            touching
                .iter()
                .filter(|e| e.src == s.key && e.kind == "rel" && rels.contains(&e.rel.as_str()))
                .filter_map(|e| other.get(&e.dst).map(|o| (e, o)))
                .filter(|(_, o)| o.kind == "concept")
                .collect()
        };
        let mut work = None;
        for (_, o) in out(&["produced_by"]) {
            let (run, task) = (fm_str(o, "run"), fm_str(o, "task"));
            let Some(made) = run
                .as_ref()
                .map(|r| format!("run:{r}"))
                .or_else(|| task.as_ref().map(|t| format!("task:{t}")))
            else {
                continue;
            };
            let at = made_by.iter().position(|m| m == &made).unwrap_or_else(|| {
                made_by.push(made);
                works.push(json!({
                    "kind": if run.is_some() { "run" } else { "task" },
                    "task": task.as_deref().map(tting_task_manager_base::refs::to_ref), "run": run,
                    "letter": null, "title": o.title, "state": null, "pr": null,
                }));
                works.len() - 1
            });
            work.get_or_insert(at);
        }
        let mut cited = None;
        for f in s
            .frontmatter
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(resource) = f.get("resource").and_then(Value::as_str) else {
                continue;
            };
            let (label, kind) = source_label(resource);
            let made = made_by.iter().position(|m| m == resource);
            let title = f
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| made.and_then(|i| works[i]["title"].as_str().map(str::to_string)))
                .or_else(|| collected_title(idx, resource, s))
                .unwrap_or(label);
            if kind != "run" && kind != "task" && cited.is_none() {
                cited = Some(title.clone());
            }
            let row = json!({"title": title, "url": resource.starts_with("http").then_some(resource), "kind": kind});
            if !sources.contains(&row) {
                sources.push(row);
            }
        }
        for (e, o) in out(&["decided_by", "requested_by"]) {
            if o.typ.as_deref() != Some("person") {
                continue;
            }
            let handle = o
                .key
                .split_once(':')
                .and_then(|(_, p)| p.split('/').next())
                .unwrap_or_default();
            let row = json!({"handle": handle, "name": o.title, "role": if e.rel == "decided_by" { "decided" } else { "requested" }});
            if !people.contains(&row) {
                people.push(row);
            }
        }
        let change = s.frontmatter.get("change");
        let what = change
            .and_then(|c| c.get("what"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                body_of(vault_root, s).map(|b| tting_task_manager_base::text::clip_line(&b, 200))
            })
            .or_else(|| s.title.clone());
        changes.push(json!({
            "at": s.frontmatter.pointer("/time/phenomenon_at").cloned().unwrap_or_else(|| json!(s.ts())),
            "what": what, "why": change.and_then(|c| c.get("why")), "source": cited, "work": work,
        }));
    }
    // 한 번도 바뀐 적이 없으면(옛 한 줄 파일 포함) 「바뀐 것」은 없다
    if line.len() < 2 {
        changes.clear();
    }
    let touching = nodes::edges_of(&idx.graph, key)?;
    let others: Vec<String> = touching
        .iter()
        .map(|e| {
            if e.src == key {
                e.dst.clone()
            } else {
                e.src.clone()
            }
        })
        .collect();
    let other: HashMap<String, KgNode> = nodes::get_many(&idx.graph, &others)?
        .into_iter()
        .map(|o| (o.key.clone(), o))
        .collect();
    let mut nb: Vec<(&KgEdge, &KgNode, &str)> = touching
        .iter()
        .filter(|e| ["ref", "rel", "contains"].contains(&e.kind.as_str()))
        .filter_map(|e| {
            let (k, dir) = if e.src == key {
                (&e.dst, "out")
            } else {
                (&e.src, "in")
            };
            other.get(k).map(|o| (e, o, dir))
        })
        .collect();
    nb.sort_by(|a, b| {
        (a.0.kind.as_str(), a.0.rel.as_str(), a.1.key.as_str()).cmp(&(
            b.0.kind.as_str(),
            b.0.rel.as_str(),
            b.1.key.as_str(),
        ))
    });
    nb.truncate(NEIGHBORS_MAX);
    let truth = if n.is_deprecated() {
        "deprecated"
    } else {
        "confirmed"
    };
    let updated = head
        .frontmatter
        .pointer("/verified/at")
        .or_else(|| head.frontmatter.pointer("/time/result_at"))
        .cloned();
    let mut node = item(&n, truth, Utc::now());
    node["now"] = json!(body_of(vault_root, head));
    node["cluster"] = json!(cluster_of(n.path.as_deref()));
    node["tier"] = json!(n.index_tier);
    node["topic"] = json!(topic_of(n.path.as_deref()));
    node["updated_at"] = json!(updated);
    Ok(json!({
        "node": node,
        "meta": n.frontmatter,
        "changes": changes,
        "works": works,
        "sources": sources,
        "people": people,
        "neighbors": nb.iter().map(|(e, o, dir)| json!({"key": o.key, "title": o.title, "type": o.typ, "kind": o.kind, "edge": e.kind, "rel": e.rel, "inferred": e.inferred, "direction": dir})).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters() {
        assert_eq!(
            cluster_of(Some("work/knowledge/ai-tting/x.md")),
            "work/knowledge/ai-tting"
        );
        assert_eq!(cluster_of(Some("work/knowledge/x.md")), "work/knowledge");
        assert_eq!(cluster_of(None), "");
    }

    #[test]
    fn sources_get_a_name_and_a_kind() {
        let label = |r: &str| source_label(r);
        assert_eq!(
            label("https://github.com/acme/ads-billing/pull/231"),
            ("PR #231".into(), "github")
        );
        assert_eq!(
            label("https://linear.app/acme/issue/ADS-412/report"),
            ("Linear ADS-412".into(), "linear")
        );
        assert_eq!(label("https://acme.slack.com/archives/C1/p1").1, "slack");
        assert_eq!(label("run:R1"), ("run:R1".into(), "run"));
        assert_eq!(label("https://example.com/a").0, "example.com");
        assert_eq!(
            topic_of(Some("work/knowledge/ads-billing/x.md")).as_deref(),
            Some("ads-billing")
        );
        assert_eq!(topic_of(Some("work/knowledge/x.md")), None);
        assert_eq!(topic_of(Some("work/user/alex/profile.md")), None);
    }

    #[test]
    fn audience_blocks_personal() {
        let cfg: Config =
            tting_task_manager_config::parse("vaults:\n  work: {}\n  home:\n    personal: true\n")
                .unwrap();
        assert_eq!(allowed_vaults(&cfg, "team"), Some(vec!["work".to_string()]));
        assert_eq!(
            allowed_vaults(&cfg, "external"),
            Some(vec!["work".to_string()])
        );
        assert_eq!(allowed_vaults(&cfg, "personal"), None);
    }
}
