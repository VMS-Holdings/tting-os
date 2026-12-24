//! 보강 단계마다 모델이 돌려줄 JSON 형식. 지침(`skills/enrich/*`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

fn obj(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

/// `{items:[{i, ...}]}` — 묶음 입력의 `i` 마다 결과 하나.
fn items(item_props: Value, required: &[&str]) -> Value {
    let mut props = item_props;
    props["i"] = json!({"type": "integer"});
    let mut req = vec!["i"];
    req.extend_from_slice(required);
    obj(
        json!({"items": {"type": "array", "items": obj(props, &req)}}),
        &["items"],
    )
}

/// E1/E2 요약 + 요청 감지.
pub static SUMMARY: LazyLock<Value> = LazyLock::new(|| {
    items(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"},
            "is_ask": {"type": "boolean"}, "ask_title": {"type": "string"},
            "assignee": {"type": ["string", "null"]}, "due": {"type": ["string", "null"]},
        }),
        &["quote", "reasoning", "summary", "is_ask"],
    )
});

/// E3 회의록 요지.
pub static DIGEST: LazyLock<Value> = LazyLock::new(|| {
    let action = obj(
        json!({"owner": {"type": ["string", "null"]}, "text": {"type": "string"}, "due": {"type": ["string", "null"]}}),
        &["text"],
    );
    items(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"},
            "decisions": {"type": "array", "items": {"type": "string"}},
            "action_items": {"type": "array", "items": action},
        }),
        &["quote", "reasoning", "summary", "decisions", "action_items"],
    )
});

pub const KNOWLEDGE_RELATIONS: [&str; 3] = ["decided_by", "requested_by", "about"];
/// 뽑는 종류. 뒤의 셋은 아직 정해지지 않은 것이다 (TBox 의 `settled: false`).
pub const KNOWLEDGE_KINDS: [&str; 9] = [
    "decision",
    "promise",
    "fact",
    "preference",
    "rule",
    "policy",
    "proposal",
    "goal",
    "request",
];
/// 추출이 낼 수 있는 엔티티 종류 (TBox 의 엔티티 클래스).
pub const ENTITY_TYPES: [&str; 10] = [
    "person",
    "spec",
    "analysis",
    "system",
    "feature",
    "external_service",
    "project",
    "dataset",
    "guide",
    "glossary",
];
pub const MAX_ENTITIES: usize = 4;

/// E4 결정 · 약속 · 사람 정보 (앱 `remember` 로 넘긴다). 같은 대상은 같은 `fact_key` 로 모인다.
/// 사람이 읽을 칸에는 원문이 다른 언어여도 `language`(언어 이름)로 쓰라고 적는다.
pub fn knowledge(language: &str) -> Value {
    let written = json!({"type": "string", "description": format!("Written in {language}, even when the source is in another language.")});
    let relation = obj(
        json!({"rel": {"type": "string", "enum": KNOWLEDGE_RELATIONS}, "to": {"type": "string"}}),
        &["rel", "to"],
    );
    let entity = json!({"type": "object", "properties": {
        "id": {"type": "string", "description": "id of an entity in the item's `entities` dictionary"},
        "type": {"type": "string", "enum": ENTITY_TYPES}, "name": {"type": "string"}, "what": written,
    }});
    let fact = obj(
        json!({
            "quote": {"type": "string"}, "reasoning": written,
            "kind": {"type": "string", "enum": KNOWLEDGE_KINDS},
            "title": written, "text": written, "subject": {"type": ["string", "null"]},
            "fact_key": {"type": ["string", "null"]}, "value": {"type": ["string", "null"]},
            "topic": {"type": ["string", "null"]}, "same_as": {"type": ["string", "null"]},
            "relations": {"type": "array", "items": relation},
            "entities": {"type": "array", "maxItems": MAX_ENTITIES, "items": entity},
        }),
        &["quote", "reasoning", "kind", "title", "text"],
    );
    items(
        json!({"facts": {"type": "array", "items": fact}}),
        &["facts"],
    )
}

/// 늦게 붙은 멘션 재추출.
pub static ADDRESSED: LazyLock<Value> = LazyLock::new(|| {
    items(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "is_ask": {"type": "boolean"},
            "title": {"type": "string"}, "due": {"type": ["string", "null"]},
        }),
        &["quote", "reasoning", "is_ask"],
    )
});

/// 열린 요청 스레드 재판정 (자동 닫기).
pub static THREADS: LazyLock<Value> = LazyLock::new(|| {
    items(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "answered": {"type": "boolean"}}),
        &["quote", "reasoning", "answered"],
    )
});

/// E5/E6 하루 · 채널 요약 (Vault 에 쓴다).
pub static DAY: LazyLock<Value> = LazyLock::new(|| {
    let line = obj(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "text": {"type": "string"},
            "refs": {"type": "array", "items": {"type": "integer"}},
        }),
        &["quote", "reasoning", "text", "refs"],
    );
    obj(
        json!({"lines": {"type": "array", "items": line}}),
        &["lines"],
    )
});

/// E8 주제 요약.
pub static TOPIC: LazyLock<Value> = LazyLock::new(|| {
    let claim = obj(
        json!({"quote": {"type": "string"}, "text": {"type": "string"}, "ref": {"type": "integer"}}),
        &["quote", "text", "ref"],
    );
    obj(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"},
            "claims": {"type": "array", "items": claim},
        }),
        &["quote", "reasoning", "summary", "claims"],
    )
});

/// E8 주장의 근거 검증.
pub static GROUNDING: LazyLock<Value> = LazyLock::new(|| {
    items(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "grounded": {"type": "boolean"}}),
        &["quote", "reasoning", "grounded"],
    )
});
