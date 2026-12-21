//! 모델 식별 규약. Claude 는 맨 모델 ID, Antigravity 는 `agy:<id>`. 노력은 둘 다 뒤에 붙는다 (`claude-opus-5-5-high`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Claude,
    Agy,
}

impl Engine {
    pub fn other(self) -> Self {
        match self {
            Engine::Claude => Engine::Agy,
            Engine::Agy => Engine::Claude,
        }
    }
}

pub const AGY_PREFIX: &str = "agy:";
/// claude `--effort` 값. 없으면 엔진 기본.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

pub fn engine_of_model(model: &str) -> Engine {
    if model.starts_with(AGY_PREFIX) {
        Engine::Agy
    } else {
        Engine::Claude
    }
}

/// 엔진 CLI 에 넘길 모델 ID (`agy:` 접두사 제거).
pub fn engine_model_id(model: &str) -> &str {
    model.strip_prefix(AGY_PREFIX).unwrap_or(model)
}

/// Claude 모델 값을 (`--model`, `--effort`) 로 가른다. Antigravity 의 노력은 CLI 가 준 모델 ID 의 일부라 가르지 않는다.
pub fn split_effort(model: &str) -> (&str, Option<&str>) {
    match model.rsplit_once('-') {
        Some((id, e)) if engine_of_model(model) == Engine::Claude && EFFORTS.contains(&e) => {
            (id, Some(e))
        }
        _ => (model, None),
    }
}

pub fn with_effort(model: &str, effort: Option<&str>) -> String {
    match effort.filter(|e| !e.is_empty()) {
        Some(e) if engine_of_model(model) == Engine::Claude => format!("{model}-{e}"),
        _ => model.to_string(),
    }
}

/// 대화가 한 턴 이상 진행된 방은 같은 엔진 모델로만 바꿀 수 있다 (엔진 잠금).
pub fn can_switch_model(turns: i64, from: &str, to: &str) -> bool {
    turns == 0 || engine_of_model(from) == engine_of_model(to)
}

/// 플러그인 `type: 'model'` 설정 값 검증 (`MODEL_SETTING`).
pub fn is_valid_model_setting(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 80
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_by_prefix() {
        assert_eq!(engine_of_model("claude-opus-5-5"), Engine::Claude);
        assert_eq!(engine_of_model("agy:gemini-4-neon-high"), Engine::Agy);
        assert_eq!(
            engine_model_id("agy:gemini-4-neon-high"),
            "gemini-4-neon-high"
        );
        assert_eq!(engine_model_id("claude-sonnet-5-5"), "claude-sonnet-5-5");
    }

    #[test]
    fn effort_is_the_tail_of_a_claude_model() {
        for (model, id, effort) in [
            ("claude-opus-5-5-high", "claude-opus-5-5", Some("high")),
            ("claude-opus-5-5", "claude-opus-5-5", None),
            ("opus-max", "opus", Some("max")),
            ("agy:gemini-4-neon-high", "agy:gemini-4-neon-high", None),
        ] {
            assert_eq!(split_effort(model), (id, effort), "{model}");
            assert_eq!(with_effort(id, effort), model);
        }
        assert_eq!(with_effort("claude-opus-5-5", Some("")), "claude-opus-5-5");
        assert_eq!(
            with_effort("agy:gemini-4-flash", Some("low")),
            "agy:gemini-4-flash"
        );
    }

    #[test]
    fn engine_lock() {
        assert!(can_switch_model(0, "claude-opus-5-5", "agy:x"));
        assert!(!can_switch_model(3, "claude-opus-5-5", "agy:x"));
        assert!(can_switch_model(3, "claude-opus-5-5", "claude-sonnet-5-5"));
    }
}
