//! 판정 모델이 돌려줄 JSON 형식. 지침(`skills/batch/task-intake`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

pub(crate) static VERDICTS: LazyLock<Value> = LazyLock::new(|| {
    items(json!({
        "type": "object",
        "properties": {
            "i": {"type": "integer"},
            "verdict": {"type": "string", "enum": ["task", "not_task", "unsure"]},
            "reason": {"type": "string"},
            "title": {"type": ["string", "null"]},
            "due": {"type": ["string", "null"]},
        },
        "required": ["i", "verdict", "reason"],
        "additionalProperties": false
    }))
});

/// 앱 언어로 다시 쓴 제목과 이유.
pub(crate) static REWRITTEN: LazyLock<Value> = LazyLock::new(|| {
    items(json!({
        "type": "object",
        "properties": {
            "i": {"type": "integer"},
            "title": {"type": ["string", "null"]},
            "reason": {"type": "string"},
        },
        "required": ["i", "title", "reason"],
        "additionalProperties": false
    }))
});

fn items(item: Value) -> Value {
    json!({
        "type": "object",
        "properties": {"items": {"type": "array", "items": item}},
        "required": ["items"],
        "additionalProperties": false
    })
}
