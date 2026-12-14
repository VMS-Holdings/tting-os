//! `ChatEvent` — 이벤트 종류 `chat` 으로 그대로 내보낸다. 필드 이름(camelCase)은 화면과의 계약이다.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum ChatEvent {
    Text {
        #[serde(rename = "sessionId")]
        session_id: String,
        text: String,
    },
    Tool {
        #[serde(rename = "sessionId")]
        session_id: String,
        id: String,
        name: String,
        input: Value,
        parent: Option<String>,
    },
    ToolResult {
        #[serde(rename = "sessionId")]
        session_id: String,
        id: String,
        #[serde(rename = "isError")]
        is_error: bool,
        parent: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        background: Option<bool>,
    },
    Approval {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "requestId")]
        request_id: String,
        tool: String,
        input: Value,
        description: Option<String>,
    },
    ApprovalAnswered {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "requestId")]
        request_id: String,
    },
    Done {
        #[serde(rename = "sessionId")]
        session_id: String,
        text: String,
        #[serde(rename = "costUsd")]
        cost_usd: f64,
        #[serde(rename = "isError")]
        is_error: bool,
        subtype: Option<String>,
        continues: bool,
    },
    Error {
        #[serde(rename = "sessionId")]
        session_id: String,
        message: String,
    },
    Closed {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Turn {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_matches_spec() {
        let e = ChatEvent::Done {
            session_id: "s".into(),
            text: "t".into(),
            cost_usd: 0.5,
            is_error: false,
            subtype: None,
            continues: false,
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "done");
        assert_eq!(v["sessionId"], "s");
        assert_eq!(v["costUsd"], 0.5);
        let a = ChatEvent::ApprovalAnswered {
            session_id: "s".into(),
            request_id: "r".into(),
        };
        assert_eq!(
            serde_json::to_value(&a).unwrap()["type"],
            "approval_answered"
        );
        let r = ChatEvent::ToolResult {
            session_id: "s".into(),
            id: "i".into(),
            is_error: true,
            parent: None,
            background: None,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["isError"], true);
        assert!(v.get("background").is_none());
    }
}
