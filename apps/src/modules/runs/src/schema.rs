//! 도구 없이 부르는 모델이 돌려줄 JSON 형식. 지침(스킬)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

/// 합친 대화의 요약.
pub(crate) static MERGE_SUMMARY: LazyLock<Value> = LazyLock::new(
    || json!({"type": "object", "properties": {"summary": {"type": "string"}}, "required": ["summary"]}),
);

/// 예약 프롬프트의 결과 글 (도구를 끌 수 없는 agy 용).
pub(crate) static JOB_RESULT: LazyLock<Value> = LazyLock::new(
    || json!({"type": "object", "properties": {"result": {"type": "string"}}, "required": ["result"]}),
);
