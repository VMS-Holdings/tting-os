//! vault `index.json` (카테고리·topic 정본) 과 루트 `index.json`.

use std::path::Path;

use serde_json::{Map, Value, json};

/// 원격 S3 `index.json` 에만 두는 필드.
pub const REMOTE_ONLY: [&str; 4] = ["user", "updated_at", "dts", "files"];

const KNOWN: [(&str, &str, bool); 4] = [
    ("knowledge", "현재의 사실", true),
    ("user", "명부 사람별 업무 메모리", true),
    ("repo", "main/ 의 repo 에 대한 정보", false),
    ("episodic", "일하면서 생기는 기록", false),
];

/// 로컬 사본 내용. 기존 categories·topics 는 보존하고, 없는 것만 채운다.
pub fn build_vault_index(vault_dir: &Path, name: &str, title: Option<&str>) -> Value {
    let existing: Map<String, Value> = std::fs::read_to_string(vault_dir.join("index.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut out = existing.clone();
    for k in REMOTE_ONLY {
        out.remove(k);
    }
    out.insert("name".into(), json!(name));
    if let Some(t) = title {
        out.insert("title".into(), json!(t));
    } else if !out.contains_key("title") {
        out.insert("title".into(), json!(name));
    }
    let mut cats: Vec<Value> = existing
        .get("categories")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    for (id, t, bundle) in KNOWN {
        let has = cats
            .iter()
            .any(|c| c.get("id").and_then(Value::as_str) == Some(id));
        if !has && vault_dir.join(id).is_dir() {
            let mut c = json!({"id": id, "path": id, "title": t});
            if bundle {
                c["bundle"] = json!(id);
            }
            cats.push(c);
        }
    }
    out.insert("categories".into(), Value::Array(cats));
    let mut topics: Map<String, Value> = existing
        .get("topics")
        .and_then(|t| t.as_object())
        .cloned()
        .unwrap_or_default();
    if let Ok(rd) = std::fs::read_dir(vault_dir.join("knowledge")) {
        let mut names: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| !n.starts_with('.') && !n.starts_with('_') && n != "policy")
            .collect();
        names.sort();
        for n in names {
            topics.entry(n).or_insert(json!(""));
        }
    }
    out.insert("topics".into(), Value::Object(topics));
    Value::Object(out)
}

pub fn write_json(path: &Path, v: &Value) -> std::io::Result<bool> {
    let text = format!("{}\n", serde_json::to_string_pretty(v).unwrap_or_default());
    if std::fs::read_to_string(path).ok().as_deref() == Some(text.as_str()) {
        return Ok(false);
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(true)
}

/// 루트 `~/.tting/vault/index.json` — vault 목록.
pub fn build_root_index(vaults: &[(String, String)]) -> Value {
    json!({
        "vaults": vaults.iter().map(|(n, t)| json!({"name": n, "title": t})).collect::<Vec<_>>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_topics_and_strips_remote() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("knowledge/ads")).unwrap();
        std::fs::create_dir_all(d.path().join("episodic")).unwrap();
        std::fs::write(
            d.path().join("index.json"),
            r#"{"name":"w","topics":{"x":"설명"},"files":{},"user":"alex"}"#,
        )
        .unwrap();
        let v = build_vault_index(d.path(), "w", Some("window"));
        assert_eq!(v["topics"]["x"], "설명");
        assert_eq!(v["topics"]["ads"], "");
        assert!(v.get("files").is_none() && v.get("user").is_none());
        assert_eq!(v["categories"].as_array().unwrap().len(), 2);
    }
}
