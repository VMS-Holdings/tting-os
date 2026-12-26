//! 켜진 플러그인이 낸 도구. plugins 모듈이 달고 chat · runs 가 읽는다.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::AppResult;

/// 사용자가 직접 붙인 MCP 서버와 이름이 겹치지 않게 앞에 붙인다.
const SERVER_PREFIX: &str = "plugin-";
pub const PLUGIN_MCP_PATH: &str = "/mcp/plugins";

/// 승인 카드를 띄우는 때.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Ask {
    #[default]
    Never,
    Always,
    /// `action` 이 이 가운데 하나일 때
    On(Vec<String>),
}

impl Ask {
    pub fn wants(&self, args: &Value) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::On(actions) => args["action"]
                .as_str()
                .is_some_and(|a| actions.iter().any(|x| x == a)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginTool {
    pub name: String,
    pub read_only: bool,
    pub ask: Ask,
}

#[derive(Debug, Clone)]
pub struct PluginServer {
    pub id: String,
    pub version: String,
    /// 지금 화면 언어의 이름과 한 줄 설명
    pub name: String,
    pub about: String,
    pub tools: Vec<PluginTool>,
}

impl PluginServer {
    pub fn server_name(&self) -> String {
        format!("{SERVER_PREFIX}{}", self.id)
    }

    pub fn path(&self) -> String {
        format!("{PLUGIN_MCP_PATH}/{}", self.id)
    }

    pub fn tool_name(&self, tool: &str) -> String {
        format!("mcp__{}__{tool}", self.server_name())
    }
}

/// `mcp__plugin-<id>__<도구>` → (id, 도구)
pub fn plugin_tool(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("mcp__")?
        .strip_prefix(SERVER_PREFIX)?
        .split_once("__")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardRow {
    pub label: String,
    pub value: String,
}

/// 플러그인이 자기 자료로 만든 승인 카드 글.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// 플러그인 이름
    #[serde(default)]
    pub from: String,
    pub title: String,
    pub rows: Vec<CardRow>,
    /// 카드를 만든 때의 자료. 실행할 때 플러그인이 다시 견준다
    #[serde(default)]
    pub stamp: Value,
}

/// 사람이 카드에서 허용한 호출 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct Approved {
    pub session: String,
    pub plugin: String,
    pub tool: String,
    pub args: Value,
    pub stamp: Value,
}

pub type CardFuture = Pin<Box<dyn Future<Output = AppResult<Card>> + Send>>;

pub trait PluginTools: Send + Sync {
    /// 도구를 낸 켜진 플러그인 (id 순).
    fn servers(&self) -> Vec<PluginServer>;
    /// 할 수 없는 일이면 까닭을 오류로 준다.
    fn card(&self, plugin: &str, tool: &str, args: &Value) -> CardFuture;
    /// 이 호출을 한 번 통과시킨다.
    fn approve(&self, call: Approved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_plugin_tool_is_told_apart_from_other_servers() {
        let s = PluginServer {
            id: "customer_service".into(),
            version: "0.1.0".into(),
            name: String::new(),
            about: String::new(),
            tools: vec![],
        };
        let full = s.tool_name("edit_customer_service_dashboard");
        assert_eq!(
            plugin_tool(&full),
            Some(("customer_service", "edit_customer_service_dashboard"))
        );
        for other in ["Bash", "mcp__shop__shop_orders", "mcp__plugin-shop"] {
            assert_eq!(plugin_tool(other), None, "{other}");
        }
    }

    #[test]
    fn a_card_is_wanted_for_the_listed_actions_only() {
        let some = Ask::On(vec!["send".into()]);
        assert!(some.wants(&json!({"action": "send"})));
        assert!(!some.wants(&json!({"action": "draft"})));
        assert!(!some.wants(&json!({})));
        assert!(Ask::Always.wants(&json!({})));
        assert!(!Ask::Never.wants(&json!({"action": "send"})));
    }
}
