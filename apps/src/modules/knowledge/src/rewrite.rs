//! 같은 말이 또 들어왔을 때 그 Statement 파일에 근거만 붙인다. 본문과 값은 건드리지 않는다.
//!
//! 내용이 바뀌는 근거는 파일을 고치지 않는다: 새 Statement 가 옛 것을 `supersedes` 로 대체한다(`memory::confirm`).

use std::path::Path;

use serde_json::{Value, json};
use serde_yaml::Mapping;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_vault::fm;

/// 한 Statement 에 남기는 근거 수. 넘치면 오래된 것부터 뺀다.
const SOURCES_MAX: usize = 40;

fn list(m: &Mapping, key: &str) -> Vec<Value> {
    fm::get(m, key)
        .map(fm::to_json)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// 후보의 `sources` 에서 머리말에 쓸 칸만 (resource 가 있는 것).
pub(crate) fn entries(sources: &Value) -> Vec<Value> {
    sources
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let mut o = serde_json::Map::new();
            o.insert("resource".into(), json!(text(s, "resource")?));
            for k in ["title", "quote"] {
                if let Some(v) = text(s, k) {
                    o.insert(k.into(), json!(v));
                }
            }
            Some(Value::Object(o))
        })
        .collect()
}

fn put_list(m: &mut Mapping, key: &str, v: Vec<Value>) {
    if !v.is_empty() {
        let y = serde_yaml::to_value(Value::Array(v)).unwrap_or(serde_yaml::Value::Null);
        m.insert(serde_yaml::Value::String(key.into()), y);
    }
}

/// `path`(vault 루트 기준)의 Statement 에 근거와 관계를 붙인다. 같은 근거(resource)는 한 번만 둔다. 붙인 것이 있으면 `true`.
pub(crate) fn add_evidence(
    vault_root: &Path,
    path: &str,
    sources: &Value,
    relations: &[Value],
) -> AppResult<bool> {
    let file = std::fs::read_to_string(vault_root.join(path))
        .map_err(|e| AppError::not_found(format!("{path}: {e}")))?;
    let (front, body) = fm::split(&file);
    let mut m = front
        .map()
        .cloned()
        .ok_or_else(|| AppError::invalid(format!("{path}: no front matter")))?;
    let mut kept = list(&m, "sources");
    let mut changed = false;
    for e in entries(sources) {
        if !kept
            .iter()
            .any(|s| text(s, "resource") == text(&e, "resource"))
        {
            kept.push(e);
            changed = true;
        }
    }
    if kept.len() > SOURCES_MAX {
        kept.drain(..kept.len() - SOURCES_MAX);
    }
    let own = fm::get_str(&m, "urn_id");
    let mut rels = list(&m, "relations");
    for r in relations {
        if !rels.contains(r) && text(r, "to") != own.as_deref() {
            rels.push(r.clone());
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    put_list(&mut m, "sources", kept);
    put_list(&mut m, "relations", rels);
    tting_task_manager_vault::write::rewrite_concept(vault_root, path, &m, body, None)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "work/knowledge/ads-billing/fact-close.md";
    const OLD: &str = "---\ntype: fact\nid: fact-close\nurn_id: unv:fact:0123456789ab\ntitle: 청구 마감\nvalue: D+1\nsources:\n- resource: https://linear.app/acme/issue/ADS-412\n---\n\n마감은 D+1 이다.\n";

    #[test]
    fn same_words_only_add_the_source() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("work/knowledge/ads-billing");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fact-close.md"), OLD).unwrap();
        let sources =
            json!([{"resource": "https://acme.slack.com/archives/C1/p1", "quote": "D+1 마감"}]);
        let rels = [
            json!({"rel": "produced_by", "to": "unv:episode:0123456789ab"}),
            json!({"rel": "about", "to": "unv:fact:0123456789ab"}),
        ];
        assert!(add_evidence(d.path(), PATH, &sources, &rels).unwrap());
        let t = std::fs::read_to_string(d.path().join(PATH)).unwrap();
        assert!(
            t.ends_with("---\n\n마감은 D+1 이다.\n") && t.contains("value: D+1"),
            "{t}"
        );
        assert!(t.contains("archives/C1/p1") && t.contains("quote: D+1 마감"));
        assert!(
            t.contains("rel: produced_by") && !t.contains("rel: about"),
            "자기 자신을 가리키는 관계는 버린다"
        );
        assert!(
            !add_evidence(d.path(), PATH, &sources, &rels).unwrap(),
            "같은 근거는 한 번"
        );
        assert_eq!(std::fs::read_to_string(d.path().join(PATH)).unwrap(), t);
    }
}
