//! vault `index.json` (카테고리·topic 정본) 과 루트 `index.json`.

use std::path::Path;

use serde_json::{Map, Value, json};

const KNOWN: [(&str, &str, bool); 4] = [
    ("knowledge", "현재의 사실", true),
    ("user", "명부 사람별 업무 메모리", true),
    ("episodic", "일하면서 생기는 기록", false),
    ("note", "직접 쓰는 페이지 (페이지 하나 = 폴더 하나)", false),
];

/// vault 폴더의 `index.json` 객체. 없거나 깨졌으면 빈 객체(다음 쓰기가 새로 만든다).
pub fn read_index(vault_dir: &Path) -> Map<String, Value> {
    let path = vault_dir.join("index.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => m,
        _ => {
            tracing::warn!(path = %path.display(), "index.json is not a json object, rewriting");
            Map::new()
        }
    }
}

/// 기존 categories · topics 는 보존하고, 없는 것만 채운다.
pub fn build_vault_index(vault_dir: &Path, name: &str, title: Option<&str>) -> Value {
    let existing = read_index(vault_dir);
    let mut out = existing.clone();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_topics() {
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
        assert_eq!(v["categories"].as_array().unwrap().len(), 2);
    }
}
