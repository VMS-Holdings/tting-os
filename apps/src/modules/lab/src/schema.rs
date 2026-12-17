//! 판정 모델이 돌려줄 JSON 형식. 지침(`skills/lab/prompt-test`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

pub(crate) const SCORE_MAX: i64 = 100;

pub(crate) static VERDICT: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "score": {"type": "integer", "minimum": 0, "maximum": SCORE_MAX},
            "reason": {"type": "string"}
        },
        "required": ["score", "reason"],
        "additionalProperties": false
    })
});
