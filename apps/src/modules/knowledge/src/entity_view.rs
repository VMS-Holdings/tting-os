//! 엔티티 한 건의 보기: 그 엔티티에 대해 지금 맞는 지식(종류별) · 바뀐 내력 · 만든 작업 · 사람.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_index::{Dir, Indexes, Layer};

use crate::entities::{self, LINKS, PART_OF};
use crate::nodes::{self, KgNode};
use crate::ontology::TBox;
use crate::queries;

/// 종류별 묶음을 보이는 차례. 나머지 종류는 이 뒤에 TBox 순서로 온다.
const KIND_ORDER: [&str; 4] = ["policy", "rule", "decision", "fact"];
const ROLES: [&str; 2] = ["decided_by", "requested_by"];
const LINEAGE_HOPS: usize = 12;
const STATEMENTS_MAX: usize = 80;
const CHANGES_MAX: usize = 40;
const TEXT_MAX: usize = 300;

/// `n` 과 `supersedes` 로 이어진 진술 가운데 지금 맞는 것.
fn head_of(idx: &Indexes, n: &KgNode) -> AppResult<Option<KgNode>> {
    if !n.is_deprecated() {
        return Ok(Some(n.clone()));
    }
    let keys: Vec<String> = idx
        .graph
        .walk(
            Layer::Knowledge,
            &n.key,
            &["supersedes", "superseded_by"],
            Dir::Both,
            LINEAGE_HOPS,
        )?
        .into_iter()
        .map(|s| s.key)
        .collect();
    let mut line: Vec<KgNode> = nodes::get_many(&idx.graph, &keys)?
        .into_iter()
        .filter(|o| o.kind == "concept" && !o.is_deprecated())
        .collect();
    line.sort_by(|a, b| b.ts().cmp(&a.ts()).then_with(|| a.key.cmp(&b.key)));
    Ok(line.into_iter().next())
}

fn body_of(vault_root: &Path, n: &KgNode) -> Option<String> {
    let text = std::fs::read_to_string(vault_root.join(n.path.as_deref()?)).ok()?;
    let body = tting_task_manager_vault::fm::split(&text)
        .1
        .trim()
        .to_string();
    (!body.is_empty()).then_some(body)
}

fn brief(n: &KgNode) -> Value {
    json!({"key": n.key, "title": n.title, "type": n.typ})
}

/// `v`(지식 한 건의 보기 꼴)에 엔티티의 내용을 채운다: `statements`(정해진 것) · `unsettled`(제안 · 목표 · 요청) · `parts` · `part_of` 와, 이어진 지식에서 모은
/// `changes` · `works` · `people`.
pub(crate) fn fill(
    idx: &Indexes,
    vault_root: &Path,
    tbox: &TBox,
    n: &KgNode,
    v: &mut Value,
) -> AppResult<()> {
    let touching = nodes::edges_of(&idx.graph, &n.key)?;
    let others: Vec<String> = touching
        .iter()
        .map(|e| {
            if e.src == n.key {
                e.dst.clone()
            } else {
                e.src.clone()
            }
        })
        .collect();
    let other: HashMap<String, KgNode> = nodes::get_many(&idx.graph, &others)?
        .into_iter()
        .filter(|o| o.kind == "concept")
        .map(|o| (o.key.clone(), o))
        .collect();
    let (mut parts, mut part_of) = (Vec::new(), Vec::new());
    let mut heads: Vec<(KgNode, String)> = Vec::new();
    for e in touching.iter().filter(|e| e.kind == "rel" && !e.inferred) {
        let inbound = e.dst == n.key;
        let Some(o) = other.get(if inbound { &e.src } else { &e.dst }) else {
            continue;
        };
        match (e.rel.as_str(), inbound) {
            (PART_OF, true) if !o.is_deprecated() => parts.push(brief(o)),
            (PART_OF, false) if !o.is_deprecated() => part_of.push(brief(o)),
            (rel, true) if LINKS.contains(&rel) || ROLES.contains(&rel) => {
                if let Some(h) = head_of(idx, o)?
                    && !heads.iter().any(|(x, _)| x.key == h.key)
                {
                    heads.push((h, rel.to_string()));
                }
            }
            _ => {}
        }
    }
    heads.sort_by(|a, b| b.0.ts().cmp(&a.0.ts()).then_with(|| a.0.key.cmp(&b.0.key)));
    heads.truncate(STATEMENTS_MAX);

    let mut kinds: Vec<String> = KIND_ORDER.iter().map(|k| k.to_string()).collect();
    kinds.extend(
        tbox.class_order
            .iter()
            .filter(|c| !KIND_ORDER.contains(&c.as_str()))
            .cloned(),
    );
    let (mut statements, mut unsettled): (Vec<Value>, Vec<Value>) = Default::default();
    for kind in &kinds {
        let items: Vec<Value> = heads
            .iter()
            .filter(|(h, _)| h.typ.as_deref() == Some(kind))
            .map(|(h, role)| {
                let text = body_of(vault_root, h).or_else(|| h.description.clone());
                json!({"key": h.key, "title": h.title, "text": text.map(|t| clip_line(&t, TEXT_MAX)),
                       "role": role, "at": h.frontmatter.pointer("/time/phenomenon_at").cloned().unwrap_or_else(|| json!(h.ts()))})
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        // 제안 · 목표 · 요청은 정해진 것과 섞지 않는다
        let group = json!({"kind": kind, "items": items});
        if tbox.is_unsettled(kind) {
            unsettled.push(group);
        } else {
            statements.push(group);
        }
    }

    let (mut changes, mut works, mut people): (Vec<Value>, Vec<Value>, Vec<Value>) =
        Default::default();
    for (h, _) in &heads {
        let d = queries::node(idx, vault_root, &h.key)?;
        let mut at: Vec<usize> = Vec::new();
        for w in d["works"].as_array().into_iter().flatten() {
            let same = |x: &Value| x["run"] == w["run"] && x["task"] == w["task"];
            at.push(works.iter().position(same).unwrap_or_else(|| {
                works.push(w.clone());
                works.len() - 1
            }));
        }
        for c in d["changes"].as_array().into_iter().flatten() {
            let mut c = c.clone();
            c["title"] = json!(h.title);
            c["key"] = json!(h.key);
            c["work"] = json!(c["work"].as_u64().and_then(|i| at.get(i as usize)));
            changes.push(c);
        }
        for p in d["people"].as_array().into_iter().flatten() {
            if !people.contains(p) {
                people.push(p.clone());
            }
        }
    }
    let when = |c: &Value| c["at"].as_str().map(str::to_string).unwrap_or_default();
    changes.sort_by_key(|c| std::cmp::Reverse(when(c)));
    changes.truncate(CHANGES_MAX);

    let latest = heads.first().and_then(|(h, _)| h.ts());
    v["node"]["entity"] = json!(true);
    v["node"]["aliases"] = n
        .frontmatter
        .get("aliases")
        .cloned()
        .unwrap_or_else(|| json!([]));
    v["node"]["now"] = json!(n.description);
    v["node"]["updated_at"] = json!(latest);
    v["statements"] = json!(statements);
    v["unsettled"] = json!(unsettled);
    v["parts"] = json!(parts);
    v["part_of"] = json!(part_of);
    v["changes"] = json!(changes);
    v["works"] = json!(works);
    v["people"] = json!(people);
    v["sources"] = json!([]);
    Ok(())
}

pub(crate) fn is_entity(tbox: &TBox, n: &KgNode) -> bool {
    n.kind == "concept" && n.typ.as_deref().is_some_and(|t| entities::is_type(tbox, t))
}
