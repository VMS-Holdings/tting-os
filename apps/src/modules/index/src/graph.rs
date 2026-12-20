//! 그래프 색인 (`index/graph.sqlite`): 노드 · 간선 표와 재귀 CTE 로 몇 단계 따라가기.
//! 간선의 주인은 `src` 다. 노드를 다시 넣으면 그 노드에서 나가는 간선을 통째로 바꾼다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

use crate::graph_calc::GraphView;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS nodes (
  key   TEXT PRIMARY KEY,
  kind  TEXT NOT NULL,
  type  TEXT,
  title TEXT,
  attrs TEXT NOT NULL DEFAULT '{}'
) STRICT;
CREATE INDEX IF NOT EXISTS nodes_kind ON nodes (kind);
CREATE INDEX IF NOT EXISTS nodes_type ON nodes (type);
CREATE TABLE IF NOT EXISTS edges (
  src      TEXT NOT NULL,
  dst      TEXT NOT NULL,
  kind     TEXT NOT NULL,
  rel      TEXT NOT NULL DEFAULT '',
  inferred INTEGER NOT NULL DEFAULT 0,
  origin   TEXT NOT NULL DEFAULT 'sync',
  PRIMARY KEY (src, dst, kind, rel)
) STRICT;
CREATE INDEX IF NOT EXISTS edges_dst ON edges (dst);
CREATE INDEX IF NOT EXISTS edges_origin ON edges (origin);
CREATE TABLE IF NOT EXISTS bundles (
  name TEXT PRIMARY KEY,
  root TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE IF NOT EXISTS sync_state (
  only_row            INTEGER PRIMARY KEY DEFAULT 1 CHECK (only_row = 1),
  last_applied_commit TEXT NOT NULL,
  branch_commit       TEXT,
  applied_at          INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS validation_issues (
  id         INTEGER PRIMARY KEY,
  node_key   TEXT NOT NULL,
  rule       TEXT NOT NULL,
  severity   TEXT NOT NULL CHECK (severity IN ('error', 'warn')),
  message    TEXT NOT NULL,
  checked_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;
CREATE TABLE IF NOT EXISTS kg_meta (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub key: String,
    pub kind: String,
    #[serde(rename = "type")]
    pub typ: Option<String>,
    pub title: Option<String>,
    /// 표 열로 두지 않은 나머지(상태 · 시각 · qualifiers …). JSON 객체.
    #[serde(default)]
    pub attrs: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Edge {
    pub src: String,
    pub dst: String,
    /// `ref` · `rel` · `contains` · `source` · `tag` …
    pub kind: String,
    /// `rel` 간선의 관계 이름 (`supersedes` · `same_work_as` …).
    #[serde(default)]
    pub rel: String,
    #[serde(default)]
    pub inferred: bool,
}

/// 어느 간선을 따라가는가. 지식(vault 적재 · 재적재)과 원본(app · memory 의 outbox 로 넣은 연결)은 섞지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Knowledge,
    Sources,
}

impl Layer {
    fn origin(self) -> &'static str {
        match self {
            Layer::Knowledge => "sync",
            Layer::Sources => crate::GRAPH_SOURCE_ORIGIN,
        }
    }

    fn edge_sql(self) -> String {
        let origin = crate::GRAPH_SOURCE_ORIGIN;
        match self {
            Layer::Knowledge => format!("e.origin <> '{origin}'"),
            Layer::Sources => format!("e.origin = '{origin}'"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Out,
    In,
    Both,
}

/// 시작 노드에서 `depth` 단계 떨어진 노드. 여러 길이 있으면 가장 짧은 것.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub key: String,
    pub depth: usize,
    /// 이 노드에 닿은 간선의 앞 노드와 관계.
    pub from: String,
    pub rel: String,
}

pub struct GraphStore {
    conn: Mutex<Connection>,
}

impl GraphStore {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path).map_err(AppError::internal)?;
        conn.execute_batch(&format!(
            "PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000; {SCHEMA}"
        ))
        .map_err(AppError::internal)?;
        let ok: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .map_err(AppError::internal)?;
        if ok != "ok" {
            return Err(AppError::internal(format!(
                "graph.sqlite quick_check: {ok}"
            )));
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// 앱 · MCP 조회용 읽기 전용 연결.
    pub fn open_ro(path: &Path) -> AppResult<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(AppError::internal)?;
        conn.execute_batch("PRAGMA query_only = ON; PRAGMA busy_timeout = 5000;")
            .map_err(AppError::internal)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// `bundles` · `sync_state` · `validation_issues` · `kg_meta` 처럼 주인 크레이트가 SQL 을 쓰는 표용.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        f(&self.conn.lock().expect("graph lock"))
    }

    pub fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> AppResult<T>) -> AppResult<T> {
        let mut c = self.conn.lock().expect("graph lock");
        let tx = c.transaction().map_err(AppError::internal)?;
        let out = f(&tx)?;
        tx.commit().map_err(AppError::internal)?;
        Ok(out)
    }

    /// 노드와 그 노드에서 나가는 간선을 한 트랜잭션으로 바꾼다. 두 번 해도 결과가 같다.
    pub fn put(&self, layer: Layer, node: &Node, edges: &[Edge]) -> AppResult<()> {
        let mut c = self.conn.lock().expect("graph lock");
        let tx = c.transaction().map_err(AppError::internal)?;
        tx.execute(
            "INSERT INTO nodes (key, kind, type, title, attrs) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (key) DO UPDATE SET kind = excluded.kind, type = excluded.type,
               title = excluded.title, attrs = excluded.attrs",
            params![
                node.key,
                node.kind,
                node.typ,
                node.title,
                attrs_text(&node.attrs)
            ],
        )
        .map_err(AppError::internal)?;
        tx.execute("DELETE FROM edges WHERE src = ?1", [&node.key])
            .map_err(AppError::internal)?;
        for e in edges.iter().filter(|e| e.src == node.key) {
            tx.execute(
                "INSERT OR IGNORE INTO edges (src, dst, kind, rel, inferred, origin) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![e.src, e.dst, e.kind, e.rel, e.inferred, layer.origin()],
            )
            .map_err(AppError::internal)?;
        }
        tx.commit().map_err(AppError::internal)
    }

    /// 노드와 그 노드가 주인인 간선을 지운다. 들어오는 간선은 상대 노드의 것이라 남긴다.
    pub fn remove(&self, key: &str) -> AppResult<()> {
        let mut c = self.conn.lock().expect("graph lock");
        let tx = c.transaction().map_err(AppError::internal)?;
        tx.execute("DELETE FROM edges WHERE src = ?1", [key])
            .map_err(AppError::internal)?;
        tx.execute("DELETE FROM nodes WHERE key = ?1", [key])
            .map_err(AppError::internal)?;
        tx.commit().map_err(AppError::internal)
    }

    pub fn node(&self, key: &str) -> AppResult<Option<Node>> {
        let c = self.conn.lock().expect("graph lock");
        let mut st = c
            .prepare("SELECT key, kind, type, title, attrs FROM nodes WHERE key = ?1")
            .map_err(AppError::internal)?;
        let mut rows = st.query([key]).map_err(AppError::internal)?;
        let Some(r) = rows.next().map_err(AppError::internal)? else {
            return Ok(None);
        };
        let attrs: String = r.get(4).map_err(AppError::internal)?;
        Ok(Some(Node {
            key: r.get(0).map_err(AppError::internal)?,
            kind: r.get(1).map_err(AppError::internal)?,
            typ: r.get(2).map_err(AppError::internal)?,
            title: r.get(3).map_err(AppError::internal)?,
            attrs: serde_json::from_str(&attrs).map_err(AppError::internal)?,
        }))
    }

    /// `start` 에서 `rels` 간선(비면 모두)을 `dir` 방향으로 `max_depth` 단계까지. 시작 노드는 빼고, 깊이 · 키 순.
    pub fn walk(
        &self,
        layer: Layer,
        start: &str,
        rels: &[&str],
        dir: Dir,
        max_depth: usize,
    ) -> AppResult<Vec<Step>> {
        let rel_json = serde_json::to_string(rels).map_err(AppError::internal)?;
        let rel_ok = format!(
            "(json_array_length(?2) = 0 OR e.rel IN (SELECT value FROM json_each(?2))) AND {}",
            layer.edge_sql()
        );
        let hop = |next: &str, here: &str| {
            format!(
                "SELECT e.{next}, w.depth + 1, w.key, e.rel, w.path || e.{next} || char(31)
                   FROM walk w JOIN edges e ON e.{here} = w.key
                  WHERE w.depth < ?3 AND {rel_ok}
                    AND instr(w.path, char(31) || e.{next} || char(31)) = 0"
            )
        };
        let hops = match dir {
            Dir::Out => hop("dst", "src"),
            Dir::In => hop("src", "dst"),
            Dir::Both => format!("{} UNION ALL {}", hop("dst", "src"), hop("src", "dst")),
        };
        // path 는 지나온 키를 0x1F 로 이은 것: 순환에서 같은 노드를 다시 밟지 않게 한다.
        let sql = format!(
            "WITH RECURSIVE walk(key, depth, from_key, rel, path) AS (
               SELECT ?1, 0, '', '', char(31) || ?1 || char(31)
               UNION ALL {hops}
             )
             SELECT key, depth, from_key, rel FROM walk WHERE depth > 0
             ORDER BY depth, key, from_key, rel"
        );
        let c = self.conn.lock().expect("graph lock");
        let mut st = c.prepare(&sql).map_err(AppError::internal)?;
        let rows = st
            .query_map(params![start, rel_json, max_depth as i64], |r| {
                Ok(Step {
                    key: r.get(0)?,
                    depth: r.get::<_, i64>(1)? as usize,
                    from: r.get(2)?,
                    rel: r.get(3)?,
                })
            })
            .map_err(AppError::internal)?;
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for s in rows {
            let s = s.map_err(AppError::internal)?;
            if s.key != start && seen.insert(s.key.clone()) {
                out.push(s);
            }
        }
        Ok(out)
    }

    /// 상위 후보(`seeds`, 순위 순)와 `depth` 단계 안에서 이어진 노드의 순위 (`graphRank`).
    /// 점수 = Σ 1 / (씨앗 순위 · 거리). 씨앗끼리 이어져 있으면 씨앗도 순위를 받는다.
    pub fn graph_rank(
        &self,
        layer: Layer,
        seeds: &[String],
        depth: usize,
    ) -> AppResult<Vec<String>> {
        let mut score: BTreeMap<String, f64> = BTreeMap::new();
        for (i, seed) in seeds.iter().enumerate() {
            for s in self.walk(layer, seed, &[], Dir::Both, depth)? {
                *score.entry(s.key).or_default() += 1.0 / ((i + 1) as f64 * s.depth as f64);
            }
        }
        let mut v: Vec<(String, f64)> = score.into_iter().collect();
        v.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        Ok(v.into_iter().map(|(k, _)| k).collect())
    }

    /// 지식 그래프 전체 계산용으로 노드 키와 간선을 메모리에 올린다. `node_kinds` · `edge_kinds` 가 비면 모두.
    /// 원본(app · memory)에서 온 노드 · 간선은 넣지 않는다.
    pub fn view(&self, node_kinds: &[&str], edge_kinds: &[&str]) -> AppResult<GraphView> {
        let c = self.conn.lock().expect("graph lock");
        let nk = serde_json::to_string(node_kinds).map_err(AppError::internal)?;
        let ek = serde_json::to_string(edge_kinds).map_err(AppError::internal)?;
        let mut st = c
            .prepare(&format!(
                "SELECT key FROM nodes
                      WHERE (json_array_length(?1) = 0 OR kind IN (SELECT value FROM json_each(?1)))
                        AND json_extract(attrs, '$.{attr}') IS NULL
                      ORDER BY key",
                attr = crate::GRAPH_SOURCE_ATTR
            ))
            .map_err(AppError::internal)?;
        let nodes = st
            .query_map([&nk], |r| r.get::<_, String>(0))
            .map_err(AppError::internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(AppError::internal)?;
        let mut st = c
            .prepare(&format!(
                "SELECT src, dst, kind, rel, inferred FROM edges e
                      WHERE (json_array_length(?1) = 0 OR kind IN (SELECT value FROM json_each(?1)))
                        AND {}
                      ORDER BY src, dst, kind, rel",
                Layer::Knowledge.edge_sql()
            ))
            .map_err(AppError::internal)?;
        let edges = st
            .query_map([&ek], |r| {
                Ok(Edge {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    kind: r.get(2)?,
                    rel: r.get(3)?,
                    inferred: r.get(4)?,
                })
            })
            .map_err(AppError::internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(AppError::internal)?;
        Ok(GraphView::new(nodes, edges))
    }

    pub fn counts(&self) -> AppResult<(usize, usize)> {
        let c = self.conn.lock().expect("graph lock");
        let n: i64 = c
            .query_row("SELECT count(*) FROM nodes", [], |r| r.get(0))
            .map_err(AppError::internal)?;
        let e: i64 = c
            .query_row("SELECT count(*) FROM edges", [], |r| r.get(0))
            .map_err(AppError::internal)?;
        Ok((n as usize, e as usize))
    }
}

fn attrs_text(v: &Value) -> String {
    if v.is_null() {
        "{}".into()
    } else {
        v.to_string()
    }
}
