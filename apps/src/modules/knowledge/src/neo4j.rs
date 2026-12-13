//! Neo4j 5+ / AuraDB 색인기 — APOC 없는 Cypher 5 + UNWIND 배치.
//!
//! 원본은 Postgres `kg` (vault 파생) 이고, Neo4j 는 그 거울이다. 읽기가 실패하면 호출 쪽이 Postgres 로 폴백한다.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use neo4rs::{BoltType, ConfigBuilder, Graph, query};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const READ_TIMEOUT: Duration = Duration::from_secs(4);
pub const SEMANTIC_MIN: f64 = 0.86;

fn ne(e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("Neo4j: {e}"))
}

/// Neo4j 접속 정보. 주소 · 사용자 · DB 는 `config.yml` `kg.neo4j`, 비밀번호는 키 저장소 `kg/neo4j_password` (02 §3).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct NeoConn {
    pub uri: String,
    pub user: String,
    pub password: String,
    pub database: Option<String>,
}

pub fn configured(s: Option<&NeoConn>) -> Option<&NeoConn> {
    s.filter(|n| !n.uri.trim().is_empty())
}

pub async fn connect(s: &NeoConn) -> AppResult<Graph> {
    let cfg = ConfigBuilder::default()
        .uri(s.uri.trim())
        .user(if s.user.is_empty() {
            "neo4j"
        } else {
            s.user.as_str()
        })
        .password(s.password.as_str())
        .db(s
            .database
            .clone()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "neo4j".into()))
        .max_connections(4)
        .build()
        .map_err(ne)?;
    let g = tokio::time::timeout(CONNECT_TIMEOUT, Graph::connect(cfg))
        .await
        .map_err(|_| ne("연결 시간 초과"))?
        .map_err(ne)?;
    Ok(g)
}

async fn run(g: &Graph, q: neo4rs::Query) -> AppResult<()> {
    g.run(q).await.map_err(ne)
}

async fn rows(g: &Graph, q: neo4rs::Query) -> AppResult<Vec<neo4rs::Row>> {
    let mut s = g.execute(q).await.map_err(ne)?;
    let mut out = Vec::new();
    while let Some(r) = s.next().await.map_err(ne)? {
        out.push(r);
    }
    Ok(out)
}

/// 2 constraints · 4 btree · cjk fulltext · 1024d cosine vector (멱등).
const SCHEMA: [&str; 8] = [
    "CREATE CONSTRAINT tting_os_node_key IF NOT EXISTS FOR (n:KnowledgeNode) REQUIRE n.key IS UNIQUE",
    "CREATE CONSTRAINT tting_os_bundle_name IF NOT EXISTS FOR (b:Bundle) REQUIRE b.name IS UNIQUE",
    "CREATE INDEX tting_os_node_urn IF NOT EXISTS FOR (n:KnowledgeNode) ON (n.urn_id)",
    "CREATE INDEX tting_os_node_tier IF NOT EXISTS FOR (n:KnowledgeNode) ON (n.index_tier)",
    "CREATE INDEX tting_os_node_type IF NOT EXISTS FOR (n:KnowledgeNode) ON (n.type)",
    "CREATE INDEX tting_os_node_folder IF NOT EXISTS FOR (n:KnowledgeNode) ON (n.folder)",
    "CREATE FULLTEXT INDEX tting_os_concept_fulltext IF NOT EXISTS FOR (n:KnowledgeNode) ON EACH [n.title, n.urn_id, n.qualifiers_text, n.folder] OPTIONS {indexConfig: {`fulltext.analyzer`: 'cjk'}}",
    "CREATE VECTOR INDEX tting_os_concept_embedding IF NOT EXISTS FOR (n:KnowledgeNode) ON (n.embedding) OPTIONS {indexConfig: {`vector.dimensions`: 1024, `vector.similarity_function`: 'cosine'}}",
];

async fn ensure_schema(g: &Graph) -> AppResult<()> {
    for s in SCHEMA {
        run(g, query(s)).await?;
    }
    Ok(())
}

/// 보조 라벨 (`Decision`, `WorkItem`, `Concept` …). 영숫자만.
pub fn label(s: &str) -> String {
    s.split(['_', '-', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(f) => f
                    .to_uppercase()
                    .chain(c.flat_map(|x| x.to_lowercase()))
                    .collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<String>()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "concept" => "Concept",
        "index" => "Index",
        "log" => "Log",
        "url" => "SourceUrl",
        "tag" => "Tag",
        _ => "Placeholder",
    }
}

fn bolt(v: Value) -> AppResult<BoltType> {
    BoltType::try_from(v).map_err(|e| AppError::internal(format!("bolt conversion: {e}")))
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct NeoSyncReport {
    pub skipped: bool,
    pub commit: String,
    pub nodes: usize,
    pub edges: usize,
    pub vectors: usize,
    pub removed: i64,
    pub ms: u128,
}

/// Postgres kg → Neo4j 거울. `sync_commit` 이 같으면 건너뛴다 (`force` 제외).
pub async fn sync(pg: &PgPool, g: &Graph, force: bool, embed: bool) -> AppResult<NeoSyncReport> {
    let t0 = Instant::now();
    ensure_schema(g).await?;
    let commit: String =
        sqlx::query_scalar("SELECT last_applied_commit FROM sync_state WHERE only_row")
            .fetch_optional(pg)
            .await
            .map_err(db_err)?
            .unwrap_or_default();
    let reacc: i64 = sqlx::query_scalar("SELECT count(*) FROM edges WHERE origin = 'reaccumulate'")
        .fetch_one(pg)
        .await
        .map_err(db_err)?;
    let commit = format!("{commit}+r{reacc}+e{}", embed as u8);
    let mut rep = NeoSyncReport {
        commit: commit.clone(),
        ..Default::default()
    };
    if !force {
        let r = rows(
            g,
            query("MATCH (m:TtingOsMeta {id: 'sync'}) RETURN m.commit AS c"),
        )
        .await?;
        if r.first().and_then(|x| x.get::<String>("c").ok()).as_deref() == Some(commit.as_str()) {
            rep.skipped = true;
            return Ok(rep);
        }
    }
    #[derive(sqlx::FromRow)]
    struct N {
        key: String,
        bundle: Option<String>,
        kind: String,
        urn_id: Option<String>,
        #[sqlx(rename = "type")]
        typ: Option<String>,
        title: Option<String>,
        status: Option<String>,
        rank: String,
        qualifiers: Value,
        index_tier: String,
        path: Option<String>,
        vault: Option<String>,
        fact_key: Option<String>,
        pinned: bool,
        phenomenon_at: Option<String>,
        result_at: Option<String>,
        vector: Option<String>,
    }
    let model: Option<String> = sqlx::query_scalar(
        "SELECT model FROM kg_embeddings GROUP BY model ORDER BY count(*) DESC LIMIT 1",
    )
    .fetch_optional(pg)
    .await
    .map_err(db_err)?;
    let nodes: Vec<N> = sqlx::query_as(
        "SELECT n.key, n.bundle, n.kind, n.urn_id, n.type, n.title, n.status, n.rank, n.qualifiers, n.index_tier, n.path, n.vault, n.fact_key, n.pinned,
                n.phenomenon_at::text AS phenomenon_at, n.result_at::text AS result_at,
                CASE WHEN $1 THEN e.vector::text END AS vector
         FROM nodes n LEFT JOIN kg_embeddings e ON e.node_key = n.key AND e.model = $2 ORDER BY n.key",
    )
    .bind(embed)
    .bind(&model)
    .fetch_all(pg)
    .await
    .map_err(db_err)?;
    let mut groups: BTreeMap<(String, String), Vec<Value>> = BTreeMap::new();
    for n in &nodes {
        let folder = crate::queries::cluster_of(n.path.as_deref());
        let qt = n
            .qualifiers
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, v)| {
                        format!(
                            "{k}:{}",
                            v.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let vector = n
            .vector
            .as_deref()
            .map(crate::embed::parse_vec)
            .filter(|v| v.len() == crate::embed::EMBED_DIM);
        if vector.is_some() {
            rep.vectors += 1;
        }
        let props = json!({
            "key": n.key, "bundle": n.bundle, "kind": n.kind, "urn_id": n.urn_id, "type": n.typ, "title": n.title, "status": n.status,
            "rank": n.rank, "qualifiers_text": qt, "qualifiers": n.qualifiers.to_string(), "index_tier": n.index_tier, "path": n.path,
            "vault": n.vault, "fact_key": n.fact_key, "pinned": n.pinned, "folder": folder,
            "phenomenon_at": n.phenomenon_at, "result_at": n.result_at, "embedding": vector, "sync_commit": commit,
        });
        let tl = n
            .typ
            .as_deref()
            .map(label)
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        groups
            .entry((kind_label(&n.kind).to_string(), tl))
            .or_default()
            .push(props);
    }
    for ((kl, tl), rs) in groups {
        let labels = if tl.is_empty() {
            format!(":{kl}")
        } else {
            format!(":{kl}:{tl}")
        };
        for chunk in rs.chunks(500) {
            let q = query(&format!(
                "UNWIND $rows AS r MERGE (n:KnowledgeNode {{key: r.key}}) SET n += r, n{labels}
                 WITH n, r WHERE r.bundle IS NOT NULL MERGE (b:Bundle {{name: r.bundle}}) MERGE (n)-[:IN_BUNDLE]->(b)"
            ))
            .param("rows", bolt(Value::Array(chunk.to_vec()))?);
            run(g, q).await?;
        }
    }
    rep.nodes = nodes.len();
    let edges: Vec<(String, String, String, String, bool, String)> =
        sqlx::query_as("SELECT src, dst, kind, rel, inferred, origin FROM edges ORDER BY src, dst")
            .fetch_all(pg)
            .await
            .map_err(db_err)?;
    let (related, links): (Vec<_>, Vec<_>) = edges
        .iter()
        .partition(|e| e.3 == "related" && e.5 == "reaccumulate");
    for (typ, set) in [("LINK", links), ("RELATED", related)] {
        let rows: Vec<Value> = set.iter().map(|(s, d, k, r, i, o)| json!({"src": s, "dst": d, "kind": k, "rel": r, "inferred": i, "origin": o})).collect();
        for chunk in rows.chunks(1000) {
            let q = query(&format!(
                "UNWIND $rows AS r MATCH (a:KnowledgeNode {{key: r.src}}), (b:KnowledgeNode {{key: r.dst}})
                 MERGE (a)-[x:{typ} {{kind: r.kind, rel: r.rel}}]->(b) SET x.inferred = r.inferred, x.origin = r.origin, x.sync_commit = $commit"
            ))
            .param("rows", bolt(Value::Array(chunk.to_vec()))?)
            .param("commit", commit.clone());
            run(g, q).await?;
        }
    }
    rep.edges = edges.len();
    let r = rows(g, query("MATCH (n:KnowledgeNode) WHERE n.sync_commit <> $c WITH n, n.key AS k DETACH DELETE n RETURN count(k) AS c").param("c", commit.clone())).await?;
    rep.removed = r.first().and_then(|x| x.get::<i64>("c").ok()).unwrap_or(0);
    run(
        g,
        query("MATCH ()-[x:LINK|RELATED]->() WHERE x.sync_commit <> $c DELETE x")
            .param("c", commit.clone()),
    )
    .await?;
    run(
        g,
        query("MATCH (b:Bundle) WHERE NOT (b)<-[:IN_BUNDLE]-() DELETE b"),
    )
    .await?;
    run(
        g,
        query("MERGE (m:TtingOsMeta {id: 'sync'}) SET m.commit = $c, m.at = datetime()")
            .param("c", commit),
    )
    .await?;
    rep.ms = t0.elapsed().as_millis();
    Ok(rep)
}

/// 3채널 GraphRAG: cjk fulltext(+CONTAINS 보완) · 벡터 · 1홉 이웃.
pub async fn search(
    g: &Graph,
    q: &str,
    qvec: Option<&[f32]>,
    vaults: Option<&[String]>,
    limit: i64,
) -> AppResult<Vec<Value>> {
    let vaults_v: Value = match vaults {
        Some(v) => json!(v),
        None => Value::Null,
    };
    let mut hits: Hits = BTreeMap::new();
    let lucene: String = q
        .chars()
        .map(|c| {
            if "+-&|!(){}[]^\"~*?:\\/".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    if !lucene.trim().is_empty() {
        let ft = rows(
            g,
            query(
                "CALL db.index.fulltext.queryNodes('tting_os_concept_fulltext', $q) YIELD node, score
                 WHERE node.kind = 'concept' AND ($vaults IS NULL OR node.vault IN $vaults)
                 RETURN node.key AS key, node.title AS title, node.type AS type, node.urn_id AS urn_id ORDER BY score DESC LIMIT $limit",
            )
            .param("q", lucene.trim())
            .param("vaults", bolt(vaults_v.clone())?)
            .param("limit", limit),
        )
        .await?;
        add_hits(&mut hits, ft, "keyword", 1.0);
    }
    let contains = rows(
        g,
        query(
            "MATCH (n:KnowledgeNode {kind: 'concept'}) WHERE toLower(n.title) CONTAINS toLower($q) AND ($vaults IS NULL OR n.vault IN $vaults)
             RETURN n.key AS key, n.title AS title, n.type AS type, n.urn_id AS urn_id LIMIT $limit",
        )
        .param("q", q)
        .param("vaults", bolt(vaults_v.clone())?)
        .param("limit", limit),
    )
    .await?;
    add_hits(&mut hits, contains, "keyword", 1.0);
    if let Some(v) = qvec {
        let vs = rows(
            g,
            query(
                "CALL db.index.vector.queryNodes('tting_os_concept_embedding', $k, $v) YIELD node, score
                 WHERE ($vaults IS NULL OR node.vault IN $vaults)
                 RETURN node.key AS key, node.title AS title, node.type AS type, node.urn_id AS urn_id ORDER BY score DESC",
            )
            .param("k", limit)
            .param("v", v.iter().map(|x| *x as f64).collect::<Vec<f64>>())
            .param("vaults", bolt(vaults_v.clone())?),
        )
        .await?;
        add_hits(&mut hits, vs, "semantic", 1.0);
    }
    let seeds: Vec<String> = {
        let mut s: Vec<(&String, &f64)> = hits.iter().map(|(k, v)| (k, &v.1)).collect();
        s.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
        s.into_iter().take(5).map(|x| x.0.clone()).collect()
    };
    if !seeds.is_empty() {
        let nb = rows(
            g,
            query(
                "MATCH (s:KnowledgeNode)-[x:LINK|RELATED]-(n:KnowledgeNode {kind: 'concept'}) WHERE s.key IN $seeds AND NOT n.key IN $seeds
                   AND (type(x) = 'RELATED' OR x.kind IN ['ref','rel']) AND ($vaults IS NULL OR n.vault IN $vaults)
                 RETURN n.key AS key, n.title AS title, n.type AS type, n.urn_id AS urn_id, count(*) AS c ORDER BY c DESC LIMIT $limit",
            )
            .param("seeds", seeds)
            .param("vaults", bolt(vaults_v)?)
            .param("limit", limit),
        )
        .await?;
        add_hits(&mut hits, nb, "graph", 0.8);
    }
    let mut out: Vec<Value> = hits
        .into_values()
        .map(|(mut v, s, ch)| {
            v["score"] = json!((s * 10000.0).round() / 10000.0);
            v["channels"] = json!(ch);
            v
        })
        .collect();
    out.sort_by(|a, b| {
        b["score"]
            .as_f64()
            .partial_cmp(&a["score"].as_f64())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit as usize);
    Ok(out)
}

type Hits = BTreeMap<String, (Value, f64, Vec<&'static str>)>;

fn add_hits(hits: &mut Hits, rs: Vec<neo4rs::Row>, ch: &'static str, w: f64) {
    for (i, r) in rs.iter().enumerate() {
        let Ok(key) = r.get::<String>("key") else {
            continue;
        };
        let e = hits.entry(key.clone()).or_insert_with(|| {
            (json!({"key": key, "title": r.get::<String>("title").ok(), "type": r.get::<String>("type").ok(), "urn_id": r.get::<String>("urn_id").ok()}), 0.0, Vec::new())
        });
        e.1 += w / (60.0 + i as f64 + 1.0);
        if !e.2.contains(&ch) {
            e.2.push(ch);
        }
    }
}

/// 가변 길이 계보 (`*1..hops`, hops ≤ 5).
pub async fn lineage(g: &Graph, query_s: &str, hops: i64) -> AppResult<Value> {
    let hops = hops.clamp(1, 5);
    let seeds = rows(
        g,
        query("MATCH (n:KnowledgeNode) WHERE n.key = $q OR n.urn_id = $q OR toLower(n.title) CONTAINS toLower($q) RETURN n.key AS key LIMIT 5").param("q", query_s),
    )
    .await?;
    let seeds: Vec<String> = seeds
        .iter()
        .filter_map(|r| r.get::<String>("key").ok())
        .collect();
    let rs = rows(
        g,
        query(&format!(
            "MATCH p = (s:KnowledgeNode)-[:LINK*1..{hops}]-(t:KnowledgeNode) WHERE s.key IN $seeds
               AND all(r IN relationships(p) WHERE r.kind = 'rel')
             UNWIND relationships(p) AS r
             WITH DISTINCT r RETURN startNode(r).key AS src, endNode(r).key AS dst, r.rel AS rel, r.inferred AS inferred LIMIT 500"
        ))
        .param("seeds", seeds.clone()),
    )
    .await?;
    let edges: Vec<Value> = rs
        .iter()
        .map(|r| json!({"src": r.get::<String>("src").ok(), "dst": r.get::<String>("dst").ok(), "rel": r.get::<String>("rel").ok(), "inferred": r.get::<bool>("inferred").ok()}))
        .collect();
    Ok(json!({"backend": "neo4j", "seeds": seeds, "hops": hops, "edges": edges}))
}

pub async fn status(g: &Graph) -> AppResult<Value> {
    let n = rows(g, query("MATCH (n:KnowledgeNode) RETURN count(n) AS c")).await?;
    let e = rows(
        g,
        query("MATCH ()-[x:LINK|RELATED]->() RETURN count(x) AS c"),
    )
    .await?;
    let m = rows(
        g,
        query("MATCH (m:TtingOsMeta {id: 'sync'}) RETURN m.commit AS commit, toString(m.at) AS at"),
    )
    .await?;
    let v = rows(
        g,
        query("MATCH (n:KnowledgeNode) WHERE n.embedding IS NOT NULL RETURN count(n) AS c"),
    )
    .await?;
    Ok(json!({
        "reachable": true,
        "nodes": n.first().and_then(|r| r.get::<i64>("c").ok()),
        "edges": e.first().and_then(|r| r.get::<i64>("c").ok()),
        "vectors": v.first().and_then(|r| r.get::<i64>("c").ok()),
        "commit": m.first().and_then(|r| r.get::<String>("commit").ok()),
        "synced_at": m.first().and_then(|r| r.get::<String>("at").ok()),
    }))
}

/// `settings.test_neo4j` — 연결 + `RETURN 1`.
pub async fn test(s: &NeoConn) -> Value {
    let t0 = Instant::now();
    let r = async {
        let g = connect(s).await?;
        let rs = tokio::time::timeout(READ_TIMEOUT, rows(&g, query("RETURN 1 AS ok")))
            .await
            .map_err(|_| ne("응답 시간 초과"))??;
        AppResult::Ok(rs.first().and_then(|r| r.get::<i64>("ok").ok()) == Some(1))
    }
    .await;
    match r {
        Ok(ok) => json!({"ok": ok, "latency_ms": t0.elapsed().as_millis(), "detail": "연결됨"}),
        Err(e) => {
            json!({"ok": false, "latency_ms": t0.elapsed().as_millis(), "detail": e.to_string()})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label("work_item"), "WorkItem");
        assert_eq!(label("decision"), "Decision");
        assert_eq!(label("x;DROP"), "Xdrop");
    }
}
