//! 제공자 카탈로그: 제공자 → 붙는 길([`Setup`]) → 끝점([`Endpoint`]).
//! 무엇으로 말하나([`Transport`])와 열쇠를 어떻게 받나([`Auth`])를 따로 적는다.

use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chats::App;

use crate::{figma, linear, slack};

/// 열쇠를 얻은 방식. `ApiKey` 와 Slack 이 아닌 `MyApp` 은 앞선 버전에서 만든 연결에만 있다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Cimd,
    Dcr,
    Gh,
    AppPassword,
    SecretUrl,
    LocalApp,
    MyApp,
    PersonalToken,
    ApiKey,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Cimd => "cimd",
            Method::Dcr => "dcr",
            Method::Gh => "gh",
            Method::AppPassword => "app_password",
            Method::SecretUrl => "secret_url",
            Method::LocalApp => "local_app",
            Method::MyApp => "my_app",
            Method::PersonalToken => "personal_token",
            Method::ApiKey => "api_key",
        }
    }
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
    /// 이 컴퓨터에 깔린 앱
    LocalApp,
}

impl Transport {
    /// 설정 `accounts.<계정>.server` 에 들어가는 주소.
    pub fn server(self) -> Option<&'static str> {
        match self {
            Transport::Imap { server }
            | Transport::Smtp { server }
            | Transport::CalDav { server } => server,
            Transport::Mcp { .. }
            | Transport::Rest { .. }
            | Transport::Ics
            | Transport::LocalApp => None,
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

/// Task MCP 로 쓸 수 있는 소스. 읽는 쪽은 collect 의 `work` 다.
pub fn task_source(source: &str) -> bool {
    matches!(
        source,
        "linear"
            | "jira"
            | "github"
            | "notion"
            | "figma"
            | "trello"
            | "slack"
            | "kakaotalk"
            | "teams"
            | "imap"
            | "gmail"
            | "outlook"
    )
}

pub fn scopes(caps: &'static [CapScopes], writes: bool) -> Vec<&'static str> {
    caps.iter()
        .filter(|(c, _)| c.writes() == writes)
        .flat_map(|(_, s)| s.iter().copied())
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct OAuth {
    /// 끝점의 일과 상관없이 늘 청하는 스코프.
    pub base_scopes: &'static [&'static str],
    /// 연결한 사람을 묻는 `(도구, 인자 JSON)`. `tools/list` 에 있는 첫 번째를 쓴다.
    pub whoami: &'static [(&'static str, &'static str)],
    /// 위 결과에 워크스페이스가 없을 때 이름을 읽는 도구.
    pub workspace: Option<&'static str>,
}

const fn whoami(tools: &'static [(&'static str, &'static str)]) -> OAuth {
    OAuth {
        base_scopes: &[],
        whoami: tools,
        workspace: None,
    }
}

pub static CUSTOM_OAUTH: OAuth = whoami(&[
    ("whoami", "{}"),
    ("get_me", "{}"),
    ("get-self", "{}"),
    ("get_user", r#"{"query":"me"}"#),
]);

/// 열쇠를 어떻게 받나. 비밀은 연결마다 하나다.
#[derive(Debug, Clone, Copy)]
pub enum Auth {
    /// MCP 서버의 브라우저 로그인. 앱은 스스로 등록한다(CIMD · DCR).
    Browser(&'static OAuth),
    Gh(&'static OAuth),
    /// 아이디 + (앱) 비밀번호
    AppPassword,
    /// 주소 자체가 비밀
    SecretUrl,
    /// 비밀이 없다. 이 컴퓨터에 깔린 앱의 로그인과 OS 허락으로 읽는다
    LocalApp,
    /// 사용자가 그 서비스에 등록한 앱의 Client ID 로 여는 브라우저 로그인
    OwnApp,
    /// 사용자가 그 서비스에서 만들어 붙여 넣는 토큰. 앱이 갱신할 수 없다
    PersonalToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Tool,
    Mail,
    Calendar,
    Messenger,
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
    pub kind: Kind,
    /// 화면 이름. 없으면 제공자 이름.
    pub name_key: Option<&'static str>,
    pub auth: Auth,
    /// 새로 연결할 수 있는가. 닫힌 길은 앞선 버전에서 만든 연결을 읽는 데만 쓴다.
    pub open: bool,
    pub endpoints: &'static [Endpoint],
    /// 값을 넣기 전에 할 일.
    pub steps: &'static [Step],
    pub blocked: &'static [Blocked],
    /// 이 메일 서비스의 주소 도메인. 앞에 있는 것이 대표다.
    pub domains: &'static [&'static str],
}

impl Setup {
    const fn new(
        id: &'static str,
        kind: Kind,
        auth: Auth,
        endpoints: &'static [Endpoint],
        steps: &'static [Step],
    ) -> Self {
        Self {
            id,
            kind,
            name_key: None,
            auth,
            open: true,
            endpoints,
            steps,
            blocked: &[],
            domains: &[],
        }
    }

    const fn closed(self) -> Self {
        Self {
            open: false,
            ..self
        }
    }

    const fn named(self, key: &'static str) -> Self {
        Self {
            name_key: Some(key),
            ..self
        }
    }

    const fn domains(self, domains: &'static [&'static str]) -> Self {
        Self { domains, ..self }
    }

    pub fn oauth(&self) -> Option<&'static OAuth> {
        match self.auth {
            Auth::Browser(o) | Auth::Gh(o) => Some(o),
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

    /// 미리 채워 둘 (받는 서버, 보내는 서버).
    pub fn mail_servers(&self) -> (Option<&'static str>, Option<&'static str>) {
        let find = |smtp: bool| {
            self.endpoints.iter().find_map(|e| match e.transport {
                Transport::Imap { server } if !smtp => server,
                Transport::Smtp { server } if smtp => server,
                _ => None,
            })
        };
        (find(false), find(true))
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
    pub fn name_key(&self, setup: &Setup) -> &'static str {
        setup.name_key.unwrap_or(self.name_key)
    }

    /// 새로 연결할 길. `None` 이면 기본 길.
    pub fn setup(&self, id: Option<&str>) -> AppResult<&'static Setup> {
        let found = match id {
            Some(id) => self.setups.iter().find(|s| s.id == id),
            None => self.setups.first(),
        };
        match found {
            Some(s) if s.open => Ok(s),
            Some(_) => Err(no_browser_login(self.id)),
            None => {
                Err(
                    AppError::invalid(format!("{}: no setup {}", self.id, id.unwrap_or_default()))
                        .keyed("server.error.login_not_supported", "provider", self.id),
                )
            }
        }
    }
}

/// 서비스가 우리 앱 같은 공개 클라이언트의 브라우저 로그인을 받지 않는다.
pub fn no_browser_login(service: &str) -> AppError {
    AppError::invalid(format!("{service}: no browser sign-in for this app")).keyed(
        "server.error.browser_login_unsupported",
        "service",
        service,
    )
}

pub(crate) fn loopback(u: &url::Url) -> bool {
    matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

/// tting 은 CIMD 의 `client_id` 로 tting-task-manager 의 로그인임을 알아본다. 이 컴퓨터에서 띄운 개발용 서버만 DCR 로도 로그인한다.
pub(crate) fn dcr_allowed(provider: &str, url: &str) -> bool {
    provider != TTING || url::Url::parse(url).is_ok_and(|u| loopback(&u))
}

pub const OAUTH: &str = "oauth";
/// 앞선 버전에서 붙여 넣은 키로 만든 연결의 길.
pub const API_KEY: &str = "api_key";
pub const APP_PASSWORD: &str = "app_password";
/// 메일과 비밀번호를 따로 받는 캘린더의 길.
pub const CALENDAR: &str = "calendar";
pub const SECRET_URL: &str = "secret_url";
pub const LOCAL_APP: &str = "local_app";
pub const OWN_APP: &str = "own_app";
pub const PERSONAL_TOKEN: &str = "personal_token";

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
    base_scopes: &["mcp:read", "mcp:write", "mcp:run"],
    ..whoami(&[("whoami", "{}")])
};

const READ: &[CapScopes] = &[(Cap::Read, &[])];
const READ_WRITE: &[CapScopes] = &[(Cap::Read, &[]), (Cap::Write, &[])];
pub static CUSTOM_CAPS: &[CapScopes] = READ_WRITE;
const CAL_READ_WRITE: &[CapScopes] = &[(Cap::CalRead, &[]), (Cap::CalWrite, &[])];

const fn browser(auth: &'static OAuth, endpoints: &'static [Endpoint]) -> Setup {
    Setup::new(OAUTH, Kind::Tool, Auth::Browser(auth), endpoints, &[])
}

const fn password(kind: Kind, endpoints: &'static [Endpoint], steps: &'static [Step]) -> Setup {
    Setup::new(APP_PASSWORD, kind, Auth::AppPassword, endpoints, steps)
}

/// 캘린더 주소 구독. 읽기만 한다.
const fn calendar_address(steps: &'static [Step]) -> Setup {
    let endpoints = &[Endpoint {
        source: Some(ICS),
        transport: Transport::Ics,
        caps: &[(Cap::CalRead, &[])],
    }];
    Setup {
        blocked: &[Blocked {
            cap: Cap::CalWrite,
            reason_key: "settings.connections.blocked.ics_read_only",
        }],
        ..Setup::new(
            SECRET_URL,
            Kind::Calendar,
            Auth::SecretUrl,
            endpoints,
            steps,
        )
    }
}

const fn mcp(source: &'static str, url: &'static str, caps: &'static [CapScopes]) -> Endpoint {
    Endpoint {
        source: Some(source),
        transport: Transport::Mcp { url },
        caps,
    }
}

/// 이 컴퓨터에 깔린 앱.
const fn local(source: &'static str, caps: &'static [CapScopes]) -> Endpoint {
    Endpoint {
        source: Some(source),
        transport: Transport::LocalApp,
        caps,
    }
}

const fn messenger(endpoints: &'static [Endpoint]) -> Setup {
    Setup::new(LOCAL_APP, Kind::Messenger, Auth::LocalApp, endpoints, &[])
}

const fn graph(source: &'static str, caps: &'static [CapScopes]) -> Endpoint {
    Endpoint {
        source: Some(source),
        transport: Transport::Rest { url: GRAPH_URL },
        caps,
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

const TWO_STEP: Step = step("settings.connections.step.two_step", None);

const fn new_app_password(url: &'static str) -> Step {
    step("settings.connections.step.app_password", Some(url))
}

/// 메일과 캘린더가 같은 화면에서 같은 비밀번호를 만든다.
const NAVER_APP_PASSWORD: Step = step(
    "settings.connections.step.naver_app_password",
    Some(NAVER_SECURITY),
);

const fn with_two_step(url: &'static str) -> Step {
    step(
        "settings.connections.step.app_password_if_two_step",
        Some(url),
    )
}

const fn mail_code(url: &'static str) -> Step {
    step("settings.connections.step.mail_code", Some(url))
}

const fn imap_on(url: &'static str) -> Step {
    step("settings.connections.step.imap_on", Some(url))
}

const fn check_plan(url: &'static str) -> Step {
    step("settings.connections.step.check_plan", Some(url))
}

macro_rules! mail {
    ($id:literal, $domains:expr, $imap:literal, $smtp:literal, $steps:expr) => {
        Provider {
            id: $id,
            name_key: concat!("server.provider.", $id),
            setups: &[
                password(Kind::Mail, &[imap(Some($imap)), smtp(Some($smtp))], $steps)
                    .domains($domains),
            ],
        }
    };
}

const NAVER_SECURITY: &str = "https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity";

pub const GRAPH_URL: &str = "https://graph.microsoft.com/v1.0";

pub static PROVIDERS: &[Provider] = &[
    Provider {
        id: "notion",
        name_key: "server.provider.notion",
        setups: &[browser(
            &whoami(&[("notion-get-self", "{}"), ("get-self", "{}")]),
            &[mcp("notion", "https://mcp.notion.com/mcp", READ_WRITE)],
        )],
    },
    Provider {
        id: "linear",
        name_key: "server.provider.linear",
        setups: &[browser(
            // 새 이름이 목록에 있으면 그것을, 없으면 옛 이름을 부른다 (`linear` 의 표)
            &OAuth {
                workspace: Some(linear::WORKSPACE.old),
                ..whoami(&[
                    (linear::ME.new, linear::ME_ARGS),
                    (linear::ME.old, "{}"),
                    (linear::ME_USER.old, linear::ME_USER_ARGS),
                ])
            },
            &[mcp(
                "linear",
                "https://mcp.linear.app/mcp",
                &[(Cap::Read, &["read"]), (Cap::Write, &["write"])],
            )],
        )],
    },
    Provider {
        id: "atlassian",
        name_key: "server.provider.atlassian",
        setups: &[browser(
            &whoami(&[("atlassianUserInfo", "{}")]),
            &[mcp(
                "jira",
                "https://mcp.atlassian.com/v2/mcp",
                &[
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
            )],
        )],
    },
    Provider {
        id: "trello",
        name_key: "server.provider.trello",
        setups: &[browser(
            &whoami(&[("trelloReadMember", r#"{"action":"get_me"}"#)]),
            &[mcp(
                "trello",
                "https://mcp.trello.com/v1",
                &[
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
            )],
        )],
    },
    Provider {
        id: "github",
        name_key: "server.provider.github",
        setups: &[Setup::new(
            OAUTH,
            Kind::Tool,
            Auth::Gh(&whoami(&[("get_me", "{}")])),
            &[mcp(
                "github",
                "https://api.githubcopilot.com/mcp/",
                &[(Cap::Read, &["read:user", "repo"]), (Cap::Write, &[])],
            )],
            &[],
        )],
    },
    Provider {
        id: slack::PROVIDER,
        name_key: "server.provider.slack",
        setups: &[Setup::new(
            OWN_APP,
            Kind::Messenger,
            Auth::OwnApp,
            &[Endpoint {
                source: Some(slack::PROVIDER),
                transport: Transport::Rest {
                    url: "https://slack.com/api",
                },
                caps: &[(Cap::Read, slack::READ), (Cap::Write, slack::WRITE)],
            }],
            &[],
        )],
    },
    Provider {
        id: figma::PROVIDER,
        name_key: "server.provider.figma",
        setups: &[Setup::new(
            PERSONAL_TOKEN,
            Kind::Tool,
            Auth::PersonalToken,
            &[Endpoint {
                source: Some(figma::PROVIDER),
                transport: Transport::Rest { url: figma::API },
                caps: READ_WRITE,
            }],
            &[],
        )],
    },
    // 등록된 앱만 브라우저 로그인을 받는다(2026-12-17 실측).
    Provider {
        id: "microsoft",
        name_key: "server.provider.microsoft",
        setups: &[browser(
            &whoami(&[]),
            &[
                graph(
                    "outlook_calendar",
                    &[
                        (Cap::CalRead, &["Calendars.Read"]),
                        (Cap::CalWrite, &["Calendars.ReadWrite"]),
                    ],
                ),
                graph(
                    "outlook",
                    &[
                        (Cap::MailRead, &["Mail.Read"]),
                        (Cap::MailSend, &["Mail.Send"]),
                    ],
                ),
            ],
        )
        .closed()],
    },
    Provider {
        id: "google",
        name_key: "server.provider.google",
        setups: &[
            password(
                Kind::Mail,
                &[
                    imap(Some("imap.gmail.com:993")),
                    smtp(Some("smtp.gmail.com:465")),
                ],
                &[
                    TWO_STEP,
                    new_app_password("https://myaccount.google.com/apppasswords"),
                ],
            )
            .named("server.provider.gmail")
            .domains(&["gmail.com", "googlemail.com"]),
            calendar_address(&[
                step(
                    "settings.connections.step.google_ics_open",
                    Some("https://calendar.google.com/calendar/u/0/r/settings"),
                ),
                step("settings.connections.step.google_ics", None),
            ])
            .named("server.provider.google_calendar"),
            browser(
                &whoami(&[]),
                &[
                    mcp(
                        "gcal",
                        "https://calendarmcp.googleapis.com/mcp/v1",
                        &[
                            (
                                Cap::CalRead,
                                &["https://www.googleapis.com/auth/calendar.readonly"],
                            ),
                            (
                                Cap::CalWrite,
                                &["https://www.googleapis.com/auth/calendar.events"],
                            ),
                        ],
                    ),
                    mcp(
                        "gmail",
                        "https://gmailmcp.googleapis.com/mcp/v1",
                        &[
                            (
                                Cap::MailRead,
                                &["https://www.googleapis.com/auth/gmail.readonly"],
                            ),
                            (
                                Cap::MailSend,
                                &["https://www.googleapis.com/auth/gmail.compose"],
                            ),
                        ],
                    ),
                ],
            )
            .closed(),
        ],
    },
    // 서버 · 준비 단계는 서비스의 공식 안내에서, 서버 응답은 2026-12-17 에 직접 확인했다.
    Provider {
        id: "naver",
        name_key: "server.provider.naver",
        setups: &[
            password(
                Kind::Mail,
                &[
                    imap(Some("imap.naver.com:993")),
                    smtp(Some("smtp.naver.com:465")),
                ],
                &[
                    imap_on("https://mail.naver.com/"),
                    TWO_STEP,
                    NAVER_APP_PASSWORD,
                ],
            )
            .named("server.provider.naver_email")
            .domains(&["naver.com"]),
            Setup {
                id: CALENDAR,
                ..password(
                    Kind::Calendar,
                    &[caldav(Some("https://caldav.calendar.naver.com"))],
                    &[TWO_STEP, NAVER_APP_PASSWORD],
                )
            }
            .named("server.provider.naver_calendar"),
        ],
    },
    mail!(
        "icloud",
        &["icloud.com", "me.com", "mac.com"],
        "imap.mail.me.com:993",
        "smtp.mail.me.com:587",
        &[TWO_STEP, new_app_password("https://account.apple.com")]
    ),
    mail!(
        "yahoo",
        &[
            "yahoo.com",
            "ymail.com",
            "rocketmail.com",
            "yahoo.fr",
            "yahoo.es",
            "yahoo.com.br",
            "yahoo.co.uk",
            "yahoo.com.mx",
            "yahoo.com.ar",
            "yahoo.ca",
        ],
        "imap.mail.yahoo.com:993",
        "smtp.mail.yahoo.com:465",
        &[new_app_password("https://login.yahoo.com/account/security")]
    ),
    mail!(
        "daum",
        &["daum.net", "hanmail.net"],
        "imap.daum.net:993",
        "smtp.daum.net:465",
        &[
            imap_on("https://mail.daum.net/"),
            TWO_STEP,
            new_app_password("https://member.daum.net/my"),
        ]
    ),
    mail!(
        "kakao",
        &["kakao.com"],
        "imap.kakao.com:993",
        "smtp.kakao.com:465",
        &[
            imap_on("https://mail.kakao.com/setting/POP3IMAP"),
            TWO_STEP,
            new_app_password(
                "https://accounts.kakao.com/weblogin/account/security/two_step_verification/app_password",
            ),
        ]
    ),
    mail!(
        "nate",
        &[
            "nate.com",
            "netsgo.com",
            "empas.com",
            "hanafos.com",
            "lycos.co.kr",
        ],
        "imap.nate.com:993",
        "smtp.mail.nate.com:465",
        &[]
    ),
    mail!(
        "worksmobile",
        &[],
        "imap.worksmobile.com:993",
        "smtp.worksmobile.com:465",
        &[
            imap_on("https://mail.worksmobile.com/"),
            new_app_password(
                "https://help.worksmobile.com/ko/use-guides/settings/security/3rd-party-app-password/",
            ),
        ]
    ),
    mail!(
        "yahoo_japan",
        &["yahoo.co.jp", "ymail.ne.jp"],
        "imap.mail.yahoo.co.jp:993",
        "smtp.mail.yahoo.co.jp:465",
        &[
            imap_on("https://mail.yahoo.co.jp/?action=options&page=moption-mailer"),
            step(
                "settings.connections.step.change_password",
                Some("https://whatsnewmail.yahoo.co.jp/yahoo/20261006a.html"),
            ),
        ]
    ),
    mail!(
        "qq",
        &["qq.com", "foxmail.com", "vip.qq.com"],
        "imap.qq.com:993",
        "smtp.qq.com:465",
        &[mail_code("https://wx.mail.qq.com")]
    ),
    mail!(
        "netease163",
        &["163.com"],
        "imap.163.com:993",
        "smtp.163.com:465",
        &[mail_code("https://email.163.com")]
    ),
    mail!(
        "aol",
        &["aol.com", "aim.com"],
        "imap.aol.com:993",
        "smtp.aol.com:465",
        &[with_two_step("https://login.aol.com/account/security")]
    ),
    mail!(
        "fastmail",
        &["fastmail.com", "fastmail.fm"],
        "imap.fastmail.com:993",
        "smtp.fastmail.com:465",
        &[
            check_plan("https://www.fastmail.com/help/articles/1500000278342"),
            new_app_password("https://app.fastmail.com/settings/security"),
        ]
    ),
    mail!(
        "zoho",
        &["zohomail.com", "zoho.com"],
        "imap.zoho.com:993",
        "smtp.zoho.com:465",
        &[
            check_plan("https://www.zoho.com/mail/help/imap-access.html"),
            imap_on("https://mail.zoho.com/"),
            with_two_step("https://accounts.zoho.com/home#security/app_password"),
        ]
    ),
    mail!(
        "gmx",
        &["gmx.com", "gmx.us", "gmx.co.uk"],
        "imap.gmx.com:993",
        "mail.gmx.com:465",
        &[
            imap_on("https://www.gmx.com"),
            with_two_step(
                "https://support.gmx.com/security/2fa/application-specific-passwords.html",
            ),
        ]
    ),
    mail!(
        "gmx_net",
        &["gmx.net", "gmx.de", "gmx.at", "gmx.ch"],
        "imap.gmx.net:993",
        "mail.gmx.net:465",
        &[
            imap_on("https://www.gmx.net"),
            with_two_step(
                "https://hilfe.gmx.net/sicherheit/2fa/anwendungsspezifisches-passwort.html",
            ),
        ]
    ),
    mail!(
        "webde",
        &["web.de"],
        "imap.web.de:993",
        "smtp.web.de:465",
        &[
            imap_on("https://web.de"),
            with_two_step(
                "https://hilfe.web.de/sicherheit/2fa/anwendungsspezifisches-passwort.html",
            ),
        ]
    ),
    mail!(
        "orange",
        &["orange.fr", "wanadoo.fr"],
        "imap.orange.fr:993",
        "smtp.orange.fr:465",
        &[imap_on(
            "https://espace-client.orange.fr/compte/securite#logiciels"
        )]
    ),
    mail!(
        "free",
        &["free.fr"],
        "imap.free.fr:993",
        "smtp.free.fr:465",
        &[]
    ),
    mail!(
        "laposte",
        &["laposte.net"],
        "imap.laposte.net:993",
        "smtp.laposte.net:465",
        &[]
    ),
    mail!(
        "yandex",
        &["yandex.com", "yandex.ru", "ya.ru", "yandex.by", "yandex.kz"],
        "imap.yandex.com:993",
        "smtp.yandex.com:465",
        &[
            imap_on("https://mail.yandex.com/"),
            new_app_password("https://id.yandex.com/security/app-passwords"),
        ]
    ),
    Provider {
        id: "imap",
        name_key: "server.provider.imap",
        setups: &[password(Kind::Mail, &[imap(None), smtp(None)], &[])],
    },
    Provider {
        id: "caldav",
        name_key: "server.provider.caldav",
        setups: &[password(Kind::Calendar, &[caldav(None)], &[])],
    },
    Provider {
        id: "ics",
        name_key: "server.provider.ics",
        setups: &[calendar_address(&[step(
            "settings.connections.step.microsoft_ics",
            Some("https://outlook.live.com/calendar/0/options/calendar/SharedCalendars"),
        )])],
    },
    Provider {
        id: tting_task_manager_kakaotalk::SOURCE,
        name_key: "server.provider.kakaotalk",
        setups: &[messenger(&[local(
            tting_task_manager_kakaotalk::SOURCE,
            READ_WRITE,
        )])],
    },
    Provider {
        id: tting_task_manager_teams::SOURCE,
        name_key: "server.provider.teams",
        setups: &[messenger(&[local(
            tting_task_manager_teams::SOURCE,
            READ_WRITE,
        )])],
    },
    Provider {
        id: App::Line.source(),
        name_key: "server.provider.line",
        setups: &[messenger(&[local(App::Line.source(), READ)])],
    },
    Provider {
        id: App::Whatsapp.source(),
        name_key: "server.provider.whatsapp",
        setups: &[messenger(&[local(App::Whatsapp.source(), READ)])],
    },
    Provider {
        id: App::AppleMessages.source(),
        name_key: "server.provider.apple_messages",
        setups: &[messenger(&[local(App::AppleMessages.source(), READ)])],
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

/// 이 소스의 끝점. 제공자가 그 길을 더는 열지 않아도 소스가 할 수 있는 일은 같다.
pub fn endpoint(provider: &str, source: &str) -> Option<&'static Endpoint> {
    let of = |own: bool| {
        PROVIDERS
            .iter()
            .filter(move |p| !own || p.id == provider)
            .flat_map(|p| p.setups)
            .flat_map(|s| s.endpoints)
            .find(|e| e.source == Some(source))
    };
    of(true).or_else(|| of(false))
}

pub fn mail_domains(provider: &str) -> &'static [&'static str] {
    PROVIDERS
        .iter()
        .filter(|p| p.id == provider)
        .flat_map(|p| p.setups)
        .find(|s| !s.domains.is_empty())
        .map_or(&[], |s| s.domains)
}

/// 차례로 로그인해 볼 아이디. 서비스마다, iCloud 는 IMAP · SMTP 마다 주소 전체나 앞부분만 받는다.
pub fn login_ids(provider: &str, username: &str) -> Vec<String> {
    let domains = mail_domains(provider);
    let other = match username.split_once('@') {
        Some((id, d)) if domains.contains(&d.to_ascii_lowercase().as_str()) => Some(id.to_string()),
        Some(_) => None,
        None => domains.first().map(|d| format!("{username}@{d}")),
    };
    [username.to_string()].into_iter().chain(other).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        assert_eq!(provider("nope").unwrap_err().code(), "invalid");
        for p in PROVIDERS {
            let mut ids: Vec<_> = p.setups.iter().map(|s| s.id).collect();
            assert!(!ids.is_empty(), "{}", p.id);
            ids.sort();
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
    }

    /// 네이버의 두 길만 네이버 화면을 짚는 문구로 끝나고, 다른 서비스는 공용 문구를 쓴다.
    #[test]
    fn only_naver_says_where_its_app_password_is_made() {
        const NAVER: &str = "settings.connections.step.naver_app_password";
        const SHARED: &str = "settings.connections.step.app_password";
        for p in PROVIDERS {
            for s in p.setups {
                let keys: Vec<_> = s.steps.iter().map(|s| s.text_key).collect();
                if p.id == "naver" {
                    let last = s.steps.last().unwrap();
                    assert_eq!((last.text_key, last.url), (NAVER, Some(NAVER_SECURITY)));
                    assert!(!keys.contains(&SHARED), "{}", s.id);
                    assert!(keys.contains(&TWO_STEP.text_key), "{}", s.id);
                } else {
                    assert!(!keys.contains(&NAVER), "{} {}", p.id, s.id);
                }
            }
        }
        let google = provider("google").unwrap().setup(None).unwrap();
        assert_eq!(google.steps.last().unwrap().text_key, SHARED);
    }

    #[test]
    fn only_browser_login_passwords_and_calendar_addresses() {
        let open = |id: &str| provider(id).unwrap().setup(Some(OAUTH));
        for id in ["notion", "linear", "atlassian", "trello"] {
            assert!(matches!(open(id).unwrap().auth, Auth::Browser(_)), "{id}");
            assert!(provider(id).unwrap().setup(Some(API_KEY)).is_err(), "{id}");
        }
        assert!(matches!(open("github").unwrap().auth, Auth::Gh(_)));
        let slack = provider("slack").unwrap().setup(None).unwrap();
        assert!(matches!(slack.auth, Auth::OwnApp));
        let figma = provider("figma").unwrap();
        assert!(matches!(
            figma.setup(None).unwrap().auth,
            Auth::PersonalToken
        ));
        assert!(figma.setup(Some(OAUTH)).is_err());
        for id in ["microsoft", "google"] {
            assert_eq!(
                open(id).unwrap_err().key(),
                Some("server.error.browser_login_unsupported"),
                "{id}"
            );
        }
    }

    #[test]
    fn known_mail_services_come_filled_in() {
        let mut seen = std::collections::BTreeSet::new();
        let mail = PROVIDERS
            .iter()
            .flat_map(|p| p.setups.iter().map(move |s| (p.id, s)))
            .filter(|(_, s)| s.kind == Kind::Mail);
        for (id, s) in mail {
            let (read, send) = s.mail_servers();
            if id == "imap" {
                assert!(s.asks_server() && s.asks_send_server() && s.domains.is_empty());
                continue;
            }
            assert!(!s.asks_server() && !s.asks_send_server(), "{id}");
            assert!(
                tting_task_manager_mail::server(read.unwrap())
                    .is_ok_and(|s| s.tls && s.port == 993),
                "{id}"
            );
            assert!(
                tting_task_manager_mail::smtp::server(send.unwrap())
                    .is_ok_and(|s| s.tls && matches!(s.port, 465 | 587)),
                "{id}"
            );
            for d in s.domains {
                assert!(seen.insert(*d), "{d}: 두 서비스에 있다");
            }
        }
        assert!(seen.len() > 30 && mail_domains("notion").is_empty());
        assert_eq!(login_ids("naver", "jin"), ["jin", "jin@naver.com"]);
        assert_eq!(login_ids("icloud", "jin@Me.com"), ["jin@Me.com", "jin"]);
        assert_eq!(login_ids("google", "jin@acme.com"), ["jin@acme.com"]);
        assert_eq!(login_ids("imap", "jin"), ["jin"]);
    }

    #[test]
    fn endpoints_by_source() {
        let cal = endpoint("google", "gcal").unwrap();
        assert_eq!(
            scopes(cal.caps, true),
            ["https://www.googleapis.com/auth/calendar.events"]
        );
        let closed = endpoint("microsoft", ICS).unwrap();
        assert_eq!(
            closed.caps[0].0,
            Cap::CalRead,
            "닫힌 길의 연결도 소스대로 읽는다"
        );
        assert!(endpoint("custom", "nope").is_none());
        assert!(provider("imap").unwrap().setup(None).unwrap().asks_server());
        assert!(provider("naver").unwrap().setup(Some(OAUTH)).is_err());
    }
}
