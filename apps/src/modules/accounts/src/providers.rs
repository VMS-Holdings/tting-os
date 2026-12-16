//! 제공자 카탈로그: 제공자 → 붙는 길([`Setup`]) → 끝점([`Endpoint`]).
//! 무엇으로 말하나([`Transport`])와 열쇠를 어떻게 받나([`Auth`])를 따로 적는다.

use serde::{Deserialize, Serialize};
use tting_os_base::{AppError, AppResult};

/// 열쇠를 얻은 방식. 앞의 일곱이 OAuth · API 키 시도 순서([`Method::ORDER`])다.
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
    AppPassword,
    SecretUrl,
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
            Method::AppPassword => "app_password",
            Method::SecretUrl => "secret_url",
        }
    }
}

/// RFC 8628 끝점. 인가 서버 메타데이터에 없을 때만 쓴다.
#[derive(Debug, Clone, Copy)]
pub struct DeviceFlow {
    pub device_authorization_endpoint: &'static str,
    pub token_endpoint: &'static str,
}

/// 무엇으로 말하나. 주소가 `None` 이면 사용자가 넣는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Transport {
    Mcp {
        url: &'static str,
    },
    Imap {
        server: Option<&'static str>,
    },
    Smtp {
        server: Option<&'static str>,
    },
    CalDav {
        server: Option<&'static str>,
    },
    Rest {
        url: &'static str,
    },
    /// 캘린더 주소 구독. 주소는 비밀이라 설정에 없다.
    Ics,
}

impl Transport {
    /// 설정 `accounts.<계정>.server` 에 들어가는 주소.
    pub fn server(self) -> Option<&'static str> {
        match self {
            Transport::Imap { server }
            | Transport::Smtp { server }
            | Transport::CalDav { server } => server,
            Transport::Mcp { .. } | Transport::Rest { .. } | Transport::Ics => None,
        }
    }

    pub fn asks_server(self) -> bool {
        matches!(
            self,
            Transport::Imap { server: None } | Transport::CalDav { server: None }
        )
    }

    pub fn mcp_url(self) -> Option<&'static str> {
        match self {
            Transport::Mcp { url } => Some(url),
            _ => None,
        }
    }
}

/// 할 수 있는 일. 쓰기 쪽은 계정마다 사용자가 켠다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    Read,
    Write,
    MailRead,
    MailSend,
    CalRead,
    CalWrite,
}

impl Cap {
    pub fn writes(self) -> bool {
        matches!(self, Cap::Write | Cap::MailSend | Cap::CalWrite)
    }
}

/// (할 수 있는 일, 그 일에 필요한 OAuth 스코프).
pub type CapScopes = (Cap, &'static [&'static str]);

/// 계정 하나가 되는 끝점.
#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    /// 설정 `accounts.<계정>.source`. 없으면 도구 전용.
    pub source: Option<&'static str>,
    pub transport: Transport,
    pub caps: &'static [CapScopes],
}

pub fn scopes(caps: &'static [CapScopes], writes: bool) -> Vec<&'static str> {
    caps.iter()
        .filter(|(c, _)| c.writes() == writes)
        .flat_map(|(_, s)| s.iter().copied())
        .collect()
}

/// 연결한 사람을 어떻게 알아내나.
#[derive(Debug, Clone, Copy)]
pub enum Whoami {
    /// `(도구, 인자 JSON)` 가운데 `tools/list` 에 있는 첫 번째. `workspace` 는 결과에 워크스페이스가 없을 때 이름을 읽는 도구.
    Tools {
        tools: &'static [(&'static str, &'static str)],
        workspace: Option<&'static str>,
    },
    /// OpenID Connect userinfo
    UserInfo(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct FixedAuth {
    pub issuer: &'static str,
    pub authorization_endpoint: &'static str,
    pub token_endpoint: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct OAuth {
    /// 공개 클라이언트 ID (비밀 아님)
    pub preregistered_client_id: Option<&'static str>,
    pub device_flow: Option<DeviceFlow>,
    pub tting_shared: bool,
    /// 끝점의 일과 상관없이 늘 청하는 스코프.
    pub base_scopes: &'static [&'static str],
    /// 인가 요청에 더하는 값.
    pub params: &'static [(&'static str, &'static str)],
    /// RFC 8707 `resource` 를 보낸다.
    pub resource: bool,
    pub whoami: Whoami,
    /// MCP 없이 붙는 제공자의 인가 서버. 있으면 MCP 메타데이터를 찾지 않는다.
    pub server: Option<FixedAuth>,
}

const fn whoami(tools: &'static [(&'static str, &'static str)]) -> Whoami {
    Whoami::Tools {
        tools,
        workspace: None,
    }
}

/// 표준 MCP OAuth.
pub const STANDARD: OAuth = OAuth {
    preregistered_client_id: None,
    device_flow: None,
    tting_shared: false,
    base_scopes: &[],
    params: &[],
    resource: true,
    whoami: whoami(&[]),
    server: None,
};

pub static CUSTOM_OAUTH: OAuth = OAuth {
    whoami: whoami(&[
        ("whoami", "{}"),
        ("get_me", "{}"),
        ("get-self", "{}"),
        ("get_user", r#"{"query":"me"}"#),
    ]),
    ..STANDARD
};

/// 열쇠를 어떻게 받나. 비밀은 연결마다 하나다.
#[derive(Debug, Clone, Copy)]
pub enum Auth {
    OAuth(&'static OAuth),
    ApiKey,
    /// 아이디 + (앱) 비밀번호
    AppPassword,
    /// 주소 자체가 비밀
    SecretUrl,
}

/// 안내 한 단계: 문구 키와 그 일을 하는 곳.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Step {
    pub text_key: &'static str,
    pub url: Option<&'static str>,
}

const fn step(text_key: &'static str, url: Option<&'static str>) -> Step {
    Step { text_key, url }
}

/// 한 번 연결하면 끝점마다 계정이 하나씩 생긴다.
#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub id: &'static str,
    pub auth: Auth,
    pub endpoints: &'static [Endpoint],
    /// 아이디 · 비밀번호 · 내 앱을 넣기 전에 할 일.
    pub steps: &'static [Step],
    pub blocked: &'static [Blocked],
}

impl Setup {
    pub fn oauth(&self) -> Option<&'static OAuth> {
        match self.auth {
            Auth::OAuth(o) => Some(o),
            _ => None,
        }
    }

    pub fn asks_server(&self) -> bool {
        self.endpoints.iter().any(|e| e.transport.asks_server())
    }

    /// 보내는 서버를 따로 묻는가. 비우면 읽기만 하는 연결이 된다.
    pub fn asks_send_server(&self) -> bool {
        self.endpoints
            .iter()
            .any(|e| matches!(e.transport, Transport::Smtp { server: None }))
    }
}

/// 이 길로 되지 않는 일과 이유. 화면이 숨기지 않고 보여 준다.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Blocked {
    pub cap: Cap,
    pub reason_key: &'static str,
}

#[derive(Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name_key: &'static str,
    /// 앞에 있는 것이 기본 길이다.
    pub setups: &'static [Setup],
}

impl Provider {
    /// `None` 이면 기본 길.
    pub fn setup(&self, id: Option<&str>) -> AppResult<&'static Setup> {
        let found = match id {
            Some(id) => self.setups.iter().find(|s| s.id == id),
            None => self.setups.first(),
        };
        found.ok_or_else(|| {
            AppError::invalid(format!("{}: no setup {}", self.id, id.unwrap_or_default())).keyed(
                "server.error.login_not_supported",
                "provider",
                self.id,
            )
        })
    }
}

pub const OAUTH: &str = "oauth";
pub const API_KEY: &str = "api_key";
pub const APP_PASSWORD: &str = "app_password";
pub const SECRET_URL: &str = "secret_url";

/// 보내기만 하는 계정의 소스. 수집하지 않는다.
pub const SMTP: &str = "smtp";

/// 캘린더 주소로 구독하는 계정의 소스.
pub const ICS: &str = "ics";

pub const CUSTOM: &str = "custom";
pub const CUSTOM_NAME_KEY: &str = "server.provider.custom";
/// tting 계정 로그인. 연결 목록에 넣지 않고 이름 · 연결 묶음도 두지 않는다.
pub const TTING: &str = "tting";
pub const TTING_NAME_KEY: &str = "server.provider.tting";
pub static TTING_OAUTH: OAuth = OAuth {
    base_scopes: &["mcp:read", "mcp:run"],
    whoami: whoami(&[("whoami", "{}")]),
    ..STANDARD
};

const READ_WRITE: &[CapScopes] = &[(Cap::Read, &[]), (Cap::Write, &[])];
pub static CUSTOM_CAPS: &[CapScopes] = READ_WRITE;
const CAL_READ_WRITE: &[CapScopes] = &[(Cap::CalRead, &[]), (Cap::CalWrite, &[])];

const fn api_key(endpoints: &'static [Endpoint], steps: &'static [Step]) -> Setup {
    Setup {
        id: API_KEY,
        auth: Auth::ApiKey,
        endpoints,
        steps,
        blocked: &[],
    }
}

const fn app_password(endpoints: &'static [Endpoint], steps: &'static [Step]) -> Setup {
    Setup {
        id: APP_PASSWORD,
        auth: Auth::AppPassword,
        endpoints,
        steps,
        blocked: &[],
    }
}

const fn oauth(
    auth: &'static OAuth,
    endpoints: &'static [Endpoint],
    steps: &'static [Step],
) -> Setup {
    Setup {
        id: OAUTH,
        auth: Auth::OAuth(auth),
        endpoints,
        steps,
        blocked: &[],
    }
}

/// 캘린더 주소 구독. 읽기만 한다.
const fn secret_url(steps: &'static [Step]) -> Setup {
    Setup {
        id: SECRET_URL,
        auth: Auth::SecretUrl,
        endpoints: &[Endpoint {
            source: Some(ICS),
            transport: Transport::Ics,
            caps: &[(Cap::CalRead, &[])],
        }],
        steps,
        blocked: &[Blocked {
            cap: Cap::CalWrite,
            reason_key: "settings.connections.blocked.ics_read_only",
        }],
    }
}

impl Setup {
    const fn blocked(self, blocked: &'static [Blocked]) -> Self {
        Self { blocked, ..self }
    }
}

const fn imap(server: Option<&'static str>) -> Endpoint {
    Endpoint {
        source: Some("imap"),
        transport: Transport::Imap { server },
        caps: &[(Cap::MailRead, &[])],
    }
}

const fn smtp(server: Option<&'static str>) -> Endpoint {
    Endpoint {
        source: Some(SMTP),
        transport: Transport::Smtp { server },
        caps: &[(Cap::MailSend, &[])],
    }
}

const fn caldav(server: Option<&'static str>) -> Endpoint {
    Endpoint {
        source: Some("caldav"),
        transport: Transport::CalDav { server },
        caps: CAL_READ_WRITE,
    }
}

static NOTION: OAuth = OAuth {
    whoami: whoami(&[("notion-get-self", "{}"), ("get-self", "{}")]),
    ..STANDARD
};
static LINEAR: OAuth = OAuth {
    whoami: Whoami::Tools {
        tools: &[("whoami", "{}"), ("get_user", r#"{"query":"me"}"#)],
        workspace: Some("get_workspace"),
    },
    ..STANDARD
};
static ATLASSIAN: OAuth = OAuth {
    whoami: whoami(&[("atlassianUserInfo", "{}")]),
    ..STANDARD
};
static TRELLO: OAuth = OAuth {
    whoami: whoami(&[("trelloReadMember", r#"{"action":"get_me"}"#)]),
    ..STANDARD
};
/// GitHub OAuth App 을 등록하면 그 공개 클라이언트 ID 를 넣는다. 그 전에는 device flow 도 꺼진다.
static GITHUB: OAuth = OAuth {
    device_flow: Some(DeviceFlow {
        device_authorization_endpoint: "https://github.com/login/device/code",
        token_endpoint: "https://github.com/login/oauth/access_token",
    }),
    whoami: whoami(&[("get_me", "{}")]),
    ..STANDARD
};
static SLACK: OAuth = OAuth {
    tting_shared: true,
    whoami: whoami(&[("slack_read_user_profile", "{}")]),
    ..STANDARD
};
/// Google 인가 서버는 DCR · CIMD 가 없어 내 앱으로 붙는다. 갱신 토큰은 `access_type=offline` 일 때만 준다.
/// <https://developers.google.com/identity/protocols/oauth2/native-app>
static GOOGLE: OAuth = OAuth {
    base_scopes: &["openid", "email"],
    params: &[("access_type", "offline"), ("prompt", "consent")],
    resource: false,
    whoami: Whoami::UserInfo("https://openidconnect.googleapis.com/v1/userinfo"),
    ..STANDARD
};
/// Microsoft 는 원격 MCP · DCR 이 없어 Graph 를 내 앱(Entra 공용 클라이언트)으로 쓴다. v2.0 끝점은 `resource` 를 받지 않는다.
/// <https://learn.microsoft.com/entra/identity-platform/v2-oauth2-auth-code-flow>
static MICROSOFT: OAuth = OAuth {
    base_scopes: &["openid", "email", "profile", "offline_access", "User.Read"],
    resource: false,
    whoami: Whoami::UserInfo("https://graph.microsoft.com/oidc/userinfo"),
    server: Some(FixedAuth {
        issuer: "https://login.microsoftonline.com/common/v2.0",
        authorization_endpoint: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token_endpoint: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    }),
    ..STANDARD
};

pub const GRAPH_URL: &str = "https://graph.microsoft.com/v1.0";

pub static PROVIDERS: [Provider; 13] = [
    Provider {
        id: "notion",
        name_key: "server.provider.notion",
        setups: &[
            oauth(
                &NOTION,
                &[Endpoint {
                    source: Some("notion"),
                    transport: Transport::Mcp {
                        url: "https://mcp.notion.com/mcp",
                    },
                    caps: READ_WRITE,
                }],
                &[],
            ),
            api_key(
                &[Endpoint {
                    source: Some("notion"),
                    transport: Transport::Rest {
                        url: "https://api.notion.com/v1",
                    },
                    caps: READ_WRITE,
                }],
                &[step(
                    "settings.connections.step.notion_key",
                    Some("https://www.notion.so/profile/integrations"),
                )],
            ),
        ],
    },
    Provider {
        id: "linear",
        name_key: "server.provider.linear",
        setups: &[
            oauth(
                &LINEAR,
                &[Endpoint {
                    source: Some("linear"),
                    transport: Transport::Mcp {
                        url: "https://mcp.linear.app/mcp",
                    },
                    caps: &[(Cap::Read, &["read"]), (Cap::Write, &["write"])],
                }],
                &[],
            ),
            api_key(
                &[Endpoint {
                    source: Some("linear"),
                    transport: Transport::Rest {
                        url: "https://api.linear.app/graphql",
                    },
                    caps: READ_WRITE,
                }],
                &[step(
                    "settings.connections.step.linear_key",
                    Some("https://linear.app/settings/account/security"),
                )],
            ),
        ],
    },
    Provider {
        id: "atlassian",
        name_key: "server.provider.atlassian",
        setups: &[oauth(
            &ATLASSIAN,
            &[Endpoint {
                source: Some("jira"),
                transport: Transport::Mcp {
                    url: "https://mcp.atlassian.com/v2/mcp",
                },
                caps: &[
                    (
                        Cap::Read,
                        &[
                            "read:me",
                            "read:account",
                            "offline_access",
                            "read:jira:agent-interface",
                            "search:jira:agent-interface",
                            "read:confluence:agent-interface",
                            "search:confluence:agent-interface",
                        ],
                    ),
                    (
                        Cap::Write,
                        &[
                            "write:jira:agent-interface",
                            "write:confluence:agent-interface",
                        ],
                    ),
                ],
            }],
            &[],
        )],
    },
    Provider {
        id: "github",
        name_key: "server.provider.github",
        setups: &[
            oauth(
                &GITHUB,
                &[Endpoint {
                    source: Some("github"),
                    transport: Transport::Mcp {
                        url: "https://api.githubcopilot.com/mcp/",
                    },
                    caps: &[(Cap::Read, &["read:user", "repo"]), (Cap::Write, &[])],
                }],
                &[step(
                    "settings.connections.step.github_app",
                    Some("https://github.com/settings/developers"),
                )],
            ),
            api_key(
                &[Endpoint {
                    source: Some("github"),
                    transport: Transport::Rest {
                        url: "https://api.github.com",
                    },
                    caps: READ_WRITE,
                }],
                &[step(
                    "settings.connections.step.github_key",
                    Some("https://github.com/settings/personal-access-tokens"),
                )],
            ),
        ],
    },
    Provider {
        id: "slack",
        name_key: "server.provider.slack",
        setups: &[
            oauth(
                &SLACK,
                &[Endpoint {
                    source: Some("slack"),
                    transport: Transport::Mcp {
                        url: "https://mcp.slack.com/mcp",
                    },
                    caps: READ_WRITE,
                }],
                &[step(
                    "settings.connections.step.slack_app",
                    Some("https://api.slack.com/apps"),
                )],
            ),
            api_key(
                &[Endpoint {
                    source: Some("slack"),
                    transport: Transport::Rest {
                        url: "https://slack.com/api",
                    },
                    caps: READ_WRITE,
                }],
                &[step(
                    "settings.connections.step.slack_key",
                    Some("https://api.slack.com/apps"),
                )],
            ),
        ],
    },
    Provider {
        id: "trello",
        name_key: "server.provider.trello",
        setups: &[oauth(
            &TRELLO,
            &[Endpoint {
                source: Some("trello"),
                transport: Transport::Mcp {
                    url: "https://mcp.trello.com/v1",
                },
                caps: &[
                    (
                        Cap::Read,
                        &[
                            "read:me",
                            "read:account",
                            "offline_access",
                            "read:board:trello",
                            "read:organization:trello",
                            "read:member:trello",
                        ],
                    ),
                    (Cap::Write, &["write:board:trello"]),
                ],
            }],
            &[],
        )],
    },
    // Figma 의 원격 MCP 는 허용 목록에 든 앱만 등록을 받는다. 개인 토큰으로 REST 를 쓴다.
    Provider {
        id: "figma",
        name_key: "server.provider.figma",
        setups: &[api_key(
            &[Endpoint {
                source: Some("figma"),
                transport: Transport::Rest {
                    url: "https://api.figma.com/v1",
                },
                caps: &[(Cap::Read, &[])],
            }],
            &[step(
                "settings.connections.step.figma_key",
                Some("https://www.figma.com/settings"),
            )],
        )],
    },
    Provider {
        id: "google",
        name_key: "server.provider.google",
        setups: &[
            oauth(
                &GOOGLE,
                &[
                    Endpoint {
                        source: Some("gcal"),
                        transport: Transport::Mcp {
                            url: "https://calendarmcp.googleapis.com/mcp/v1",
                        },
                        caps: &[
                            (
                                Cap::CalRead,
                                &["https://www.googleapis.com/auth/calendar.readonly"],
                            ),
                            (
                                Cap::CalWrite,
                                &["https://www.googleapis.com/auth/calendar.events"],
                            ),
                        ],
                    },
                    Endpoint {
                        source: Some("gmail"),
                        transport: Transport::Mcp {
                            url: "https://gmailmcp.googleapis.com/mcp/v1",
                        },
                        caps: &[
                            (
                                Cap::MailRead,
                                &["https://www.googleapis.com/auth/gmail.readonly"],
                            ),
                            (
                                Cap::MailSend,
                                &["https://www.googleapis.com/auth/gmail.compose"],
                            ),
                        ],
                    },
                ],
                &[
                    step(
                        "settings.connections.step.google_apis",
                        Some(
                            "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp&clientType=desktop&isAgent=true",
                        ),
                    ),
                    step("settings.connections.step.google_client", None),
                ],
            ),
            app_password(
                &[
                    imap(Some("imap.gmail.com:993")),
                    smtp(Some("smtp.gmail.com:465")),
                ],
                &[
                    step("settings.connections.step.google_2sv", None),
                    step(
                        "settings.connections.step.google_app_password",
                        Some("https://myaccount.google.com/apppasswords"),
                    ),
                ],
            )
            .blocked(&[Blocked {
                cap: Cap::CalRead,
                reason_key: "settings.connections.blocked.google_calendar",
            }]),
            secret_url(&[step(
                "settings.connections.step.google_ics",
                Some("https://calendar.google.com/calendar/u/0/r/settings"),
            )]),
        ],
    },
    Provider {
        id: "microsoft",
        name_key: "server.provider.microsoft",
        setups: &[oauth(
            &MICROSOFT,
            &[
                Endpoint {
                    source: Some("outlook_calendar"),
                    transport: Transport::Rest { url: GRAPH_URL },
                    caps: &[
                        (Cap::CalRead, &["Calendars.Read"]),
                        (Cap::CalWrite, &["Calendars.ReadWrite"]),
                    ],
                },
                Endpoint {
                    source: Some("outlook"),
                    transport: Transport::Rest { url: GRAPH_URL },
                    caps: &[
                        (Cap::MailRead, &["Mail.Read"]),
                        (Cap::MailSend, &["Mail.Send"]),
                    ],
                },
            ],
            &[
                step(
                    "settings.connections.step.microsoft_app",
                    Some(
                        "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade",
                    ),
                ),
                step("settings.connections.step.microsoft_redirect", None),
                step("settings.connections.step.microsoft_public", None),
            ],
        )
        .blocked(&[Blocked {
            cap: Cap::MailRead,
            reason_key: "settings.connections.blocked.microsoft_mail",
        }]),
        secret_url(&[step(
            "settings.connections.step.microsoft_ics",
            Some("https://outlook.live.com/calendar/0/options/calendar/SharedCalendars"),
        )])],
    },
    Provider {
        id: "naver",
        name_key: "server.provider.naver",
        setups: &[app_password(
            &[
                imap(Some("imap.naver.com:993")),
                smtp(Some("smtp.naver.com:465")),
                caldav(Some("https://caldav.calendar.naver.com")),
            ],
            &[
                step(
                    "settings.connections.step.naver_imap",
                    Some("https://mail.naver.com/"),
                ),
                step(
                    "settings.connections.step.naver_app_password",
                    Some("https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity"),
                ),
            ],
        )],
    },
    Provider {
        id: "caldav",
        name_key: "server.provider.caldav",
        setups: &[app_password(&[caldav(None)], &[])],
    },
    Provider {
        id: "ics",
        name_key: "server.provider.ics",
        setups: &[secret_url(&[])],
    },
    Provider {
        id: "imap",
        name_key: "server.provider.imap",
        setups: &[app_password(&[imap(None), smtp(None)], &[])],
    },
];

pub fn provider(id: &str) -> AppResult<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id).ok_or_else(|| {
        AppError::invalid(format!("unknown provider: {id}")).keyed(
            "server.error.unknown_provider",
            "provider",
            id,
        )
    })
}

/// 연결의 끝점 가운데 이 소스의 것.
pub fn endpoint(provider: &str, setup: &str, source: &str) -> Option<&'static Endpoint> {
    PROVIDERS
        .iter()
        .find(|p| p.id == provider)?
        .setups
        .iter()
        .find(|s| s.id == setup)?
        .endpoints
        .iter()
        .find(|e| e.source == Some(source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        assert_eq!(provider("nope").unwrap_err().code(), "invalid");
        for p in &PROVIDERS {
            let mut ids: Vec<_> = p.setups.iter().map(|s| s.id).collect();
            assert!(!ids.is_empty(), "{}", p.id);
            ids.dedup();
            assert_eq!(ids.len(), p.setups.len(), "{}: 붙는 길 id 가 겹친다", p.id);
            for s in p.setups {
                let mut sources: Vec<_> = s.endpoints.iter().map(|e| e.source).collect();
                sources.sort();
                sources.dedup();
                assert_eq!(sources.len(), s.endpoints.len(), "{} {}", p.id, s.id);
                for e in s.endpoints {
                    assert!(
                        e.transport
                            .mcp_url()
                            .is_none_or(|u| u.starts_with("https://"))
                    );
                    assert!(!e.caps.is_empty());
                }
                for url in s.steps.iter().filter_map(|s| s.url) {
                    assert!(url.starts_with("https://"), "{url}");
                }
            }
        }
        assert_eq!(
            serde_json::to_value(Method::MyApp).unwrap(),
            serde_json::json!("my_app")
        );
    }

    #[test]
    fn endpoints_by_source() {
        let cal = endpoint("google", OAUTH, "gcal").unwrap();
        assert_eq!(
            scopes(cal.caps, true),
            ["https://www.googleapis.com/auth/calendar.events"]
        );
        assert!(endpoint("google", APP_PASSWORD, "gcal").is_none());
        assert!(provider("imap").unwrap().setup(None).unwrap().asks_server());
        assert!(provider("naver").unwrap().setup(Some(OAUTH)).is_err());
    }
}
