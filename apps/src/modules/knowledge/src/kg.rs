//! `kg sync` — vault export → TBox 검증(validation_issues) → inferEdges → upsert · 낡은 노드 제거.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::hash::embed_text_hash;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_vault::{Export, ExportNode};

use crate::index::{Owl2VecInput, TierInput, compute_index_tier, owl2vec_text};
use crate::ontology::{Sev, TBox, VEdge, VNode};

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncReport {
    pub skipped: bool,
    pub commit: String,
    pub nodes: usize,
    pub concepts: usize,
    pub edges: usize,
    pub inferred: usize,
    pub removed: usize,
    pub validation_errors: usize,
    pub validation_warnings: usize,
    pub embed: Option<crate::embed::EmbedReport>,
    pub neo4j: Option<Value>,
}

fn t(s: &Option<String>) -> Option<DateTime<Utc>> {
    s.as_deref().and_then(tting_os_vault::okf::parse_time)
}

fn vnodes(ex: &Export) -> Vec<VNode> {
    ex.nodes
        .iter()
        .map(|n| VNode {
            key: n.key.clone(),
            kind: n.kind.clone(),
            typ: n.typ.clone(),
            urn_id: n.urn_id.clone(),
            fact_key: n.fact_key.clone(),
            phenomenon_at: t(&n.phenomenon_at),
            result_at: t(&n.result_at),
        })
        .collect()
}

fn tier_of(n: &ExportNode, tbox: &TBox, now: DateTime<Utc>) -> &'static str {
    let state = n.frontmatter.get("state").and_then(Value::as_str);
    compute_index_tier(
        &TierInput {
            kind: &n.kind,
            typ: n.typ.as_deref(),
            status: n.status.as_deref(),
            rank: Some(n.rank.as_str()),
            pinned: n.pinned,
            state,
            phenomenon_at: t(&n.phenomenon_at),
            result_at: t(&n.result_at),
            stale_after: t(&n.stale_after),
            explicit: n.frontmatter.get("index_tier").and_then(Value::as_str),
        },
        tbox,
        now,
    )
}

/// 적재. `force` 가 아니면 같은 commit(내용 요약 해시) 은 건너뛴다.
pub async fn sync_export(
    pool: &PgPool,
    tbox: &TBox,
    ex: &Export,
    force: bool,
    now: DateTime<Utc>,
) -> AppResult<SyncReport> {
    let commit = format!("{}-tbox{}", ex.digest(), tbox.version);
    let last: Option<String> =
        sqlx::query_scalar("SELECT last_applied_commit FROM sync_state WHERE only_row")
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    let mut rep = SyncReport {
        commit: commit.clone(),
        ..Default::default()
    };
    if !force && last.as_deref() == Some(commit.as_str()) {
        rep.skipped = true;
        return Ok(rep);
    }
    // 1) TBox 검증 (sync 는 막지 않는다)
    let rel_edges: Vec<VEdge> = ex
        .edges
        .iter()
        .filter(|e| e.kind == "rel")
        .map(|e| VEdge {
            src: e.src.clone(),
            dst: e.dst.clone(),
            rel: e.rel.clone(),
        })
        .collect();
    let issues = tbox.validate(&vnodes(ex), &rel_edges);
    rep.validation_errors = issues.iter().filter(|i| i.severity == Sev::Error).count();
    rep.validation_warnings = issues.len() - rep.validation_errors;
    // 2) 추론
    let explicit: Vec<(String, String, String)> = rel_edges
        .iter()
        .map(|e| (e.src.clone(), e.dst.clone(), e.rel.clone()))
        .collect();
    let inferred = tbox.infer(&explicit);
    rep.inferred = inferred.len();

    let mut tx = pool.begin().await.map_err(db_err)?;
    // 3) 낡은 노드 제거 (간선은 CASCADE). doc_id 유일 인덱스 충돌을 피하려고 upsert 전에.
    let keys: Vec<String> = ex.nodes.iter().map(|n| n.key.clone()).collect();
    let removed = sqlx::query("DELETE FROM nodes WHERE NOT (key = ANY($1))")
        .bind(&keys)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    rep.removed = removed.rows_affected() as usize;
    for b in &ex.bundles {
        sqlx::query("INSERT INTO bundles (name, root) VALUES ($1, $2) ON CONFLICT (name) DO UPDATE SET root = EXCLUDED.root")
            .bind(&b.name)
            .bind(&b.root)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    // 4) 노드 upsert (배치)
    let rows: Vec<Value> = ex
        .nodes
        .iter()
        .map(|n| {
            json!({
                "key": n.key, "bundle": n.bundle, "kind": n.kind, "doc_id": n.doc_id, "urn_id": n.urn_id, "type": n.typ,
                "title": n.title, "status": n.status, "rank": n.rank, "qualifiers": n.qualifiers,
                "phenomenon_at": t(&n.phenomenon_at), "result_at": t(&n.result_at), "stale_after": t(&n.stale_after),
                "index_tier": tier_of(n, tbox, now), "frontmatter": n.frontmatter, "content_hash": n.content_hash,
                "path": n.path, "description": n.description, "vault": n.vault, "fact_key": n.fact_key, "pinned": n.pinned,
            })
        })
        .collect();
    for chunk in rows.chunks(500) {
        sqlx::query(
            "INSERT INTO nodes (key, bundle, kind, doc_id, urn_id, type, title, status, rank, qualifiers, phenomenon_at, result_at,
                                stale_after, index_tier, frontmatter, content_hash, path, description, vault, fact_key, pinned, sync_commit, pending)
             SELECT x.key, x.bundle, x.kind, x.doc_id, x.urn_id, x.type, x.title, x.status, x.rank, COALESCE(x.qualifiers, '{}'),
                    x.phenomenon_at, x.result_at, x.stale_after, x.index_tier, COALESCE(x.frontmatter, '{}'),
                    decode(x.content_hash, 'hex'), x.path, x.description, x.vault, x.fact_key, COALESCE(x.pinned, false), $2,
                    x.kind = 'placeholder'
             FROM jsonb_to_recordset($1) AS x(key text, bundle text, kind text, doc_id text, urn_id text, type text, title text,
                  status text, rank text, qualifiers jsonb, phenomenon_at timestamptz, result_at timestamptz, stale_after timestamptz,
                  index_tier text, frontmatter jsonb, content_hash text, path text, description text, vault text, fact_key text, pinned boolean)
             ON CONFLICT (key) DO UPDATE SET bundle = EXCLUDED.bundle, kind = EXCLUDED.kind, doc_id = EXCLUDED.doc_id,
               urn_id = EXCLUDED.urn_id, type = EXCLUDED.type, title = EXCLUDED.title, status = EXCLUDED.status, rank = EXCLUDED.rank,
               qualifiers = EXCLUDED.qualifiers, phenomenon_at = EXCLUDED.phenomenon_at, result_at = EXCLUDED.result_at,
               stale_after = EXCLUDED.stale_after, index_tier = EXCLUDED.index_tier, frontmatter = EXCLUDED.frontmatter,
               content_hash = EXCLUDED.content_hash, path = EXCLUDED.path, description = EXCLUDED.description, vault = EXCLUDED.vault,
               fact_key = EXCLUDED.fact_key, pinned = EXCLUDED.pinned, sync_commit = EXCLUDED.sync_commit, pending = EXCLUDED.pending",
        )
        .bind(Value::Array(chunk.to_vec()))
        .bind(&commit)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    sqlx::query("DELETE FROM bundles b WHERE NOT EXISTS (SELECT 1 FROM nodes n WHERE n.bundle = b.name) AND NOT (b.name = ANY($1))")
        .bind(ex.bundles.iter().map(|b| b.name.clone()).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    // 5) 간선: sync 출처는 통째로 다시
    sqlx::query("DELETE FROM edges WHERE origin = 'sync'")
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let mut erows: Vec<Value> = ex.edges.iter().map(|e| json!({"src": e.src, "dst": e.dst, "kind": e.kind, "rel": e.rel, "inferred": false})).collect();
    erows.extend(
        inferred.iter().map(
            |(s, d, r)| json!({"src": s, "dst": d, "kind": "rel", "rel": r, "inferred": true}),
        ),
    );
    rep.edges = erows.len();
    for chunk in erows.chunks(1000) {
        sqlx::query(
            "INSERT INTO edges (src, dst, kind, rel, inferred, origin)
             SELECT x.src, x.dst, x.kind, x.rel, x.inferred, 'sync' FROM jsonb_to_recordset($1) AS x(src text, dst text, kind text, rel text, inferred boolean)
             ON CONFLICT (src, dst, kind, rel) DO UPDATE SET origin = 'sync', inferred = EXCLUDED.inferred",
        )
        .bind(Value::Array(chunk.to_vec()))
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    // 6) 검증 결과
    sqlx::query("DELETE FROM validation_issues")
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let irows: Vec<Value> = issues
        .iter()
        .map(|i| json!({"k": i.node_key, "r": i.rule, "s": i.severity, "m": i.message}))
        .collect();
    if !irows.is_empty() {
        sqlx::query(
            "INSERT INTO validation_issues (node_key, rule, severity, message)
             SELECT x.k, x.r, x.s, x.m FROM jsonb_to_recordset($1) AS x(k text, r text, s text, m text)",
        )
        .bind(Value::Array(irows))
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    sqlx::query(
        "INSERT INTO sync_state (only_row, last_applied_commit, applied_at) VALUES (true, $1, now())
         ON CONFLICT (only_row) DO UPDATE SET last_applied_commit = EXCLUDED.last_applied_commit, applied_at = now()",
    )
    .bind(&commit)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    // 7) OWL2Vec* 해시
    update_embed_hashes(pool).await?;
    rep.nodes = ex.nodes.len();
    rep.concepts = ex.nodes.iter().filter(|n| n.kind == "concept").count();
    set_meta(pool, "last_sync", &serde_json::to_value(&rep)?).await?;
    Ok(rep)
}

/// 개념 노드 OWL2Vec* 텍스트 (DB 기준).
pub async fn owl2vec_texts(pool: &PgPool) -> AppResult<HashMap<String, String>> {
    #[derive(sqlx::FromRow)]
    struct Rw {
        key: String,
        #[sqlx(rename = "type")]
        typ: Option<String>,
        title: Option<String>,
        qualifiers: Value,
        fact_key: Option<String>,
        description: Option<String>,
    }
    let nodes: Vec<Rw> = sqlx::query_as("SELECT key, type, title, qualifiers, fact_key, description FROM nodes WHERE kind = 'concept'").fetch_all(pool).await.map_err(db_err)?;
    let nb: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT e.src, e.rel, COALESCE(d.title, d.urn_id, d.key) FROM edges e JOIN nodes d ON d.key = e.dst WHERE e.kind = 'rel' AND NOT e.inferred",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut by: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (s, r, d) in nb {
        by.entry(s).or_default().push((r, d));
    }
    Ok(nodes
        .into_iter()
        .map(|n| {
            let text = owl2vec_text(&Owl2VecInput {
                typ: n.typ,
                title: n.title.unwrap_or_default(),
                qualifiers: n.qualifiers,
                fact_key: n.fact_key,
                description: n.description,
                neighbors: by.remove(&n.key).unwrap_or_default(),
            });
            (n.key, text)
        })
        .collect())
}

pub async fn update_embed_hashes(pool: &PgPool) -> AppResult<HashMap<String, String>> {
    let texts = owl2vec_texts(pool).await?;
    let rows: Vec<Value> = texts
        .iter()
        .map(|(k, t)| json!({"k": k, "h": embed_text_hash(t)}))
        .collect();
    for chunk in rows.chunks(1000) {
        sqlx::query(
            "UPDATE nodes n SET embed_text_hash = x.h FROM jsonb_to_recordset($1) AS x(k text, h text)
             WHERE n.key = x.k AND n.embed_text_hash IS DISTINCT FROM x.h",
        )
        .bind(Value::Array(chunk.to_vec()))
        .execute(pool)
        .await
        .map_err(db_err)?;
    }
    Ok(texts)
}

pub async fn set_meta(pool: &PgPool, key: &str, v: &Value) -> AppResult<()> {
    sqlx::query("INSERT INTO kg_meta (key, value, updated_at) VALUES ($1, $2, now()) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()")
        .bind(key)
        .bind(v)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}
