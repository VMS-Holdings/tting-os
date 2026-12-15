//! 제공자 정의. 실측 · 수집은 Notion · Linear 부터. 나머지 주소 · 방식은 실측 후 고친다.

use serde::{Deserialize, Serialize};
use tting_os_base::{AppError, AppResult};

/// 연결 방식. `ORDER` 가 시도 순서.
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

/// OAuth 와 따로 붙는 길. 설정 `accounts.<계정>.method` 에 이 이름이 들어간다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginKind {
    /// 아이디 + 비밀번호(앱 비밀번호 포함). 키 저장소 `accounts/<계정>/password`
    Password,
    /// 키 저장소 `accounts/<계정>/token`
    ApiKey,
}

impl LoginKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LoginKind::Password => "password",
            LoginKind::ApiKey => "api_key",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [LoginKind::Password, LoginKind::ApiKey]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
}

/// 로그인 하나로 만드는 계정 하나: 수집 소스와 그 서버 기본 주소.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct LoginEndpoint {
    pub source: &'static str,
    pub server: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Login {
    pub kind: LoginKind,
    pub endpoints: &'static [LoginEndpoint],
    /// 사용자가 서버 주소를 넣거나 바꿀 수 있다.
    pub custom_server: bool,
    /// 입력 창에 보일 제공자별 준비 안내 문구 키.
    pub note_key: Option<&'static str>,
}

/// 소스 하나를 API 키 하나로 받는 길.
const fn api_key_login(endpoints: &'static [LoginEndpoint]) -> Login {
    Login {
        kind: LoginKind::ApiKey,
        endpoints,
        custom_server: false,
        note_key: None,
    }
}

const NOTION_LOGINS: &[Login] = &[api_key_login(&[LoginEndpoint {
    source: "notion",
    server: None,
}])];
const LINEAR_LOGINS: &[Login] = &[api_key_login(&[LoginEndpoint {
    source: "linear",
    server: None,
}])];
const GITHUB_LOGINS: &[Login] = &[api_key_login(&[LoginEndpoint {
    source: "github",
    server: None,
}])];
const SLACK_LOGINS: &[Login] = &[api_key_login(&[LoginEndpoint {
    source: "slack",
    server: None,
}])];
/// 네이버는 OAuth 로 메일 · 캘린더를 열지 않아 2단계 인증의 애플리케이션 비밀번호로 IMAP · CalDAV 에 붙는다.
const NAVER_LOGINS: &[Login] = &[Login {
    kind: LoginKind::Password,
    endpoints: &[
        LoginEndpoint {
            source: "imap",
            server: Some("imap.naver.com:993"),
        },
        LoginEndpoint {
            source: "caldav",
            server: Some("https://caldav.calendar.naver.com"),
        },
    ],
    custom_server: false,
    note_key: Some("settings.connections.login_note.naver"),
}];
/// Gmail 은 2단계 인증의 앱 비밀번호로 IMAP 을 연다(캘린더는 OAuth 로만).
const GOOGLE_LOGINS: &[Login] = &[Login {
    kind: LoginKind::Password,
    endpoints: &[LoginEndpoint {
        source: "imap",
        server: Some("imap.gmail.com:993"),
    }],
    custom_server: false,
    note_key: Some("settings.connections.login_note.google"),
}];
const IMAP_LOGINS: &[Login] = &[Login {
    kind: LoginKind::Password,
    endpoints: &[LoginEndpoint {
        source: "imap",
        server: None,
    }],
    custom_server: true,
    note_key: None,
}];
const CALDAV_LOGINS: &[Login] = &[Login {
    kind: LoginKind::Password,
    endpoints: &[LoginEndpoint {
        source: "caldav",
        server: None,
    }],
    custom_server: true,
    note_key: None,
}];

/// 같은 동의로 함께 만드는 다른 MCP 서버 계정.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct McpEndpoint {
    pub source: &'static str,
    pub mcp_url: &'static str,
}

/// 표준 MCP OAuth(RFC 8707 `resource` · MCP 도구로 사람 확인)와 다른 점.
#[derive(Debug, Clone, Copy)]
pub struct OAuthOpts {
    pub also: &'static [McpEndpoint],
    /// 인가 요청에 더하는 값.
    pub auth_params: &'static [(&'static str, &'static str)],
    /// `resource` 를 보낸다.
    pub resource: bool,
    /// 사람 확인을 MCP 도구 대신 OpenID userinfo 로 한다.
    pub userinfo: Option<&'static str>,
    /// 내 앱 입력 창의 준비 안내 문구 키와 앱을 만드는 곳.
    pub my_app_note_key: Option<&'static str>,
    pub my_app_url: Option<&'static str>,
    /// MCP 없이 붙는 제공자의 인가 서버. 있으면 MCP 메타데이터를 찾지 않는다.
    pub auth_server: Option<FixedAuth>,
}

#[derive(Debug, Clone, Copy)]
pub struct FixedAuth {
    pub issuer: &'static str,
    pub authorization_endpoint: &'static str,
    pub token_endpoint: &'static str,
}

pub const STANDARD: OAuthOpts = OAuthOpts {
    also: &[],
    auth_params: &[],
    resource: true,
    userinfo: None,
    my_app_note_key: None,
    my_app_url: None,
    auth_server: None,
};

/// Google 인가 서버는 DCR · CIMD 가 없어 내 앱으로 붙는다. 갱신 토큰은 `access_type=offline` 일 때만 준다.
/// <https://developers.google.com/identity/protocols/oauth2/native-app>
const GOOGLE_OAUTH: OAuthOpts = OAuthOpts {
    also: &[McpEndpoint {
        source: "gmail",
        mcp_url: "https://gmailmcp.googleapis.com/mcp/v1",
    }],
    auth_params: &[("access_type", "offline"), ("prompt", "consent")],
    resource: false,
    userinfo: Some("https://openidconnect.googleapis.com/v1/userinfo"),
    my_app_note_key: Some("settings.connections.my_app_note.google"),
    my_app_url: Some(
        "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp&clientType=desktop&isAgent=true",
    ),
    auth_server: None,
};

/// Microsoft 는 원격 MCP · DCR 이 없어 Graph 를 내 앱(Entra 공용 클라이언트)으로 쓴다. v2.0 끝점은 `resource` 를 받지 않는다.
/// <https://learn.microsoft.com/entra/identity-platform/v2-oauth2-auth-code-flow>
const MICROSOFT_OAUTH: OAuthOpts = OAuthOpts {
    also: &[McpEndpoint {
        source: "outlook",
        mcp_url: "",
    }],
    auth_params: &[],
    resource: false,
    userinfo: Some("https://graph.microsoft.com/oidc/userinfo"),
    my_app_note_key: Some("settings.connections.my_app_note.microsoft"),
    my_app_url: Some(
        "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade",
    ),
    auth_server: Some(FixedAuth {
        issuer: "https://login.microsoftonline.com/common/v2.0",
        authorization_endpoint: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token_endpoint: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    }),
};

#[derive(Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name_key: &'static str,
    /// Streamable HTTP. 비면 OAuth 연결이 없다.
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
    /// OAuth 와 따로 아이디 · 비밀번호나 API 키로 붙는 길.
    pub logins: &'static [Login],
    pub opts: OAuthOpts,
}

impl Provider {
    pub fn login(&self, kind: LoginKind) -> Option<&'static Login> {
        self.logins.iter().find(|l| l.kind == kind)
    }

    pub fn oauth(&self) -> bool {
        !self.mcp_url.is_empty() || self.opts.auth_server.is_some()
    }
}

pub const CUSTOM: &str = "custom";
pub const CUSTOM_NAME_KEY: &str = "server.provider.custom";

pub const PROVIDERS: [Provider; 10] = [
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
        logins: NOTION_LOGINS,
        opts: STANDARD,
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
        logins: LINEAR_LOGINS,
        opts: STANDARD,
    },
    Provider {
        id: "atlassian",
        name_key: "server.provider.atlassian",
        mcp_url: "https://mcp.atlassian.com/v2/mcp",
        source: Some("jira"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[
            "read:me",
            "read:account",
            "offline_access",
            "read:jira:agent-interface",
            "search:jira:agent-interface",
            "read:confluence:agent-interface",
            "search:confluence:agent-interface",
        ],
        write_scopes: &[
            "write:jira:agent-interface",
            "write:confluence:agent-interface",
        ],
        identity_tools: &[("atlassianUserInfo", "{}")],
        workspace_tool: None,
        logins: &[],
        opts: STANDARD,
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
        logins: GITHUB_LOGINS,
        opts: STANDARD,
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
        logins: SLACK_LOGINS,
        opts: STANDARD,
    },
    Provider {
        id: "google",
        name_key: "server.provider.google",
        mcp_url: "https://calendarmcp.googleapis.com/mcp/v1",
        source: Some("gcal"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[
            "openid",
            "email",
            "https://www.googleapis.com/auth/calendar.readonly",
            "https://www.googleapis.com/auth/gmail.readonly",
        ],
        write_scopes: &["https://www.googleapis.com/auth/calendar.events"],
        identity_tools: &[],
        workspace_tool: None,
        logins: GOOGLE_LOGINS,
        opts: GOOGLE_OAUTH,
    },
    Provider {
        id: "microsoft",
        name_key: "server.provider.microsoft",
        mcp_url: "",
        source: Some("outlook_calendar"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[
            "openid",
            "email",
            "profile",
            "offline_access",
            "User.Read",
            "Mail.Read",
            "Calendars.Read",
        ],
        write_scopes: &["Calendars.ReadWrite"],
        identity_tools: &[],
        workspace_tool: None,
        logins: &[],
        opts: MICROSOFT_OAUTH,
    },
    Provider {
        id: "naver",
        name_key: "server.provider.naver",
        mcp_url: "",
        source: Some("caldav"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[],
        workspace_tool: None,
        logins: NAVER_LOGINS,
        opts: STANDARD,
    },
    Provider {
        id: "caldav",
        name_key: "server.provider.caldav",
        mcp_url: "",
        source: Some("caldav"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[],
        workspace_tool: None,
        logins: CALDAV_LOGINS,
        opts: STANDARD,
    },
    Provider {
        id: "imap",
        name_key: "server.provider.imap",
        mcp_url: "",
        source: Some("imap"),
        preregistered_client_id: None,
        device_flow: None,
        tting_shared: false,
        read_scopes: &[],
        write_scopes: &[],
        identity_tools: &[],
        workspace_tool: None,
        logins: IMAP_LOGINS,
        opts: STANDARD,
    },
];

/// tting 계정 로그인. 연결 화면 목록에는 넣지 않는다. 주소는 `tting.mcp_url` 을 따른다.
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
    logins: &[],
    opts: STANDARD,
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
        assert!(
            PROVIDERS
                .iter()
                .all(|p| p.mcp_url.is_empty() || p.mcp_url.starts_with("https://"))
        );
        assert!(PROVIDERS.iter().all(|p| p.oauth() || !p.logins.is_empty()));
        assert_eq!(
            serde_json::to_value(Method::MyApp).unwrap(),
            serde_json::json!("my_app")
        );
    }
}
