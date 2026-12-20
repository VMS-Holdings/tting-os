//! kg 노드 · 간선을 `index/graph.sqlite` 에서 읽는다. 표 열(key · kind · type · title)에 없는 속성은 `attrs` JSON 이다.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Params, Row};
use tting_task_manager_index::GraphStore;

pub(crate) const DEFAULT_RANK: &str = "preferred";
pub(crate) const DEFAULT_TIER: &str = "hot";

fn default_rank() -> String {
    DEFAULT_RANK.into()
}

fn default_tier() -> String {
    DEFAULT_TIER.into()
}

fn empty_object() -> Value {
    json!({})
}

/// 노드 한 줄. `attrs` 에는 `#[serde(skip)]` 이 아닌 필드만 들어간다.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KgNode {
    #[serde(skip)]
    pub key: String,
    #[serde(skip)]
    pub kind: String,
    #[serde(skip)]
    pub typ: Option<String>,
    #[serde(skip)]
    pub title: Option<String>,
    #[serde(default)]
    pub bundle: Option<String>,
    #[serde(default)]
    pub vault: Option<String>,
    #[serde(default)]
    pub doc_id: Option<String>,
    #[serde(default)]
    pub urn_id: Option<String>,
    #[serde(default)]
    pub fact_key: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default = "default_rank")]
    pub rank: String,
    #[serde(default = "empty_object")]
    pub qualifiers: Value,
    #[serde(default = "empty_object")]
    pub frontmatter: Value,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pending: bool,
    #[serde(default = "default_tier")]
    pub index_tier: String,
    #[serde(default)]
    pub embed_text_hash: Option<String>,
    #[serde(default)]
    pub content_hash: Option<String>,
    #[serde(default)]
    pub sync_commit: Option<String>,
    #[serde(default, with = "chrono::serde::ts_milliseconds_option")]
    pub phenomenon_at: Option<DateTime<Utc>>,
    #[serde(default, with = "chrono::serde::ts_milliseconds_option")]
    pub result_at: Option<DateTime<Utc>>,
    #[serde(default, with = "chrono::serde::ts_milliseconds_option")]
    pub stale_after: Option<DateTime<Utc>>,
}

impl KgNode {
    pub fn ts(&self) -> Option<DateTime<Utc>> {
        self.phenomenon_at.or(self.result_at)
    }

    pub(crate) fn attrs(&self) -> AppResult<String> {
        Ok(serde_json::to_string(self)?)
    }

    pub(crate) fn is_deprecated(&self) -> bool {
        self.status.as_deref() == Some("deprecated") || self.rank == "deprecated"
    }

    pub(crate) fn in_vaults(&self, vaults: Option<&[String]>) -> bool {
        vaults.is_none_or(|vs| self.vault.as_ref().is_some_and(|v| vs.contains(v)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct KgEdge {
    pub src: String,
    pub dst: String,
    pub kind: String,
    pub rel: String,
    pub inferred: bool,
    pub origin: String,
}

const NODE_COLS: &str = "key, kind, type, title, attrs";

/// 지식 노드 · 간선만: 색인기가 app · memory 원본에서 넣은 항목 노드와 연결 간선은 지식 계산에 섞지 않는다.
pub(crate) const KNOWLEDGE_NODE: &str = "json_extract(attrs, '$.index_source') IS NULL";
pub(crate) const KNOWLEDGE_EDGE: &str = "origin <> 'outbox'";

fn node_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<(KgNode, String)> {
    let n = KgNode {
        key: r.get(0)?,
        kind: r.get(1)?,
        typ: r.get(2)?,
        title: r.get(3)?,
        ..Default::default()
    };
    Ok((n, r.get(4)?))
}

fn parse((base, attrs): (KgNode, String)) -> AppResult<KgNode> {
    let mut n: KgNode = serde_json::from_str(&attrs).map_err(AppError::internal)?;
    n.key = base.key;
    n.kind = base.kind;
    n.typ = base.typ;
    n.title = base.title;
    Ok(n)
}

pub(crate) fn query<P: Params>(c: &Connection, where_sql: &str, p: P) -> AppResult<Vec<KgNode>> {
    let sql = format!(
        "SELECT {NODE_COLS} FROM nodes WHERE ({where_sql}) AND {KNOWLEDGE_NODE} ORDER BY key"
    );
    let mut st = c.prepare_cached(&sql).map_err(AppError::internal)?;
    let rows = st
        .query_map(p, node_row)
        .map_err(AppError::internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(AppError::internal)?;
    rows.into_iter().map(parse).collect()
}

/// `kind` 이 같은 노드 전부 (키 순).
pub fn of_kind(g: &GraphStore, kind: &str) -> AppResult<Vec<KgNode>> {
    g.read(|c| query(c, "kind = ?1", [kind]))
}

pub fn get(g: &GraphStore, key: &str) -> AppResult<Option<KgNode>> {
    Ok(g.read(|c| query(c, "key = ?1", [key]))?.pop())
}

/// 키 · urn_id · fact_key 가 `q` 와 같은 개념.
pub fn exact(g: &GraphStore, q: &str) -> AppResult<Vec<KgNode>> {
    g.read(|c| {
        query(
            c,
            "kind = 'concept' AND (key = ?1 OR json_extract(attrs, '$.urn_id') = ?1
               OR json_extract(attrs, '$.fact_key') = ?1)",
            [q],
        )
    })
}

pub fn get_many(g: &GraphStore, keys: &[String]) -> AppResult<Vec<KgNode>> {
    let keys = serde_json::to_string(keys)?;
    g.read(|c| query(c, "key IN (SELECT value FROM json_each(?1))", [keys]))
}

pub(crate) fn edges_where<P: Params>(
    c: &Connection,
    where_sql: &str,
    p: P,
) -> AppResult<Vec<KgEdge>> {
    let sql = format!(
        "SELECT src, dst, kind, rel, inferred, origin FROM edges WHERE ({where_sql}) AND {KNOWLEDGE_EDGE} ORDER BY src, dst, kind, rel"
    );
    let mut st = c.prepare_cached(&sql).map_err(AppError::internal)?;
    let rows = st
        .query_map(p, |r| {
            Ok(KgEdge {
                src: r.get(0)?,
                dst: r.get(1)?,
                kind: r.get(2)?,
                rel: r.get(3)?,
                inferred: r.get(4)?,
                origin: r.get(5)?,
            })
        })
        .map_err(AppError::internal)?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(AppError::internal)
}

/// `kinds` 간선 전부. 비면 모두.
pub fn edges(g: &GraphStore, kinds: &[&str]) -> AppResult<Vec<KgEdge>> {
    let k = serde_json::to_string(kinds)?;
    g.read(|c| {
        edges_where(
            c,
            "json_array_length(?1) = 0 OR kind IN (SELECT value FROM json_each(?1))",
            [k],
        )
    })
}

/// `key` 에 닿는 간선 (나가는 것 · 들어오는 것).
pub fn edges_of(g: &GraphStore, key: &str) -> AppResult<Vec<KgEdge>> {
    g.read(|c| edges_where(c, "src = ?1 OR dst = ?1", [key]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attrs_roundtrip_keeps_columns_out() {
        let n = KgNode {
            key: "k".into(),
            kind: "concept".into(),
            title: Some("t".into()),
            vault: Some("work".into()),
            phenomenon_at: "2026-12-10T01:00:00Z".parse().ok(),
            ..Default::default()
        };
        let a: Value = serde_json::from_str(&n.attrs().unwrap()).unwrap();
        assert!(a.get("key").is_none() && a.get("title").is_none());
        assert_eq!(a["phenomenon_at"], 1_796_864_400_000i64, "UTC 밀리초 수");
        let back = parse((n.clone(), n.attrs().unwrap())).unwrap();
        assert_eq!(back.phenomenon_at, n.phenomenon_at);
        assert_eq!(back.vault.as_deref(), Some("work"));
        let blank = parse((KgNode::default(), "{}".into())).unwrap();
        assert_eq!(
            (blank.rank.as_str(), blank.index_tier.as_str()),
            ("preferred", "hot")
        );
    }
}
