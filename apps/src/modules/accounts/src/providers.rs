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
}

impl Provider {
    pub fn login(&self, kind: LoginKind) -> Option<&'static Login> {
        self.logins.iter().find(|l| l.kind == kind)
    }

    pub fn oauth(&self) -> bool {
        !self.mcp_url.is_empty()
    }
}

pub const CUSTOM: &str = "custom";
pub const CUSTOM_NAME_KEY: &str = "server.provider.custom";

pub const PROVIDERS: [Provider; 9] = [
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
        logins: &[],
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
        logins: GOOGLE_LOGINS,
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
