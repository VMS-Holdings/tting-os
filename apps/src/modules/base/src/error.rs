use serde::Serialize;
use serde_json::{Map, Value};

/// 오류 문구. `key` 가 있으면 화면 · CLI 가 그 언어로 번역하고, `text` 는 로그 · 번역 실패 때 쓰는 영어 원문이다.
#[derive(Debug, Clone, Default)]
pub struct Msg {
    pub text: String,
    pub key: Option<&'static str>,
    pub vars: Map<String, Value>,
}

impl Msg {
    pub fn text(s: impl Into<String>) -> Self {
        Self {
            text: s.into(),
            ..Self::default()
        }
    }
}

impl std::fmt::Display for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// 서버·MCP·CLI 가 같이 쓰는 오류. `code` 는 RPC 응답과 UI 분기에 그대로 나간다.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Invalid(Msg),
    #[error("not found: {0}")]
    NotFound(Msg),
    #[error("conflict: {0}")]
    Conflict(Msg),
    #[error("forbidden: {0}")]
    Forbidden(Msg),
    #[error("unavailable: {0}")]
    Unavailable(Msg),
    #[error("{0}")]
    Internal(Msg),
}

impl AppError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(Msg::text(msg))
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(Msg::text(msg))
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(Msg::text(msg))
    }
    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::Forbidden(Msg::text(msg))
    }
    pub fn unavailable(msg: impl Into<String>) -> Self {
        Self::Unavailable(Msg::text(msg))
    }
    pub fn internal(msg: impl std::fmt::Display) -> Self {
        Self::Internal(Msg::text(msg.to_string()))
    }

    pub fn with_key(mut self, key: &'static str, vars: Map<String, Value>) -> Self {
        let m = self.msg_mut();
        m.key = Some(key);
        m.vars = vars;
        self
    }

    /// 자리표 하나짜리 [`with_key`](Self::with_key).
    pub fn keyed(self, key: &'static str, name: &str, value: impl Into<Value>) -> Self {
        let mut vars = Map::new();
        vars.insert(name.to_string(), value.into());
        self.with_key(key, vars)
    }

    fn msg(&self) -> &Msg {
        match self {
            Self::Invalid(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::Forbidden(m)
            | Self::Unavailable(m)
            | Self::Internal(m) => m,
        }
    }

    fn msg_mut(&mut self) -> &mut Msg {
        match self {
            Self::Invalid(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::Forbidden(m)
            | Self::Unavailable(m)
            | Self::Internal(m) => m,
        }
    }

    pub fn key(&self) -> Option<&'static str> {
        self.msg().key
    }

    /// 코드 접두사(`not found:` …) 없는 원문.
    pub fn text(&self) -> &str {
        &self.msg().text
    }

    pub fn vars(&self) -> &Map<String, Value> {
        &self.msg().vars
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Forbidden(_) => "forbidden",
            Self::Unavailable(_) => "unavailable",
            Self::Internal(_) => "internal",
        }
    }

    pub fn http_status(&self) -> u16 {
        match self {
            Self::Invalid(_) => 400,
            Self::NotFound(_) => 404,
            Self::Conflict(_) => 409,
            Self::Forbidden(_) => 403,
            Self::Unavailable(_) => 503,
            Self::Internal(_) => 500,
        }
    }

    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code(),
            key: self.key(),
            vars: self.vars().clone(),
            message: self.to_string(),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.body().serialize(s)
    }
}

/// RPC 오류 응답 `{ code, key, vars, message }`. `message` 는 요청 언어로 번역된 글 (없으면 원문).
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<&'static str>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub vars: Map<String, Value>,
    pub message: String,
}

pub type AppResult<T> = Result<T, AppError>;

pub fn vars(kv: &[(&str, &str)]) -> Map<String, Value> {
    kv.iter()
        .map(|(k, v)| (k.to_string(), Value::from(*v)))
        .collect()
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::invalid(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_error_body() {
        let e = AppError::invalid("Unsupported language: xx")
            .with_key("server.error.invalid_language", vars(&[("language", "xx")]));
        let b = serde_json::to_value(e.body()).unwrap();
        assert_eq!(b["code"], "invalid");
        assert_eq!(b["key"], "server.error.invalid_language");
        assert_eq!(b["vars"]["language"], "xx");
        let plain = AppError::not_found("x");
        assert_eq!(plain.text(), "x");
        assert!(
            serde_json::to_value(plain.body())
                .unwrap()
                .get("key")
                .is_none()
        );
    }
}
