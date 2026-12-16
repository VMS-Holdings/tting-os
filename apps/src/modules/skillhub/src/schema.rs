//! 판정 모델이 돌려줄 JSON 형식. 지침(`skills/skillhub/skill-review`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

pub(crate) const SCORE_MAX: i64 = 100;
pub(crate) const POINTS_MAX: usize = 5;

/// 스킬 평가 (`## system`).
pub(crate) static REVIEW: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "score": {"type": "integer", "minimum": 0, "maximum": SCORE_MAX},
            "summary": {"type": "string"},
            "strengths": {"type": "array", "items": {"type": "string"}, "maxItems": POINTS_MAX},
            "improvements": {"type": "array", "items": {"type": "string"}, "maxItems": POINTS_MAX}
        },
        "required": ["score", "summary", "strengths", "improvements"],
        "additionalProperties": false
    })
});
