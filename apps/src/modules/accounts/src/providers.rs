//! 제공자 정의 (05 §5). 1단계 실측 · 수집은 Notion · Linear. 나머지 주소 · 방식은 실측 후 고친다 (09 C1).

use serde::{Deserialize, Serialize};
use tting_os_base::{AppError, AppResult};

/// 연결 방식. 숫자는 05 §1 의 시도 순서.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Preregistered,
    Cimd,
    Dcr,
    TtingShared,
    Device,
    MyApp,
    ApiKey,
}

impl Method {
    pub const ORDER: [Method; 7] = [
        Method::Preregistered,
        Method::Cimd,
        Method::Dcr,
        Method::TtingShared,
        Method::Device,
        Method::MyApp,
        Method::ApiKey,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Preregistered => "preregistered",
            Method::Cimd => "cimd",
            Method::Dcr => "dcr",
            Method::TtingShared => "tting_shared",
            Method::Device => "device",
            Method::MyApp => "my_app",
            Method::ApiKey => "api_key",
        }
    }
}

/// RFC 8628 끝점. 인가 서버 메타데이터에 없을 때만 쓴다.
#[derive(Debug, Clone, Copy)]
pub struct DeviceFlow {
    pub device_authorization_endpoint: &'static str,
    pub token_endpoint: &'static str,
}

#[derive(Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name_key: &'static str,
    /// Streamable HTTP
    pub mcp_url: &'static str,
    /// 수집 소스 (없으면 도구 전용)
    pub source: Option<&'static str>,
    /// 공개 클라이언트 ID (비밀 아님)
    pub preregistered_client_id: Option<&'static str>,
    pub device_flow: Option<DeviceFlow>,
    pub tting_shared: bool,
    pub read_scopes: &'static [&'static str],
    pub write_scopes: &'static [&'static str],
    /// `(도구, 인자 JSON)`. `tools/list` 에 있는 첫 번째를 쓴다.
    pub identity_tools: &'static [(&'static str, &'static str)],
    /// 사용자 확인 결과에 워크스페이스가 없을 때 이름을 읽는 도구.
    pub workspace_tool: Option<&'static str>,
}

pub const CUSTOM: &str = "custom";
pub const CUSTOM_NAME_KEY: &str = "server.provider.custom";

pub const PROVIDERS: [Provider; 6] = [
    Provider {
        id: "notion",
        name_key: "server.provider.notion",
        mcp_url: "https://mcp.notion.com/mcp",
        source: Some("notion"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[("notion-get-self", "{}"), ("get-self", "{}")],
        workspace_tool: None,
    },
    Provider {
        id: "linear",
        name_key: "server.provider.linear",
        mcp_url: "https://mcp.linear.app/mcp",
        source: Some("linear"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &["read"],
        write_scopes: &["write"],
        identity_tools: &[("whoami", "{}"), ("get_user", r#"{"query":"me"}"#)],
        workspace_tool: Some("get_workspace"),
    },
    Provider {
        id: "atlassian",
        name_key: "server.provider.atlassian",
        mcp_url: "https://mcp.atlassian.com/v1/mcp",
        source: Some("jira"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[("atlassianUserInfo", "{}")],
        workspace_tool: None,
    },
    Provider {
        id: "github",
        name_key: "server.provider.github",
        mcp_url: "https://api.githubcopilot.com/mcp/",
        source: Some("github"),
        // GitHub OAuth App 을 등록하면 그 공개 클라이언트 ID 를 넣는다. 그 전에는 device flow 도 꺼진다.
        preregistered_client_id: None,
        device_flow: Some(DeviceFlow {
            device_authorization_endpoint: "https://github.com/login/device/code",
            token_endpoint: "https://github.com/login/oauth/access_token",
        }),
        tting_shared: false,
        read_scopes: &["read:user", "repo"],
        write_scopes: &[],
        identity_tools: &[("get_me", "{}")],
        workspace_tool: None,
    },
    Provider {
        id: "slack",
        name_key: "server.provider.slack",
        mcp_url: "https://mcp.slack.com/mcp",
        source: Some("slack"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: true,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[("slack_read_user_profile", "{}")],
        workspace_tool: None,
    },
    Provider {
        id: "google",
        name_key: "server.provider.google",
        mcp_url: "https://mcp.googleapis.com/mcp",
        source: None,
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: true,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[],
        workspace_tool: None,
    },
];

/// tting 계정 로그인 (03 §3-2). 연결 화면 목록에는 넣지 않는다. 주소는 `tting.mcp_url` 을 따른다.
pub const TTING: Provider = Provider {
    id: "tting",
    name_key: "server.provider.tting",
    mcp_url: "https://mcp.tting.ai/mcp",
    source: None,
    preregistered_client_id: None,
    device_flow: None,
    tting_shared: false,
    read_scopes: &["mcp:read", "mcp:run"],
    write_scopes: &[],
    identity_tools: &[("whoami", "{}")],
    workspace_tool: None,
};

pub fn provider(id: &str) -> AppResult<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id).ok_or_else(|| {
        AppError::invalid(format!("unknown provider: {id}")).keyed(
            "server.error.unknown_provider",
            "provider",
            id,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        assert_eq!(provider("linear").unwrap().source, Some("linear"));
        assert_eq!(provider("nope").unwrap_err().code(), "invalid");
        assert!(PROVIDERS.iter().all(|p| p.mcp_url.starts_with("https://")));
        assert_eq!(
            serde_json::to_value(Method::MyApp).unwrap(),
            serde_json::json!("my_app")
        );
    }
}
