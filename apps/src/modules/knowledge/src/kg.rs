//! `kg sync` — vault export → TBox 검증(validation_issues) → inferEdges → `index/graph.sqlite` upsert · 낡은 노드 제거
//! → 전문 검색 색인에 개념 반영.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::embed_text_hash;
use tting_task_manager_db::rusqlite::{OptionalExtension, Transaction, params};
use tting_task_manager_db::{Ms, db_err};
use tting_task_manager_index::{Doc, GraphStore, Indexes};
use tting_task_manager_vault::{Export, ExportNode};

use crate::index::{Owl2VecInput, TierInput, compute_index_tier, owl2vec_text};
use crate::nodes::{self, KNOWLEDGE_EDGE, KNOWLEDGE_NODE, KgNode};
use crate::ontology::{Sev, TBox, VEdge, VNode};

/// 전문 검색 색인에서 kg 개념의 `Doc.kind`.
pub(crate) const CONCEPT_DOC: &str = "concept";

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
}

fn t(s: &Option<String>) -> Option<DateTime<Utc>> {
    s.as_deref()
        .and_then(tting_task_manager_vault::okf::parse_time)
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

fn kg_node(n: &ExportNode, tbox: &TBox, now: DateTime<Utc>, commit: &str) -> KgNode {
    KgNode {
        key: n.key.clone(),
        kind: n.kind.clone(),
        typ: n.typ.clone(),
        title: n.title.clone(),
        bundle: n.bundle.clone(),
        vault: n.vault.clone(),
        doc_id: n.doc_id.clone(),
        urn_id: n.urn_id.clone(),
        fact_key: n.fact_key.clone(),
        description: n.description.clone(),
        status: n.status.clone(),
        rank: n.rank.clone(),
        qualifiers: if n.qualifiers.is_object() {
            n.qualifiers.clone()
        } else {
            json!({})
        },
        frontmatter: if n.frontmatter.is_object() {
            n.frontmatter.clone()
        } else {
            json!({})
        },
        path: n.path.clone(),
        pinned: n.pinned,
        pending: n.kind == "placeholder",
        index_tier: tier_of(n, tbox, now).into(),
        embed_text_hash: None,
        content_hash: n.content_hash.clone(),
        sync_commit: Some(commit.to_string()),
        phenomenon_at: t(&n.phenomenon_at),
        result_at: t(&n.result_at),
        stale_after: t(&n.stale_after),
    }
}

/// 개념 하나가 전문 검색 색인에 남기는 문서. 본문은 설명 · fact_key · urn_id (본문 파일은 색인하지 않는다).
pub(crate) fn concept_doc(n: &KgNode) -> Doc {
    let body = [
        n.description.as_deref(),
        n.fact_key.as_deref(),
        n.urn_id.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("\n");
    Doc {
        id: n.key.clone(),
        kind: CONCEPT_DOC.into(),
        bucket: tting_task_manager_search::fetch::bucket_of_type(n.typ.as_deref()),
        title: n.title.clone().unwrap_or_default(),
        body,
        lang: None,
        at: n.ts().map(|t| t.timestamp_millis()).unwrap_or_default(),
    }
}

pub fn last_commit(g: &GraphStore) -> AppResult<Option<String>> {
    g.read(|c| {
        c.query_row(
            "SELECT last_applied_commit FROM sync_state WHERE only_row = 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)
    })
}

/// 지금 export 에 없는 노드를 지우고 지운 키를 돌려준다. 그 노드에 닿는 간선도 함께.
fn remove_stale(tx: &Transaction<'_>, keys: &[&str]) -> AppResult<Vec<String>> {
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS kg_keep (key TEXT PRIMARY KEY); DELETE FROM temp.kg_keep;",
    )
    .map_err(db_err)?;
    {
        let mut st = tx
            .prepare_cached("INSERT OR IGNORE INTO temp.kg_keep (key) VALUES (?1)")
            .map_err(db_err)?;
        for k in keys {
            st.execute([k]).map_err(db_err)?;
        }
    }
    let removed: Vec<String> = {
        let mut st = tx
            .prepare(&format!(
                "SELECT key FROM nodes WHERE key NOT IN (SELECT key FROM temp.kg_keep) AND {KNOWLEDGE_NODE}"
            ))
            .map_err(db_err)?;
        st.query_map([], |r| r.get(0))
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)?
    };
    tx.execute_batch(&format!(
        "DELETE FROM edges WHERE {KNOWLEDGE_EDGE}
            AND (src NOT IN (SELECT key FROM temp.kg_keep) OR dst NOT IN (SELECT key FROM temp.kg_keep));
         DELETE FROM nodes WHERE key NOT IN (SELECT key FROM temp.kg_keep) AND {KNOWLEDGE_NODE};
         DELETE FROM temp.kg_keep;"
    ))
    .map_err(db_err)?;
    Ok(removed)
}

/// 적재. `force` 가 아니면 같은 commit(내용 요약 해시) 은 건너뛴다.
pub fn sync_export(
    idx: &Indexes,
    tbox: &TBox,
    ex: &Export,
    force: bool,
    now: DateTime<Utc>,
) -> AppResult<SyncReport> {
    let g = &idx.graph;
    let commit = format!("{}-tbox{}", ex.digest(), tbox.version);
    let mut rep = SyncReport {
        commit: commit.clone(),
        ..Default::default()
    };
    if !force && last_commit(g)?.as_deref() == Some(commit.as_str()) {
        rep.skipped = true;
        return Ok(rep);
    }
    // TBox 검증은 sync 를 막지 않는다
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
    let explicit: Vec<(String, String, String)> = rel_edges
        .iter()
        .map(|e| (e.src.clone(), e.dst.clone(), e.rel.clone()))
        .collect();
    let inferred = tbox.infer(&explicit);
    rep.inferred = inferred.len();

    let rows: Vec<KgNode> = ex
        .nodes
        .iter()
        .map(|n| kg_node(n, tbox, now, &commit))
        .collect();
    let mut edges: Vec<(&str, &str, &str, &str, bool)> = ex
        .edges
        .iter()
        .map(|e| {
            (
                e.src.as_str(),
                e.dst.as_str(),
                e.kind.as_str(),
                e.rel.as_str(),
                false,
            )
        })
        .collect();
    edges.extend(
        inferred
            .iter()
            .map(|(s, d, r)| (s.as_str(), d.as_str(), "rel", r.as_str(), true)),
    );
    rep.edges = edges.len();
    let keys: Vec<&str> = rows.iter().map(|n| n.key.as_str()).collect();
    let bundles: Vec<String> = ex.bundles.iter().map(|b| b.name.clone()).collect();
    let removed = g.write(|tx| {
        let removed = remove_stale(tx, &keys)?;
        for b in &ex.bundles {
            tx.execute(
                "INSERT INTO bundles (name, root) VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET root = excluded.root",
                params![b.name, b.root],
            )
            .map_err(db_err)?;
        }
        {
            let mut st = tx
                .prepare_cached(
                    "INSERT INTO nodes (key, kind, type, title, attrs) VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (key) DO UPDATE SET kind = excluded.kind, type = excluded.type,
                       title = excluded.title, attrs = excluded.attrs",
                )
                .map_err(db_err)?;
            for n in &rows {
                st.execute(params![n.key, n.kind, n.typ, n.title, n.attrs()?])
                    .map_err(db_err)?;
            }
        }
        tx.execute(
            "DELETE FROM bundles WHERE name NOT IN (SELECT json_extract(attrs, '$.bundle') FROM nodes WHERE json_extract(attrs, '$.bundle') IS NOT NULL)
               AND name NOT IN (SELECT value FROM json_each(?1))",
            [serde_json::to_string(&bundles)?],
        )
        .map_err(db_err)?;
        // vault 파일에서 온 간선은 통째로 다시. 재적재 간선(origin = reaccumulate)은 남긴다.
        tx.execute("DELETE FROM edges WHERE origin = 'sync'", [])
            .map_err(db_err)?;
        {
            let mut st = tx
                .prepare_cached(
                    "INSERT INTO edges (src, dst, kind, rel, inferred, origin) VALUES (?1, ?2, ?3, ?4, ?5, 'sync')
                     ON CONFLICT (src, dst, kind, rel) DO UPDATE SET origin = 'sync', inferred = excluded.inferred",
                )
                .map_err(db_err)?;
            for e in &edges {
                st.execute(params![e.0, e.1, e.2, e.3, e.4]).map_err(db_err)?;
            }
        }
        tx.execute("DELETE FROM validation_issues", [])
            .map_err(db_err)?;
        {
            let mut st = tx
                .prepare_cached(
                    "INSERT INTO validation_issues (node_key, rule, severity, message) VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(db_err)?;
            for i in &issues {
                let sev = serde_json::to_value(i.severity)?;
                st.execute(params![i.node_key, i.rule, sev.as_str(), i.message])
                    .map_err(db_err)?;
            }
        }
        tx.execute(
            "INSERT INTO sync_state (only_row, last_applied_commit, applied_at) VALUES (1, ?1, ?2)
             ON CONFLICT (only_row) DO UPDATE SET last_applied_commit = excluded.last_applied_commit,
               applied_at = excluded.applied_at",
            params![commit, Ms(now)],
        )
        .map_err(db_err)?;
        Ok(removed)
    })?;
    rep.removed = removed.len();
    update_embed_hashes(g)?;
    for k in &removed {
        idx.text.delete(k);
        idx.vectors.remove(k)?;
    }
    for n in &rows {
        if n.kind == "concept" {
            idx.text.upsert(&concept_doc(n))?;
        } else {
            idx.text.delete(&n.key);
            idx.vectors.remove(&n.key)?;
        }
    }
    idx.text.commit()?;
    idx.vectors.save()?;
    rep.nodes = rows.len();
    rep.concepts = rows.iter().filter(|n| n.kind == "concept").count();
    set_meta(g, "last_sync", &serde_json::to_value(&rep)?)?;
    Ok(rep)
}

/// 개념 노드 OWL2Vec* 텍스트.
pub fn owl2vec_texts(g: &GraphStore) -> AppResult<HashMap<String, String>> {
    let concepts = nodes::of_kind(g, "concept")?;
    let nb: Vec<(String, String, String)> = g.read(|c| {
        let mut st = c
            .prepare(&format!(
                "SELECT e.src, e.rel, coalesce(d.title, json_extract(d.attrs, '$.urn_id'), d.key)
                   FROM edges e JOIN nodes d ON d.key = e.dst WHERE e.kind = 'rel' AND NOT e.inferred AND {KNOWLEDGE_EDGE}"
            ))
            .map_err(db_err)?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)
    })?;
    let mut by: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (s, r, d) in nb {
        by.entry(s).or_default().push((r, d));
    }
    Ok(concepts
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

pub fn update_embed_hashes(g: &GraphStore) -> AppResult<HashMap<String, String>> {
    let texts = owl2vec_texts(g)?;
    g.write(|tx| {
        let mut st = tx
            .prepare_cached(
                "UPDATE nodes SET attrs = json_set(attrs, '$.embed_text_hash', ?2)
                  WHERE key = ?1 AND json_extract(attrs, '$.embed_text_hash') IS NOT ?2",
            )
            .map_err(db_err)?;
        for (k, text) in &texts {
            st.execute(params![k, embed_text_hash(text)])
                .map_err(db_err)?;
        }
        Ok(())
    })?;
    Ok(texts)
}

pub fn get_meta(g: &GraphStore, key: &str) -> AppResult<Option<Value>> {
    let raw: Option<String> = g.read(|c| {
        c.query_row("SELECT value FROM kg_meta WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(db_err)
    })?;
    Ok(raw.map(|v| serde_json::from_str(&v)).transpose()?)
}

pub fn set_meta(g: &GraphStore, key: &str, v: &Value) -> AppResult<()> {
    let value = v.to_string();
    g.write(|tx| {
        tx.execute(
            "INSERT INTO kg_meta (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, Ms::now()],
        )
        .map_err(db_err)?;
        Ok(())
    })
}
