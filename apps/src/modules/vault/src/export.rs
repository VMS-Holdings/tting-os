//! `vault export` — kg 적재용 노드·간선 JSON.
//!
//! 개념 파일 → concept · 본문 상대 링크 → ref · relations[] → rel · index.md 목록 → contains ·
//! tags[] → tag · sources[] → url + source · 깨진 링크 → placeholder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;

use crate::fm;
use crate::okf::{self, file_name, parent_dir};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportBundle {
    pub name: String,
    pub root: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportNode {
    pub key: String,
    pub vault: Option<String>,
    pub bundle: Option<String>,
    /// concept · index · log · placeholder · url · tag
    pub kind: String,
    pub doc_id: Option<String>,
    pub urn_id: Option<String>,
    #[serde(rename = "type")]
    pub typ: Option<String>,
    pub title: Option<String>,
    pub status: Option<String>,
    pub rank: String,
    pub qualifiers: Value,
    pub phenomenon_at: Option<String>,
    pub result_at: Option<String>,
    pub stale_after: Option<String>,
    pub fact_key: Option<String>,
    pub pinned: bool,
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub frontmatter: Value,
    /// 파일 바이트 SHA-256 (hex).
    pub content_hash: Option<String>,
    /// `.vault/` 기준 경로.
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExportEdge {
    pub src: String,
    pub dst: String,
    /// ref · rel · contains · source · tag
    pub kind: String,
    pub rel: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Export {
    pub bundles: Vec<ExportBundle>,
    pub nodes: Vec<ExportNode>,
    pub edges: Vec<ExportEdge>,
}

impl Export {
    /// 내용 요약 해시 (멱등 스킵 판정용).
    pub fn digest(&self) -> String {
        let mut parts: Vec<String> = self
            .nodes
            .iter()
            .map(|n| format!("{}={}", n.key, n.content_hash.clone().unwrap_or_default()))
            .collect();
        parts.sort();
        let mut e: Vec<String> = self
            .edges
            .iter()
            .map(|e| format!("{}>{}:{}:{}", e.src, e.dst, e.kind, e.rel))
            .collect();
        e.sort();
        parts.extend(e);
        sha256_hex(parts.join("\n"))[..24].to_string()
    }
}

struct Doc {
    vault: String,
    bundle_dir: String,
    rel: String,
    key: String,
    text: String,
}

fn node_key(vault: &str, bundle_dir: &str, rel_in_vault: &str) -> String {
    let inner = rel_in_vault
        .strip_prefix(&format!("{bundle_dir}/"))
        .unwrap_or(rel_in_vault);
    format!("{vault}/{bundle_dir}:{inner}")
}

fn str_list(v: Option<&serde_yaml::Value>) -> Vec<String> {
    match v {
        Some(serde_yaml::Value::Sequence(s)) => s.iter().filter_map(fm::scalar_str).collect(),
        Some(serde_yaml::Value::String(s)) => s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// episodic 문서가 kg 대상인가 (머리말 `type` 있음 · `kg: false` 아님).
pub fn episodic_typed(text: &str) -> bool {
    let (front, _) = fm::split(text);
    let Some(m) = front.map() else { return false };
    fm::get_str(m, "type").is_some_and(|t| !t.trim().is_empty())
        && fm::get(m, "kg").and_then(|v| v.as_bool()) != Some(false)
}

/// 여러 vault 를 한 번에 내보낸다 (urn_id 참조는 vault 를 넘어 풀린다).
pub fn export_vaults(vault_root: &Path, names: &[String]) -> Export {
    let mut docs: Vec<Doc> = Vec::new();
    let mut bundles = Vec::new();
    for v in names {
        let vdir = vault_root.join(v);
        let vb = okf::vault_bundles(&vdir);
        // episodic 은 비-OKF 폴더지만, 머리말(type) 이 있는 생성 문서는 kg 로 (kg: false 는 제외)
        if !vb.iter().any(|b| b == "episodic") {
            let mut any = false;
            for rel in okf::bundle_md_files(&vdir, "episodic") {
                if !okf::is_concept(&rel) {
                    continue;
                }
                let text = std::fs::read_to_string(vdir.join(&rel)).unwrap_or_default();
                if !episodic_typed(&text) {
                    continue;
                }
                any = true;
                docs.push(Doc {
                    vault: v.clone(),
                    bundle_dir: "episodic".into(),
                    key: node_key(v, "episodic", &rel),
                    rel,
                    text,
                });
            }
            if any {
                bundles.push(ExportBundle {
                    name: format!("{v}/episodic"),
                    root: format!(".vault/{v}/episodic"),
                });
            }
        }
        for b in vb {
            bundles.push(ExportBundle {
                name: format!("{v}/{b}"),
                root: format!(".vault/{v}/{b}"),
            });
            for rel in okf::bundle_md_files(&vdir, &b) {
                let text = std::fs::read_to_string(vdir.join(&rel)).unwrap_or_default();
                docs.push(Doc {
                    vault: v.clone(),
                    bundle_dir: b.clone(),
                    key: node_key(v, &b, &rel),
                    rel,
                    text,
                });
            }
        }
    }
    let mut nodes: BTreeMap<String, ExportNode> = BTreeMap::new();
    let mut edges: HashSet<ExportEdge> = HashSet::new();
    // (vault, vault 기준 경로) → 키
    let path_key: HashMap<(String, String), String> = docs
        .iter()
        .map(|d| ((d.vault.clone(), d.rel.clone()), d.key.clone()))
        .collect();
    let mut urn_key: HashMap<String, String> = HashMap::new();
    let mut seen_ids: HashMap<String, HashSet<String>> = HashMap::new();
    let mut parsed: Vec<(usize, Option<serde_yaml::Mapping>, String)> = Vec::new();

    for (i, d) in docs.iter().enumerate() {
        let (front, body) = fm::split(&d.text);
        let m = front.map().cloned();
        let bundle_name = format!("{}/{}", d.vault, d.bundle_dir);
        let kind = match file_name(&d.rel) {
            "index.md" => "index",
            "log.md" => "log",
            _ => "concept",
        };
        let mut n = ExportNode {
            key: d.key.clone(),
            vault: Some(d.vault.clone()),
            bundle: Some(bundle_name.clone()),
            kind: kind.into(),
            rank: "preferred".into(),
            qualifiers: json!({}),
            frontmatter: json!({}),
            content_hash: Some(sha256_hex(d.text.as_bytes())),
            path: Some(format!("{}/{}", d.vault, d.rel)),
            title: Some(file_name(&d.rel).trim_end_matches(".md").to_string()),
            ..Default::default()
        };
        if let (Some(m), "concept") = (&m, kind) {
            n.frontmatter = fm::to_json(&serde_yaml::Value::Mapping(m.clone()));
            n.typ = fm::get_str(m, "type");
            if let Some(t) = fm::get_str(m, "title").filter(|s| !s.trim().is_empty()) {
                n.title = Some(t);
            }
            n.status = Some(fm::get_str(m, "status").unwrap_or_else(|| "stable".into()));
            n.rank = fm::get_str(m, "rank")
                .filter(|r| ["preferred", "normal", "deprecated"].contains(&r.as_str()))
                .unwrap_or_else(|| "preferred".into());
            if let Some(q) = fm::get(m, "qualifiers").filter(|q| q.is_mapping()) {
                n.qualifiers = fm::to_json(q);
            }
            n.phenomenon_at = fm::get_path_str(m, &["time", "phenomenon_at"]);
            n.result_at = fm::get_path_str(m, &["time", "result_at"]);
            n.stale_after = fm::get_str(m, "stale_after");
            n.fact_key = fm::get_str(m, "fact_key");
            n.pinned = fm::get(m, "pinned")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            n.tags = str_list(fm::get(m, "tags"));
            n.description = fm::get_str(m, "description");
            n.urn_id = fm::get_str(m, "urn_id");
            if let Some(id) = fm::get_str(m, "id").filter(|s| !s.trim().is_empty()) {
                // 교차 토픽 중복 id 는 -2, -3 접미사
                let seen = seen_ids.entry(bundle_name.clone()).or_default();
                let mut cand = id.clone();
                let mut k = 2;
                while seen.contains(&cand) {
                    cand = format!("{id}-{k}");
                    k += 1;
                }
                seen.insert(cand.clone());
                n.doc_id = Some(cand);
            }
            if let Some(u) = &n.urn_id {
                urn_key.entry(u.clone()).or_insert_with(|| d.key.clone());
            }
        }
        nodes.insert(d.key.clone(), n);
        parsed.push((i, m, body.to_string()));
    }

    for (i, m, body) in &parsed {
        let d = &docs[*i];
        let kind = nodes[&d.key].kind.clone();
        let dir = parent_dir(&d.rel).to_string();
        let (links, _) = okf::scan_links(body);
        for l in links {
            let Some(target) = okf::resolve(&dir, &l.target) else {
                continue;
            };
            let edge_kind = if kind == "index" { "contains" } else { "ref" };
            if let Some(k) = path_key.get(&(d.vault.clone(), target.clone())) {
                edges.insert(ExportEdge {
                    src: d.key.clone(),
                    dst: k.clone(),
                    kind: edge_kind.into(),
                    rel: String::new(),
                });
            } else if target.starts_with(&format!("{}/", d.bundle_dir))
                && target.ends_with(".md")
                && kind == "concept"
            {
                // 번들 안 깨진 링크 → placeholder
                let pk = node_key(&d.vault, &d.bundle_dir, &target);
                nodes.entry(pk.clone()).or_insert_with(|| ExportNode {
                    key: pk.clone(),
                    vault: Some(d.vault.clone()),
                    bundle: Some(format!("{}/{}", d.vault, d.bundle_dir)),
                    kind: "placeholder".into(),
                    rank: "preferred".into(),
                    qualifiers: json!({}),
                    frontmatter: json!({}),
                    title: Some(file_name(&target).trim_end_matches(".md").to_string()),
                    path: Some(format!("{}/{}", d.vault, target)),
                    ..Default::default()
                });
                edges.insert(ExportEdge {
                    src: d.key.clone(),
                    dst: pk,
                    kind: "ref".into(),
                    rel: String::new(),
                });
            }
        }
        let Some(m) = m else { continue };
        if kind != "concept" {
            continue;
        }
        // relations[]
        if let Some(seq) = fm::get(m, "relations").and_then(|r| r.as_sequence()) {
            for it in seq {
                let Some(mm) = it.as_mapping() else { continue };
                let (Some(rel), Some(to)) = (fm::get_str(mm, "rel"), fm::get_str(mm, "to")) else {
                    continue;
                };
                let dst = if to.starts_with("unv:") {
                    urn_key.get(&to).cloned().unwrap_or_else(|| {
                        let pk = format!("urn:{to}");
                        nodes.entry(pk.clone()).or_insert_with(|| ExportNode {
                            key: pk.clone(),
                            kind: "placeholder".into(),
                            rank: "preferred".into(),
                            qualifiers: json!({}),
                            frontmatter: json!({}),
                            urn_id: Some(to.clone()),
                            title: Some(to.clone()),
                            ..Default::default()
                        });
                        pk
                    })
                } else {
                    match okf::resolve(&dir, &to).and_then(|t| path_key.get(&(d.vault.clone(), t)))
                    {
                        Some(k) => k.clone(),
                        None => continue,
                    }
                };
                edges.insert(ExportEdge {
                    src: d.key.clone(),
                    dst,
                    kind: "rel".into(),
                    rel,
                });
            }
        }
        // sources[] → url
        if let Some(seq) = fm::get(m, "sources").and_then(|r| r.as_sequence()) {
            for it in seq {
                let Some(mm) = it.as_mapping() else { continue };
                let Some(res) = fm::get_str(mm, "resource").filter(|s| !s.trim().is_empty()) else {
                    continue;
                };
                let uk = format!("url:{res}");
                nodes.entry(uk.clone()).or_insert_with(|| ExportNode {
                    key: uk.clone(),
                    kind: "url".into(),
                    rank: "preferred".into(),
                    qualifiers: json!({}),
                    frontmatter: json!({}),
                    title: Some(fm::get_str(mm, "title").unwrap_or_else(|| res.clone())),
                    ..Default::default()
                });
                edges.insert(ExportEdge {
                    src: d.key.clone(),
                    dst: uk,
                    kind: "source".into(),
                    rel: fm::get_str(mm, "id").unwrap_or_default(),
                });
            }
        }
        // tags[]
        for t in str_list(fm::get(m, "tags")) {
            let tk = format!("tag:{t}");
            nodes.entry(tk.clone()).or_insert_with(|| ExportNode {
                key: tk.clone(),
                kind: "tag".into(),
                rank: "preferred".into(),
                qualifiers: json!({}),
                frontmatter: json!({}),
                title: Some(t.clone()),
                ..Default::default()
            });
            edges.insert(ExportEdge {
                src: d.key.clone(),
                dst: tk,
                kind: "tag".into(),
                rel: String::new(),
            });
        }
    }
    let mut edges: Vec<ExportEdge> = edges.into_iter().filter(|e| e.src != e.dst).collect();
    edges.sort();
    Export {
        bundles,
        nodes: nodes.into_values().collect(),
        edges,
    }
}
