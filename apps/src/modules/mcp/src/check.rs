//! 도구 인자를 선언한 스키마와 견준다. 모르는 인자를 조용히 버리면 틀린 답이 맞는 답처럼 나간다.

use serde_json::{Map, Value};

/// 맞지 않으면 무엇이 틀렸는지와 맞는 인자 목록.
pub(crate) fn check(schema: &Value, args: &Value) -> Result<(), String> {
    problem(schema, args, "").map_or(Ok(()), |p| Err(format!("{p}. {}", usage(schema))))
}

fn problem(schema: &Value, v: &Value, at: &str) -> Option<String> {
    if !fits(&schema["type"], v) {
        let what = if at.is_empty() { "arguments" } else { at };
        return Some(format!("`{what}` must be {}", kind(schema)));
    }
    if let Some(options) = schema["enum"].as_array()
        && !options.contains(v)
    {
        return Some(format!("`{at}` must be {}", kind(schema)));
    }
    if let (Some(items), Some(list)) = (schema.get("items"), v.as_array()) {
        return list
            .iter()
            .enumerate()
            .find_map(|(i, x)| problem(items, x, &format!("{at}[{i}]")));
    }
    let (Some(props), Some(given)) = (schema["properties"].as_object(), v.as_object()) else {
        return None;
    };
    fields(schema, props, given, at)
}

fn fields(
    schema: &Value,
    props: &Map<String, Value>,
    given: &Map<String, Value>,
    at: &str,
) -> Option<String> {
    let name = |k: &str| {
        if at.is_empty() {
            k.to_string()
        } else {
            format!("{at}.{k}")
        }
    };
    let closed = schema["additionalProperties"] == Value::Bool(false);
    let unknown = given.keys().find(|k| closed && !props.contains_key(*k));
    if let Some(k) = unknown {
        return Some(format!("unknown argument `{}`", name(k)));
    }
    let absent = |k: &str| given.get(k).is_none_or(Value::is_null);
    let missing = required(schema).find(|k| absent(k));
    if let Some(k) = missing {
        return Some(format!("`{}` is required", name(k)));
    }
    given
        .iter()
        .filter(|(_, x)| !x.is_null())
        .find_map(|(k, x)| props.get(k).and_then(|s| problem(s, x, &name(k))))
}

fn required(schema: &Value) -> impl Iterator<Item = &str> {
    schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn fits(kind: &Value, v: &Value) -> bool {
    match kind {
        Value::String(k) => match k.as_str() {
            "string" => v.is_string(),
            "integer" => v.is_i64() || v.is_u64() || v.as_f64().is_some_and(|n| n.fract() == 0.0),
            "number" => v.is_number(),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            _ => true,
        },
        Value::Array(any) => any.iter().any(|k| fits(k, v)),
        _ => true,
    }
}

fn kind(schema: &Value) -> String {
    if let Some(options) = schema["enum"].as_array() {
        let all: Vec<String> = options.iter().map(Value::to_string).collect();
        return format!("one of {}", all.join(" | "));
    }
    match &schema["type"] {
        Value::String(k) if k == "array" => format!("array of {}", kind(&schema["items"])),
        Value::String(k) => k.clone(),
        Value::Array(any) => {
            let all: Vec<&str> = any.iter().filter_map(Value::as_str).collect();
            all.join(" or ")
        }
        _ => "a value".into(),
    }
}

fn usage(schema: &Value) -> String {
    let Some(props) = schema["properties"].as_object().filter(|p| !p.is_empty()) else {
        return "This tool takes no arguments".into();
    };
    let must: Vec<&str> = required(schema).collect();
    let all: Vec<String> = props
        .iter()
        .map(|(k, s)| {
            let need = if must.contains(&k.as_str()) {
                ", required"
            } else {
                ""
            };
            format!("`{k}` ({}{need})", kind(s))
        })
        .collect();
    format!("Arguments: {}", all.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({"type": "object", "additionalProperties": false, "required": ["action"], "properties": {
            "action": {"type": "string", "enum": ["add", "drop"]},
            "limit": {"type": "integer", "maximum": 100},
            "ids": {"type": "array", "items": {"type": "string"}},
            "any": {},
            "lines": {"type": "array", "items": {"type": "object", "additionalProperties": false, "required": ["id"], "properties": {"id": {"type": "string"}}}},
        }})
    }

    #[test]
    fn what_the_schema_allows_passes() {
        for ok in [
            json!({"action": "add"}),
            json!({"action": "drop", "limit": 500, "ids": ["a"], "any": [1], "lines": [{"id": "x"}]}),
            json!({"action": "add", "limit": 3.0, "ids": null}),
        ] {
            assert_eq!(check(&schema(), &ok), Ok(()), "{ok}");
        }
    }

    #[test]
    fn the_reason_names_the_argument_and_lists_the_right_ones() {
        for (bad, why) in [
            (json!({"action": "add", "foo": 1}), "unknown argument `foo`"),
            (json!({}), "`action` is required"),
            (json!({"action": null}), "`action` is required"),
            (
                json!({"action": "x"}),
                "`action` must be one of \"add\" | \"drop\"",
            ),
            (
                json!({"action": "add", "limit": "3"}),
                "`limit` must be integer",
            ),
            (
                json!({"action": "add", "ids": "a"}),
                "`ids` must be array of string",
            ),
            (
                json!({"action": "add", "ids": [1]}),
                "`ids[0]` must be string",
            ),
            (
                json!({"action": "add", "lines": [{}]}),
                "`lines[0].id` is required",
            ),
            (json!([]), "`arguments` must be object"),
        ] {
            let e = check(&schema(), &bad).unwrap_err();
            assert!(e.starts_with(why), "{bad}: {e}");
            assert!(
                e.contains("`action` (one of \"add\" | \"drop\", required)"),
                "{e}"
            );
        }
        let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
        let e = check(&none, &json!({"a": 1})).unwrap_err();
        assert!(e.ends_with("takes no arguments"), "{e}");
    }
}
