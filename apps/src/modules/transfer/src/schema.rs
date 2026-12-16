//! 레코드 스키마 `schema/v1.json`. 바깥에 보여 주는 것과 가져올 때 검사하는 것이 같은 파일이다.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::{FORMAT, Kind, MODES, SECTIONS, VERSION};

static SCHEMA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../schema/v1.json")).expect("schema v1"));

pub fn of(kind: Kind) -> &'static Value {
    &SCHEMA["$defs"][kind.name()]
}

/// 종류마다 설명 · 꼭 있어야 하는 칸 · 예.
pub fn overview() -> Value {
    let records: Vec<Value> = Kind::ALL
        .into_iter()
        .map(|k| {
            let s = of(k);
            json!({
                "record": k.name(), "section": k.section(), "description": s["description"],
                "required": s["required"], "example": s["examples"][0],
            })
        })
        .collect();
    json!({
        "format": FORMAT, "version": VERSION, "schema": SCHEMA["$id"],
        "sections": SECTIONS, "modes": MODES, "records": records,
    })
}

/// 스키마에 맞지 않으면 어느 칸이 왜 틀렸는지. 모르는 칸은 넘어간다.
pub fn check(kind: Kind, v: &Value) -> Result<(), String> {
    walk(of(kind), v, "")
}

fn walk(s: &Value, v: &Value, at: &str) -> Result<(), String> {
    let name = || if at.is_empty() { "record" } else { at };
    let want = s["type"].as_str().unwrap_or_default();
    let fits = match want {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        _ => true,
    };
    if !fits {
        return Err(format!("`{}` must be {want}", name()));
    }
    if let Some(list) = s["enum"].as_array()
        && !list.contains(v)
    {
        let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        return Err(format!("`{}` must be one of {}", name(), names.join(", ")));
    }
    if let Some(n) = v.as_i64()
        && (s["minimum"].as_i64().is_some_and(|m| n < m)
            || s["maximum"].as_i64().is_some_and(|m| n > m))
    {
        return Err(format!("`{}` is out of range", name()));
    }
    if let Some(t) = v.as_str() {
        let bad = match s["format"].as_str() {
            Some("date-time") => chrono::DateTime::parse_from_rfc3339(t).is_err(),
            Some("date") => t.parse::<chrono::NaiveDate>().is_err(),
            _ => false,
        };
        if bad {
            return Err(format!("`{}` is not a valid {}", name(), s["format"]));
        }
    }
    for r in s["required"].as_array().into_iter().flatten() {
        let k = r.as_str().unwrap_or_default();
        let x = &v[k];
        if x.is_null() || x.as_str().is_some_and(|t| t.trim().is_empty()) {
            return Err(format!("`{}` is required", join(at, k)));
        }
    }
    if let (Some(props), Some(m)) = (s["properties"].as_object(), v.as_object()) {
        for (k, x) in m.iter().filter(|(_, x)| !x.is_null()) {
            if let Some(p) = props.get(k) {
                walk(p, x, &join(at, k))?;
            }
        }
    }
    if let (Some(items), Some(a)) = (s.get("items"), v.as_array()) {
        for (i, x) in a.iter().enumerate() {
            walk(items, x, &format!("{at}[{i}]"))?;
        }
    }
    Ok(())
}

fn join(at: &str, k: &str) -> String {
    if at.is_empty() {
        k.to_string()
    } else {
        format!("{at}.{k}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_schema_whose_example_passes() {
        for k in Kind::ALL {
            let s = of(k);
            assert_eq!(s["x-section"], k.section(), "{}", k.name());
            assert_eq!(s["properties"]["record"]["const"], k.name());
            check(k, &s["examples"][0]).unwrap();
        }
        let defs = SCHEMA["$defs"].as_object().unwrap();
        assert_eq!(defs.len(), Kind::ALL.len());
        assert_eq!(overview()["records"].as_array().unwrap().len(), defs.len());
    }

    #[test]
    fn says_which_field_is_wrong() {
        let chat = |m: Value| {
            check(
                Kind::Chat,
                &json!({"record": "chat", "id": "a", "messages": m}),
            )
        };
        assert!(chat(json!([{"role": "user", "text": "hi"}])).is_ok());
        let e = chat(json!([{"role": "user"}, {"role": "human"}])).unwrap_err();
        assert!(
            e.starts_with("`messages[1].role` must be one of user"),
            "{e}"
        );
        let e = chat(json!([{"role": "user", "seq": 0}])).unwrap_err();
        assert_eq!(e, "`messages[0].seq` is out of range");
        let task = |mut v: Value| {
            v["record"] = json!("task");
            check(Kind::Task, &v).unwrap_err()
        };
        assert_eq!(
            task(json!({"id": "a", "title": " "})),
            "`title` is required"
        );
        let e = task(json!({"id": "a", "title": "t", "due": "tomorrow"}));
        assert!(e.contains("`due` is not a valid"), "{e}");
    }
}
