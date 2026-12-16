//! 모델 식별 규약. Claude 는 맨 모델 ID, Antigravity 는 `agy:<id>`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Claude,
    Agy,
}

pub const AGY_PREFIX: &str = "agy:";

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
    fn engine_lock() {
        assert!(can_switch_model(0, "claude-opus-5-5", "agy:x"));
        assert!(!can_switch_model(3, "claude-opus-5-5", "agy:x"));
        assert!(can_switch_model(3, "claude-opus-5-5", "claude-sonnet-5-5"));
    }
}
