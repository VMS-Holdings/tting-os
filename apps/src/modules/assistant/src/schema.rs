//! 모델 답의 JSON 형식.

use serde_json::{Value, json};

use crate::library::MOODS;

/// 모습마다 사용자의 파일 하나(`source`)나 그린 그림(`svg`).
pub(crate) fn character() -> Value {
    let look = json!({
        "type": "object",
        "properties": {
            "source": {"type": ["string", "null"]},
            "svg": {"type": ["string", "null"]},
        },
        "required": ["source", "svg"],
    });
    let moods: serde_json::Map<String, Value> = MOODS
        .iter()
        .map(|m| (m.to_string(), look.clone()))
        .collect();
    json!({
        "type": "object",
        "properties": {"moods": {"type": "object", "properties": moods, "required": MOODS}},
        "required": ["moods"],
    })
}
