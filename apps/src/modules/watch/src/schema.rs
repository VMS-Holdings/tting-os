//! 판정 모델이 돌려줄 JSON 형식. 지침(`skills/batch/watch-digest`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

/// 원문이 바뀐 곳 요약 (`## diff`).
pub(crate) static DIFF: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {"material": {"type": "boolean"}, "summary": {"type": "string"}},
        "required": ["material", "summary"],
        "additionalProperties": false
    })
});

/// 원문 첫 링크의 내용 요약 (`## link`).
pub(crate) static LINK: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {"summary": {"type": "string"}},
        "required": ["summary"],
        "additionalProperties": false
    })
});
