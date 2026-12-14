//! GraphRAG 토픽 커뮤니티 요약 — kg 간선(ref·rel) 위 결정적 레이블 전파 → 판정 모델 요약 →
//! `knowledge/community/{id}.md` (type: analysis) 로 저장. `knowledge.graph` 의 clusters 에 summary 로 나간다.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::hash::{sha256_hex, urn_id};
use tting_os_base::text::clip;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::memory::Judge;

pub const SKILL: &str = "knowledge/knowledge-community";
const DIR: &str = "community";
const MAX_ITER: usize = 30;
const MAX_MEMBERS_IN_PROMPT: usize = 30;
const MAX_MEMBERS_IN_FILE: usize = 200;

/// 결정적 가중 레이블 전파. 간선 가중치 = 1 + 공통 이웃 수 (다리 간선이 커뮤니티를 합치지 않게).
/// 반환: 노드 → 레이블.
fn label_propagation(nodes: &[String], edges: &[(String, String)]) -> BTreeMap<String, String> {
    let set: BTreeSet<&str> = nodes.iter().map(String::as_str).collect();
    let mut adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (a, b) in edges {
        if a == b || !set.contains(a.as_str()) || !set.contains(b.as_str()) {
            continue;
        }
        adj.entry(a).or_default().insert(b);
        adj.entry(b).or_default().insert(a);
    }
    let empty = BTreeSet::new();
    let w = |a: &str, b: &str| -> usize {
        let (x, y) = (adj.get(a).unwrap_or(&empty), adj.get(b).unwrap_or(&empty));
        1 + x.intersection(y).count()
    };
    let mut label: BTreeMap<String, String> =
        nodes.iter().map(|n| (n.clone(), n.clone())).collect();
    for _ in 0..MAX_ITER {
        let mut changed = false;
        for n in &set {
            let Some(nb) = adj.get(n) else { continue };
            let mut cnt: BTreeMap<String, usize> = BTreeMap::new();
            for m in nb {
                *cnt.entry(label[*m].clone()).or_default() += w(n, m);
            }
            // 가장 무거운 레이블, 같으면 사전순 앞
            let Some((best, bw)) = cnt
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(l, c)| (l.clone(), *c))
            else {
                continue;
            };
            let cur = label[*n].clone();
            if best != cur && bw > cnt.get(&cur).copied().unwrap_or(0) {
                label.insert(n.to_string(), best);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    label
}

#[derive(Debug, Clone, Serialize)]
pub struct Community {
    pub id: String,
    pub members: Vec<String>,
    pub hash: String,
}

/// `min_size` 이상 커뮤니티 (크기 내림차순).
fn detect(nodes: &[String], edges: &[(String, String)], min_size: usize) -> Vec<Community> {
    let lab = label_propagation(nodes, edges);
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (n, l) in lab {
        groups.entry(l).or_default().push(n);
    }
    let mut out: Vec<Community> = groups
        .into_values()
        .filter(|m| m.len() >= min_size.max(2))
        .map(|mut m| {
            m.sort();
            Community {
                id: sha256_hex(&m[0])[..10].to_string(),
                hash: sha256_hex(m.join("\n"))[..12].to_string(),
                members: m,
            }
        })
        .collect();
    out.sort_by(|a, b| b.members.len().cmp(&a.members.len()).then(a.id.cmp(&b.id)));
    out
}

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "label": {"type": "string", "description": "short community name"},
            "summary": {"type": "string", "description": "2-3 sentence summary"}
        },
        "required": ["label", "summary"]
    })
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Row {
    key: String,
    #[sqlx(rename = "type")]
    typ: Option<String>,
    title: Option<String>,
    description: Option<String>,
    path: Option<String>,
    vault: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CommunityReport {
    pub communities: usize,
    pub summarized: usize,
    pub unchanged: usize,
    pub deferred: usize,
    pub removed: usize,
    pub errors: Vec<String>,
    pub vaults: Vec<String>,
}

fn file_hash(path: &Path) -> Option<String> {
    let t = std::fs::read_to_string(path).ok()?;
    let (f, _) = tting_os_vault::fm::split(&t);
    tting_os_vault::fm::get_path_str(f.map()?, &["community", "hash"])
}

/// 커뮤니티를 찾아 요약 파일을 쓴다 (바뀐 것만, 회차당 `max_summaries` 건).
#[allow(clippy::too_many_arguments)]
pub async fn run(
    kg: &PgPool,
    vault_root: &Path,
    default_vault: &str,
    judge: &Judge,
    system: &str,
    min_size: usize,
    max_summaries: usize,
    now: DateTime<Utc>,
) -> AppResult<CommunityReport> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT key, type, title, description, path, vault FROM nodes
         WHERE kind = 'concept' AND NOT (frontmatter ? 'community') ORDER BY key",
    )
    .fetch_all(kg)
    .await
    .map_err(db_err)?;
    let edges: Vec<(String, String)> =
        sqlx::query_as("SELECT src, dst FROM edges WHERE kind IN ('ref','rel') ORDER BY src, dst")
            .fetch_all(kg)
            .await
            .map_err(db_err)?;
    let keys: Vec<String> = rows.iter().map(|r| r.key.clone()).collect();
    let by_key: HashMap<&str, &Row> = rows.iter().map(|r| (r.key.as_str(), r)).collect();
    let mut deg: HashMap<&str, usize> = HashMap::new();
    for (a, b) in &edges {
        *deg.entry(a.as_str()).or_default() += 1;
        *deg.entry(b.as_str()).or_default() += 1;
    }
    let comms = detect(&keys, &edges, min_size);
    let mut rep = CommunityReport {
        communities: comms.len(),
        ..Default::default()
    };
    let mut live: BTreeSet<(String, String)> = BTreeSet::new();
    let mut vaults: BTreeSet<String> = BTreeSet::new();
    for c in &comms {
        let members: Vec<&Row> = c
            .members
            .iter()
            .filter_map(|k| by_key.get(k.as_str()).copied())
            .collect();
        let mut vc: BTreeMap<&str, usize> = BTreeMap::new();
        let mut cc: BTreeMap<String, usize> = BTreeMap::new();
        for m in &members {
            *vc.entry(m.vault.as_deref().unwrap_or(default_vault))
                .or_default() += 1;
            *cc.entry(crate::queries::cluster_of(m.path.as_deref()))
                .or_default() += 1;
        }
        let vault = vc
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|x| x.0.to_string())
            .unwrap_or_else(|| default_vault.to_string());
        let cluster = cc
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|x| x.0.clone())
            .unwrap_or_default();
        let rel = format!("knowledge/{DIR}/{}.md", c.id);
        live.insert((vault.clone(), rel.clone()));
        let abs = vault_root.join(&vault).join(&rel);
        if file_hash(&abs).as_deref() == Some(c.hash.as_str()) {
            rep.unchanged += 1;
            continue;
        }
        if rep.summarized >= max_summaries {
            rep.deferred += 1;
            continue;
        }
        let mut top = members.clone();
        top.sort_by(|a, b| {
            deg.get(b.key.as_str())
                .unwrap_or(&0)
                .cmp(deg.get(a.key.as_str()).unwrap_or(&0))
                .then(a.key.cmp(&b.key))
        });
        let input: Vec<Value> = top
            .iter()
            .take(MAX_MEMBERS_IN_PROMPT)
            .map(|m| json!({"type": m.typ, "title": m.title, "description": m.description.as_deref().map(|d| clip(d, 160))}))
            .collect();
        let out = match judge
            .judge(
                system,
                &tting_os_scrub::scrub(
                    &json!({"members": input, "size": members.len()}).to_string(),
                ),
                &schema(),
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                rep.errors.push(e.to_string());
                continue;
            }
        };
        let label = out
            .get("label")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("커뮤니티 {}", c.id));
        let summary = out
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let now_iso = tting_os_vault::kst_iso(now);
        let paths: Vec<String> = members
            .iter()
            .filter_map(|m| m.path.clone())
            .take(MAX_MEMBERS_IN_FILE)
            .collect();
        let front = json!({
            "type": "analysis",
            "id": format!("community-{}", c.id),
            "urn_id": urn_id("analysis", &format!("community:{}", c.id)),
            "title": label,
            "description": clip(&summary, 200),
            "status": "stable",
            "community": {"id": c.id, "size": members.len(), "hash": c.hash, "cluster": cluster, "members": paths},
            "time": {"result_at": now_iso},
            "generated": {"by": tting_os_vault::generated_by(), "at": now_iso},
        });
        let mut body = format!(
            "# {label}\n\n{summary}\n\n## 구성 ({}개)\n\n",
            members.len()
        );
        for m in top.iter().take(50) {
            body.push_str(&format!(
                "- {} ({})\n",
                m.title.as_deref().unwrap_or(&m.key).replace(['[', ']'], ""),
                m.typ.as_deref().unwrap_or("concept")
            ));
        }
        tting_os_vault::write::upsert_doc(
            vault_root,
            &vault,
            &rel,
            &tting_os_vault::fm::from_json(&front),
            &body,
        )?;
        vaults.insert(vault);
        rep.summarized += 1;
    }
    // 사라진 커뮤니티 (우리가 만든 파일만)
    if let Ok(rd) = std::fs::read_dir(vault_root) {
        for v in rd.flatten() {
            let vname = v.file_name().to_string_lossy().to_string();
            let dir = v.path().join("knowledge").join(DIR);
            let Ok(files) = std::fs::read_dir(&dir) else {
                continue;
            };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                if !name.ends_with(".md") || name == "index.md" {
                    continue;
                }
                let rel = format!("knowledge/{DIR}/{name}");
                if live.contains(&(vname.clone(), rel)) || file_hash(&f.path()).is_none() {
                    continue;
                }
                if std::fs::remove_file(f.path()).is_ok() {
                    rep.removed += 1;
                    vaults.insert(vname.clone());
                }
            }
        }
    }
    rep.vaults = vaults.into_iter().collect();
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn two_cliques_split() {
        let nodes = s(&["a1", "a2", "a3", "a4", "b1", "b2", "b3", "x"]);
        let mut edges = Vec::new();
        for g in [
            ["a1", "a2", "a3", "a4"].as_slice(),
            ["b1", "b2", "b3"].as_slice(),
        ] {
            for i in 0..g.len() {
                for j in i + 1..g.len() {
                    edges.push((g[i].to_string(), g[j].to_string()));
                }
            }
        }
        edges.push(("a4".into(), "b1".into()));
        let c = detect(&nodes, &edges, 3);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!(c[0].members, s(&["a1", "a2", "a3", "a4"]));
        assert_eq!(c[1].members, s(&["b1", "b2", "b3"]));
        // 결정적: 다시 돌려도 같다
        let again = detect(&nodes, &edges, 3);
        assert_eq!(c[0].id, again[0].id);
        assert_eq!(c[0].hash, again[0].hash);
        // 고립 노드는 커뮤니티가 아니다
        assert!(c.iter().all(|x| !x.members.contains(&"x".to_string())));
    }
}
