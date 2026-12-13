//! CQ-2 `get_team_memory` · CQ-3 `trace_history` · `memory_health` · 그래프/노드 보기.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_config::Config;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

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

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NodeRow {
    pub key: String,
    pub urn_id: Option<String>,
    #[sqlx(rename = "type")]
    pub typ: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub rank: String,
    pub qualifiers: Value,
    pub frontmatter: Value,
    pub path: Option<String>,
    pub vault: Option<String>,
    pub pinned: bool,
    pub fact_key: Option<String>,
    pub index_tier: String,
    pub phenomenon_at: Option<DateTime<Utc>>,
    pub result_at: Option<DateTime<Utc>>,
    pub stale_after: Option<DateTime<Utc>>,
}

const NODE_SELECT: &str = "SELECT n.key, n.urn_id, n.type, n.title, n.description, n.status, n.rank, n.qualifiers, n.frontmatter, n.path, n.vault,
  n.pinned, n.fact_key, n.index_tier, n.phenomenon_at, n.result_at, n.stale_after FROM nodes n";

fn sources_of(fm: &Value) -> Vec<Value> {
    fm.get("sources")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|s| json!({"id": s.get("id"), "resource": s.get("resource"), "title": s.get("title")})).collect())
        .unwrap_or_default()
}

fn item(n: &NodeRow, truth: &str, now: DateTime<Utc>) -> Value {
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TeamMemoryArgs {
    pub repo: Option<String>,
    pub topic: Option<String>,
    pub env: Option<String>,
    pub query: Option<String>,
    pub audience: Option<String>,
    pub limit: Option<i64>,
}

/// CQ-2. `semantic` = 질의 임베딩 시맨틱 보강으로 찾은 노드 키 (없으면 빈 목록).
pub async fn team_memory(
    kg: &PgPool,
    app: Option<&PgPool>,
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
    let claims: Vec<String> = tbox
        .class_order
        .iter()
        .filter(|c| tbox.is_claim(c))
        .cloned()
        .collect();
    let none = a.repo.is_none() && a.topic.is_none() && a.query.is_none();
    let sql = format!(
        "{NODE_SELECT} WHERE n.kind = 'concept' AND n.type = ANY($1) AND ($2::text[] IS NULL OR n.vault = ANY($2))
           AND n.status IS DISTINCT FROM 'deprecated' AND n.rank <> 'deprecated'
           AND (n.pinned OR $7 OR n.key = ANY($6)
             OR ($3::text IS NOT NULL AND (n.qualifiers->>'repo' = $3 OR n.qualifiers->>'scope' = $3 OR n.qualifiers->'applies_to' ? $3
                  OR strpos(n.path, '/knowledge/' || $3 || '/') > 0
                  OR EXISTS (SELECT 1 FROM edges e JOIN nodes t ON t.key = e.dst WHERE e.src = n.key AND e.rel = 'applies_to'
                             AND (t.title = $3 OR t.urn_id LIKE '%:' || $3 OR t.key LIKE '%' || $3 || '%'))))
             OR ($4::text IS NOT NULL AND (n.qualifiers->>'scope' = $4 OR n.qualifiers->'applies_to' ? $4
                  OR strpos(n.path, '/knowledge/' || $4 || '/') > 0
                  OR EXISTS (SELECT 1 FROM edges e JOIN nodes t ON t.key = e.dst WHERE e.src = n.key AND e.rel = 'applies_to'
                             AND (t.title = $4 OR t.urn_id LIKE '%:' || $4 OR t.key LIKE '%' || $4 || '%'))))
             OR ($5::text IS NOT NULL AND (similarity(COALESCE(n.title,''), $5) > 0.15 OR word_similarity($5, COALESCE(n.title,'')) > 0.4
                  OR strpos(lower(COALESCE(n.title,'') || ' ' || COALESCE(n.description,'') || ' ' || COALESCE(n.fact_key,'')), lower($5)) > 0)))
         ORDER BY n.pinned DESC, COALESCE(n.phenomenon_at, n.result_at) DESC NULLS LAST LIMIT 300"
    );
    let rows: Vec<NodeRow> = sqlx::query_as(&sql)
        .bind(&claims)
        .bind(&vaults)
        .bind(&a.repo)
        .bind(&a.topic)
        .bind(&a.query)
        .bind(semantic)
        .bind(none)
        .fetch_all(kg)
        .await
        .map_err(db_err)?;
    let rows: Vec<NodeRow> = rows
        .into_iter()
        .filter(|n| env_compatible(&n.qualifiers, a.env.as_deref()))
        .collect();

    // fact_key 별 충돌/공존
    let mut disputed_keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut coexist: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_fact: HashMap<&str, Vec<&NodeRow>> = HashMap::new();
    for n in &rows {
        if let Some(f) = n.fact_key.as_deref() {
            by_fact.entry(f).or_default().push(n);
        }
    }
    for group in by_fact.values() {
        for (i, x) in group.iter().enumerate() {
            for y in &group[i + 1..] {
                let vx = x
                    .frontmatter
                    .get("value")
                    .map(|v| v.to_string().to_lowercase());
                let vy = y
                    .frontmatter
                    .get("value")
                    .map(|v| v.to_string().to_lowercase());
                match judge_qualifier_compatibility(&x.qualifiers, &y.qualifiers) {
                    QualCompat::ScopedCoexist => {
                        coexist
                            .entry(x.key.clone())
                            .or_default()
                            .push(y.key.clone());
                        coexist
                            .entry(y.key.clone())
                            .or_default()
                            .push(x.key.clone());
                    }
                    QualCompat::Same if vx != vy => {
                        disputed_keys
                            .entry(x.key.clone())
                            .or_default()
                            .push(y.key.clone());
                        disputed_keys
                            .entry(y.key.clone())
                            .or_default()
                            .push(x.key.clone());
                    }
                    _ => {}
                }
            }
        }
    }
    // app 쪽 열린 충돌 · 후보
    let mut open_check_keys: BTreeMap<String, String> = BTreeMap::new();
    let mut candidates = Vec::new();
    if let Some(app) = app {
        let checks: Vec<(String, String, String, Option<String>)> =
            sqlx::query_as("SELECT id, a, b, reason FROM knowledge_checks WHERE state = 'open' AND verdict IN ('contradict','pending')").fetch_all(app).await.unwrap_or_default();
        for (id, x, y, _) in &checks {
            open_check_keys.insert(x.clone(), id.clone());
            open_check_keys.insert(y.clone(), id.clone());
        }
        let cand: Vec<(String, String, String, Option<String>, Option<String>, Value, String, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, type, title, topic, fact_key, qualifiers, status, vault, expires_at FROM knowledge_candidates
             WHERE status IN ('candidate','disputed') AND (expires_at IS NULL OR expires_at > now())
               AND ($1::text[] IS NULL OR vault = ANY($1))
               AND ($2::text IS NULL OR topic = $2 OR qualifiers->>'repo' = $2 OR qualifiers->>'scope' = $2)
               AND ($3::text IS NULL OR topic = $3 OR qualifiers->>'scope' = $3)
               AND ($4::text IS NULL OR similarity(title, $4) > 0.15 OR strpos(lower(title || ' ' || body), lower($4)) > 0)
             ORDER BY created_at DESC LIMIT 50",
        )
        .bind(&vaults)
        .bind(&a.repo)
        .bind(&a.topic)
        .bind(&a.query)
        .fetch_all(app)
        .await
        .unwrap_or_default();
        for (id, typ, title, topic, fk, q, status, vault, exp) in cand {
            if !env_compatible(&q, a.env.as_deref()) {
                continue;
            }
            let truth = if status == "disputed" {
                "disputed"
            } else {
                "candidate"
            };
            candidates.push(json!({"id": id, "type": typ, "title": title, "topic": topic, "fact_key": fk, "qualifiers": q, "truth": truth, "vault": vault, "expires_at": exp}));
        }
    }
    let mut confirmed = Vec::new();
    let mut disputed = Vec::new();
    for n in &rows {
        if let Some(others) = disputed_keys.get(&n.key) {
            let mut v = item(n, "disputed", now);
            v["conflicts_with"] = json!(others);
            disputed.push(v);
        } else if let Some(chk) = open_check_keys.get(&n.key) {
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

/// 질의 → 씨앗 노드 (키 · urn_id · 제목 유사).
pub async fn seed_nodes(
    kg: &PgPool,
    query: &str,
    vaults: Option<&[String]>,
) -> AppResult<Vec<String>> {
    let exact: Vec<String> = sqlx::query_scalar("SELECT key FROM nodes WHERE kind = 'concept' AND (key = $1 OR urn_id = $1 OR fact_key = $1) AND ($2::text[] IS NULL OR vault = ANY($2))")
        .bind(query)
        .bind(vaults)
        .fetch_all(kg)
        .await
        .map_err(db_err)?;
    if !exact.is_empty() {
        return Ok(exact);
    }
    let hits = tting_os_search::fetch::kg_keyword(kg, query, vaults, 5).await?;
    Ok(hits.into_iter().map(|h| h.key).collect())
}

pub async fn trace_history(
    kg: &PgPool,
    a: &TraceArgs,
    seeds: &[String],
    vaults: Option<&[String]>,
) -> AppResult<Value> {
    let as_of = a.as_of.as_deref().and_then(tting_os_vault::okf::parse_time);
    let hops = a.hops.unwrap_or(5).clamp(1, 5);
    let limit = a.limit.unwrap_or(50).clamp(1, 200);
    let rels: Vec<String> = LINEAGE_RELS.iter().map(|s| s.to_string()).collect();
    let keys: Vec<String> = sqlx::query_scalar(
        "WITH RECURSIVE walk(key, depth) AS (
           SELECT unnest($1::text[]), 0
           UNION
           SELECT CASE WHEN e.src = w.key THEN e.dst ELSE e.src END, w.depth + 1
           FROM walk w JOIN edges e ON e.kind = 'rel' AND e.rel = ANY($2) AND w.key IN (e.src, e.dst)
           WHERE w.depth < $3
         ) SELECT DISTINCT key FROM walk",
    )
    .bind(seeds)
    .bind(&rels)
    .bind(hops as i32)
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let sql = format!(
        "{NODE_SELECT} WHERE n.key = ANY($1) AND n.kind IN ('concept','placeholder') AND ($2::text[] IS NULL OR n.vault = ANY($2) OR n.vault IS NULL)
           AND ($3::timestamptz IS NULL OR COALESCE(n.phenomenon_at, n.result_at) <= $3)
         ORDER BY COALESCE(n.phenomenon_at, n.result_at) ASC NULLS LAST, n.key LIMIT $4"
    );
    let nodes: Vec<NodeRow> = sqlx::query_as(&sql)
        .bind(&keys)
        .bind(vaults)
        .bind(as_of)
        .bind(limit)
        .fetch_all(kg)
        .await
        .map_err(db_err)?;
    let inset: BTreeSet<&str> = nodes.iter().map(|n| n.key.as_str()).collect();
    let edges: Vec<(String, String, String, bool)> = sqlx::query_as("SELECT src, dst, rel, inferred FROM edges WHERE kind = 'rel' AND rel = ANY($1) AND src = ANY($2) AND dst = ANY($2) ORDER BY src, dst, rel")
        .bind(&rels)
        .bind(&keys)
        .fetch_all(kg)
        .await
        .map_err(db_err)?;
    let edges: Vec<_> = edges
        .into_iter()
        .filter(|e| inset.contains(e.0.as_str()) && inset.contains(e.1.as_str()))
        .collect();
    let timeline: Vec<Value> = nodes
        .iter()
        .map(|n| {
            let sup: BTreeSet<&str> = edges.iter().filter(|e| e.0 == n.key && e.2 == "supersedes").map(|e| e.1.as_str()).chain(edges.iter().filter(|e| e.1 == n.key && e.2 == "superseded_by").map(|e| e.0.as_str())).collect();
            let by: BTreeSet<&str> = edges.iter().filter(|e| e.0 == n.key && e.2 == "superseded_by").map(|e| e.1.as_str()).chain(edges.iter().filter(|e| e.1 == n.key && e.2 == "supersedes").map(|e| e.0.as_str())).collect();
            json!({
                "key": n.key, "urn_id": n.urn_id, "type": n.typ, "title": n.title, "status": n.status, "rank": n.rank,
                "phenomenon_at": n.phenomenon_at, "result_at": n.result_at, "supersedes": sup, "superseded_by": by,
                "seed": seeds.contains(&n.key),
            })
        })
        .collect();
    let lineage: Vec<Value> = edges
        .iter()
        .map(|(s, d, r, i)| json!({"src": s, "dst": d, "rel": r, "inferred": i}))
        .collect();
    Ok(
        json!({"query": a.query.clone().or(a.node_key.clone()), "as_of": as_of, "timeline": timeline, "lineage_edges": lineage}),
    )
}

pub async fn memory_health(
    kg: &PgPool,
    app: Option<&PgPool>,
    now: DateTime<Utc>,
) -> AppResult<Value> {
    let (errors, warnings): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE severity = 'error'), count(*) FILTER (WHERE severity = 'warn') FROM validation_issues",
    )
    .fetch_one(kg)
    .await
    .map_err(db_err)?;
    let open_conflicts: i64 = match app {
        Some(p) => sqlx::query_scalar(
            "SELECT count(*) FROM knowledge_checks WHERE state = 'open' AND verdict <> 'pending'",
        )
        .fetch_one(p)
        .await
        .unwrap_or(0),
        None => 0,
    };
    #[derive(sqlx::FromRow)]
    struct C {
        total: i64,
        urn: i64,
        time_axis: i64,
        quals: i64,
        orphans: i64,
        embedded: i64,
        stale: i64,
        hot: i64,
        warm: i64,
        cold: i64,
    }
    let c: C = sqlx::query_as(
        "SELECT count(*) AS total,
           count(*) FILTER (WHERE urn_id IS NOT NULL) AS urn,
           count(*) FILTER (WHERE phenomenon_at IS NOT NULL OR result_at IS NOT NULL) AS time_axis,
           count(*) FILTER (WHERE qualifiers <> '{}'::jsonb) AS quals,
           count(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM edges e WHERE (e.src = n.key OR e.dst = n.key) AND e.kind IN ('ref','rel'))) AS orphans,
           count(*) FILTER (WHERE EXISTS (SELECT 1 FROM kg_embeddings k WHERE k.node_key = n.key)) AS embedded,
           count(*) FILTER (WHERE stale_after IS NOT NULL AND stale_after < $1) AS stale,
           count(*) FILTER (WHERE index_tier = 'hot') AS hot,
           count(*) FILTER (WHERE index_tier = 'warm') AS warm,
           count(*) FILTER (WHERE index_tier = 'cold') AS cold
         FROM nodes n WHERE kind = 'concept'",
    )
    .bind(now)
    .fetch_one(kg)
    .await
    .map_err(db_err)?;
    let rate = |x: i64| {
        if c.total == 0 {
            0.0
        } else {
            ((x as f64 / c.total as f64) * 1000.0).round() / 1000.0
        }
    };
    Ok(json!({
        "checked_at": now,
        "accuracy": {"validation_errors": errors, "validation_warnings": warnings, "open_conflicts": open_conflicts},
        "completeness": {
            "total_concepts": c.total,
            "urn_id_fill_rate": rate(c.urn),
            "time_axis_fill_rate": rate(c.time_axis),
            "qualifiers_fill_rate": rate(c.quals),
            "orphan_node_rate": rate(c.orphans),
            "embedding_coverage_rate": rate(c.embedded),
        },
        "timeliness": {"stale_concepts": c.stale, "tiers": {"hot": c.hot, "warm": c.warm, "cold": c.cold}},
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

pub async fn graph(kg: &PgPool, a: &GraphArgs) -> AppResult<Value> {
    #[derive(sqlx::FromRow)]
    struct Rw {
        key: String,
        #[sqlx(rename = "type")]
        typ: Option<String>,
        title: Option<String>,
        index_tier: String,
        path: Option<String>,
    }
    let rows: Vec<Rw> = sqlx::query_as(
        "SELECT key, type, title, index_tier, path FROM nodes WHERE kind = 'concept'
           AND ($1::text[] IS NULL OR type = ANY($1)) AND ($2::text IS NULL OR index_tier = $2)
           AND ($3::text IS NULL OR similarity(COALESCE(title,''), $3) > 0.1 OR strpos(lower(COALESCE(title,'') || ' ' || COALESCE(description,'')), lower($3)) > 0)
         ORDER BY key LIMIT 3000",
    )
    .bind(&a.types)
    .bind(&a.tier)
    .bind(&a.q)
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let keys: Vec<String> = rows.iter().map(|r| r.key.clone()).collect();
    let edges: Vec<(String, String, String, String, bool)> = sqlx::query_as(
        "SELECT src, dst, kind, rel, inferred FROM edges WHERE kind IN ('ref','rel') AND src = ANY($1) AND dst = ANY($1) ORDER BY src, dst",
    )
    .bind(&keys)
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let mut deg: HashMap<&str, usize> = HashMap::new();
    for e in &edges {
        *deg.entry(e.0.as_str()).or_default() += 1;
        *deg.entry(e.1.as_str()).or_default() += 1;
    }
    // GraphRAG 커뮤니티 요약 (knowledge/community/*.md) — 구성원 경로 → 커뮤니티
    let comm_rows: Vec<(String, Option<String>, Option<String>, Value)> = sqlx::query_as(
        "SELECT key, title, description, frontmatter->'community' FROM nodes WHERE kind = 'concept' AND frontmatter ? 'community' ORDER BY key",
    )
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let mut comm_of: HashMap<String, String> = HashMap::new();
    let mut communities: Vec<Value> = Vec::new();
    let mut comm_summary: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for (key, title, desc, c) in &comm_rows {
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
        comm_summary.insert(id.to_string(), (title.clone(), desc.clone()));
        communities.push(json!({"id": id, "key": key, "label": title, "summary": desc, "size": c.get("size"), "cluster": c.get("cluster")}));
    }
    let mut clusters: BTreeMap<String, usize> = BTreeMap::new();
    let mut cluster_comm: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let nodes: Vec<Value> = rows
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
    let mut hubs: Vec<(&str, usize)> = deg.into_iter().collect();
    hubs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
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
        "nodes": nodes,
        "edges": edges.iter().map(|(s, d, k, r, i)| json!({"src": s, "dst": d, "kind": k, "rel": r, "inferred": i})).collect::<Vec<_>>(),
        "clusters": clusters,
        "communities": communities,
        // 화면 계약: { key, title, degree }
        "hubs": hubs.into_iter().take(10).map(|(k, d)| {
            let title = rows.iter().find(|r| r.key == k).and_then(|r| r.title.clone()).unwrap_or_else(|| k.to_string());
            json!({"key": k, "title": title, "degree": d})
        }).collect::<Vec<_>>(),
    }))
}

/// 노드 하나 (본문은 vault 파일에서 지연 로드).
pub async fn node(kg: &PgPool, vault_root: &std::path::Path, key: &str) -> AppResult<Value> {
    let sql = format!("{NODE_SELECT} WHERE n.key = $1");
    let n: NodeRow = sqlx::query_as(&sql)
        .bind(key)
        .fetch_optional(kg)
        .await
        .map_err(db_err)?
        .ok_or_else(|| tting_os_base::AppError::not_found(format!("node {key}")))?;
    let body = n
        .path
        .as_deref()
        .and_then(|p| std::fs::read_to_string(vault_root.join(p)).ok())
        .map(|t| tting_os_vault::fm::split(&t).1.trim().to_string());
    let sources: Vec<(String, Option<String>, String)> =
        sqlx::query_as("SELECT d.key, d.title, e.rel FROM edges e JOIN nodes d ON d.key = e.dst WHERE e.src = $1 AND e.kind = 'source' ORDER BY d.key")
            .bind(key)
            .fetch_all(kg)
            .await
            .map_err(db_err)?;
    let nb: Vec<(String, Option<String>, Option<String>, String, String, String, bool, String)> = sqlx::query_as(
        "SELECT o.key, o.title, o.type, o.kind, e.kind, e.rel, e.inferred, CASE WHEN e.src = $1 THEN 'out' ELSE 'in' END
         FROM edges e JOIN nodes o ON o.key = CASE WHEN e.src = $1 THEN e.dst ELSE e.src END
         WHERE (e.src = $1 OR e.dst = $1) AND e.kind IN ('ref','rel','contains') ORDER BY e.kind, e.rel, o.key LIMIT 200",
    )
    .bind(key)
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let mut node = item(
        &n,
        if n.status.as_deref() == Some("deprecated") {
            "deprecated"
        } else {
            "confirmed"
        },
        Utc::now(),
    );
    node["body"] = json!(body);
    node["index_tier"] = json!(n.index_tier);
    Ok(json!({
        "node": node,
        "meta": n.frontmatter,
        "sources": sources.iter().map(|(k, t, r)| json!({"key": k, "url": k.strip_prefix("url:"), "title": t, "id": r})).collect::<Vec<_>>(),
        "neighbors": nb.iter().map(|(k, t, ty, nk, ek, r, i, dir)| json!({"key": k, "title": t, "type": ty, "kind": nk, "edge": ek, "rel": r, "inferred": i, "direction": dir})).collect::<Vec<_>>(),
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
    fn audience_blocks_personal() {
        let cfg: Config =
            tting_os_config::parse("vaults:\n  work: {}\n  home:\n    personal: true\n").unwrap();
        assert_eq!(allowed_vaults(&cfg, "team"), Some(vec!["work".to_string()]));
        assert_eq!(
            allowed_vaults(&cfg, "external"),
            Some(vec!["work".to_string()])
        );
        assert_eq!(allowed_vaults(&cfg, "personal"), None);
    }
}
