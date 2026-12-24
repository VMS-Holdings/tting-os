//! 판정 모델이 돌려줄 JSON 형식. 지침(`skills/knowledge/*`)과 달리 사용자가 고치지 않는 상수다.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::ontology::TBox;

pub(crate) const MAX_FACTS: usize = 20;
pub(crate) const DUPLICATE_RELATIONS: [&str; 4] = ["duplicate", "follow_up", "subtask", "new"];

/// 사람이 읽을 글 칸. 원문이 다른 언어여도 `language`(언어 이름)로 쓰게 칸 설명에 적는다.
fn written(language: &str) -> Value {
    if language.is_empty() {
        return json!({"type": "string"});
    }
    json!({"type": "string", "description": format!("Written in {language}, even when the source is in another language.")})
}

/// 사실 추출. `type` · 관계 이름에 넣을 수 있는 값만 TBox 에서 온다.
pub(crate) fn extract(tbox: &TBox, language: &str) -> Value {
    let types: Vec<&String> = tbox.class_order.iter().collect();
    let relation = json!({
        "type": "object",
        "properties": {"rel": {"type": "string", "enum": tbox.rel_order}, "to": {"type": "string"}},
        "required": ["rel", "to"]
    });
    json!({
        "type": "object",
        "properties": {
            "statements": {
                "type": "array",
                "maxItems": MAX_FACTS,
                "items": {
                    "type": "object",
                    "properties": {
                        "quote": {"type": "string"},
                        "reasoning": written(language),
                        "type": {"type": "string", "enum": types},
                        "title": written(language),
                        "body": written(language),
                        "fact_key": {"type": "string"},
                        "value": {"type": "string"},
                        "topic": {"type": "string"},
                        "subject": {"type": "string"},
                        "qualifiers": {"type": "object"},
                        "phenomenon_at": {"type": "string"},
                        "same_as": {"type": "string"},
                        "relations": {"type": "array", "items": relation},
                        "entities": {"type": "array", "maxItems": MAX_MENTIONS, "items": mention(&crate::entities::types(tbox), language)}
                    },
                    "required": ["quote", "reasoning", "type", "title"]
                }
            }
        },
        "required": ["statements"]
    })
}

/// 충돌 게이트 3단 판정.
pub(crate) static CONFLICT: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "verdict": {"type": "string", "enum": ["contradict", "supersede", "duplicate", "scoped_coexist", "unrelated"]},
            "confidence": {"type": "number", "minimum": 0, "maximum": 1},
            "reason": {"type": "string"}
        },
        "required": ["verdict", "confidence", "reason"]
    })
});

pub(crate) const REWRITE_EFFECTS: [&str; 5] =
    ["same", "extends", "overturns", "contradicts", "unrelated"];

/// 새 근거가 저장된 지식에 하는 일과, 고친 뒤의 글.
pub(crate) fn rewrite(language: &str) -> Value {
    let nullable = |mut v: Value| {
        v["type"] = json!(["string", "null"]);
        v
    };
    json!({
        "type": "object",
        "properties": {
            "reasoning": written(language),
            "effect": {"type": "string", "enum": REWRITE_EFFECTS},
            "now": written(language),
            "what": written(language),
            "why": nullable(written(language)),
            "title": nullable(written(language))
        },
        "required": ["reasoning", "effect", "now", "what"]
    })
}

pub(crate) const ENTITY_VERDICTS: [&str; 4] = ["same", "part_of", "contains", "different"];

/// 새 이름이 사전의 어느 엔티티와 같은지 (b08 5단계: 후보 몇 개 가운데 고르기).
pub(crate) static ENTITY_RESOLVE: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "items": {"type": "array", "items": {"type": "object", "properties": {
                "i": {"type": "integer"},
                "reasoning": {"type": "string"},
                "verdict": {"type": "string", "enum": ENTITY_VERDICTS},
                "candidate": {"type": "integer", "description": "the candidate c the verdict is about, or -1"},
                "confidence": {"type": "number", "minimum": 0, "maximum": 1}
            }, "required": ["i", "verdict", "candidate", "confidence"]}}
        },
        "required": ["items"]
    })
});

/// 지식이 무엇에 관한 것인지 닫힌 목록에서 고르기.
pub(crate) static ENTITY_LINK: LazyLock<Value> = LazyLock::new(|| {
    let picks = json!({"type": "array", "items": {"type": "integer"}});
    json!({
        "type": "object",
        "properties": {
            "items": {"type": "array", "items": {"type": "object", "properties": {
                "i": {"type": "integer"}, "about": picks, "applies_to": picks
            }, "required": ["i", "about", "applies_to"]}}
        },
        "required": ["items"]
    })
});

/// 글에 나온 엔티티의 종류와 이름. `types` 는 TBox 의 엔티티 종류다.
pub(crate) fn entity_mentions(types: &[String], language: &str) -> Value {
    json!({
        "type": "object",
        "properties": {
            "items": {"type": "array", "items": {"type": "object", "properties": {
                "i": {"type": "integer"},
                "entities": {"type": "array", "maxItems": MAX_MENTIONS, "items": mention(types, language)}
            }, "required": ["i", "entities"]}}
        },
        "required": ["items"]
    })
}

pub(crate) const MAX_MENTIONS: usize = 4;

/// 추출이 내는 엔티티 한 건: 사전에 있으면 그 `id`, 없으면 새 엔티티 제안(종류 · 이름 · 무엇인지 한 줄).
pub(crate) fn mention(types: &[String], language: &str) -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string", "description": "id of an entity in the dictionary shown in the input"},
            "type": {"type": "string", "enum": types},
            "name": {"type": "string"},
            "what": written(language)
        }
    })
}

pub(crate) const RELEVANCES: [&str; 3] = ["work", "company_life", "off_work"];

/// 후보가 업무 소식인지 가르기.
pub(crate) static RELEVANCE: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "items": {"type": "array", "items": {"type": "object", "properties": {
                "i": {"type": "integer"},
                "relevance": {"type": "string", "enum": RELEVANCES}
            }, "required": ["i", "relevance"]}}
        },
        "required": ["items"]
    })
});

/// 겹치는 일 판정 (챔피언 겨루기).
pub(crate) static DUPLICATE: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "rounds": {"type": "array", "items": {"type": "object", "properties": {
                "champion": {"type": "integer"}, "challenger": {"type": "integer"}, "winner": {"type": "integer"}, "why": {"type": "string"}
            }, "required": ["champion", "challenger", "winner"]}},
            "champion": {"type": "integer", "description": "final champion candidate i, or -1 if none"},
            "relation": {"type": "string", "enum": DUPLICATE_RELATIONS},
            "confidence": {"type": "number", "minimum": 0, "maximum": 1},
            "reason": {"type": "string"}
        },
        "required": ["champion", "relation", "confidence", "reason"]
    })
});

/// 검색 상위 후보 재정렬.
pub(crate) static RERANK: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {"order": {"type": "array", "items": {"type": "integer"}}},
        "required": ["order"]
    })
});

/// 커뮤니티 이름 · 요약.
pub(crate) static COMMUNITY: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "label": {"type": "string", "description": "short community name"},
            "summary": {"type": "string", "description": "2-3 sentence summary"}
        },
        "required": ["label", "summary"]
    })
});

/// 기간 일화 요약.
pub(crate) static ROLLUP: LazyLock<Value> = LazyLock::new(
    || json!({"type": "object", "properties": {"summary": {"type": "string"}}, "required": ["summary"]}),
);
