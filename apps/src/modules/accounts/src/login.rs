//! OAuth 와 따로 붙는 길: 아이디 · 비밀번호, API 키, 캘린더 주소. 저장 전에 그 값으로 끝점마다 접속해 사람을 확인한다.
//! 비밀은 연결에 하나만 두고 그 연결의 계정(메일 · 캘린더)이 같이 쓴다.

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult, hash::sha256_hex};
use tting_os_feed::Feeds;
use tting_os_mcp::{Body, Http};
use tting_os_secrets::SecretString;

use crate::flow::Env;
use crate::names;
use crate::providers::{Auth, Endpoint, Method, Provider, SMTP, Setup, Transport};
use crate::store::{self, AccountEntry, Identity, Owner, Save};

const GITHUB_USER: &str = "https://api.github.com/user";
const LINEAR_GRAPHQL: &str = "https://api.linear.app/graphql";
const NOTION_ME: &str = "https://api.notion.com/v1/users/me";
const NOTION_VERSION: &str = "2022-06-28";
const FIGMA_ME: &str = "https://api.figma.com/v1/me";
const SLACK_AUTH_TEST: &str = "https://slack.com/api/auth.test";
const CALDAV_PRINCIPAL: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
const LINEAR_VIEWER: &str = "{ viewer { id name email } organization { id name } }";
const SECRET_MAX: usize = 4096;
const FIELD_MAX: usize = 300;

#[derive(Debug, Default)]
pub struct LoginArgs {
    pub username: Option<String>,
    pub secret: String,
    pub server: Option<String>,
    /// 보내는 서버. 비우면 보내기 계정을 만들지 않는다.
    pub send_server: Option<String>,
    pub vault: Option<String>,
    /// 비밀을 바꿀 연결의 키.
    pub connection: Option<String>,
    pub name: Option<String>,
    pub note: Option<String>,
}

/// 확인에 쓰는 값. 비밀번호 · 키는 `SecretString` 으로만 들고 다닌다.
struct Credential {
    username: Option<String>,
    secret: SecretString,
    server: Option<String>,
    send_server: Option<String>,
}

impl Credential {
    /// 이 끝점의 주소. 정해진 것이 먼저다.
    fn server(&self, t: Transport) -> Option<&str> {
        let typed = match t {
            Transport::Smtp { .. } => &self.send_server,
            _ => &self.server,
        };
        t.server().or(typed.as_deref())
    }
}

#[derive(Debug)]
pub struct Saved {
    pub connection: String,
    pub accounts: Vec<String>,
    pub identity: Identity,
    pub sources: Vec<&'static str>,
}

fn invalid(key: &'static str, provider: &str) -> AppError {
    AppError::invalid(format!("{key}: {provider}")).keyed(key, "provider", provider)
}

fn field(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 비밀이 들어갈 자리와 설정에 남길 방식. OAuth 로 붙는 길이면 없다.
fn slot(setup: &Setup) -> Option<(&'static str, Method)> {
    match setup.auth {
        Auth::ApiKey => Some((store::TOKEN, Method::ApiKey)),
        Auth::AppPassword => Some((store::PASSWORD, Method::AppPassword)),
        Auth::SecretUrl => Some((store::URL, Method::SecretUrl)),
        Auth::OAuth(_) => None,
    }
}

pub async fn save(env: &Env, p: &Provider, setup: &Setup, a: LoginArgs) -> AppResult<Saved> {
    let (kind, method) =
        slot(setup).ok_or_else(|| invalid("server.error.login_not_supported", p.id))?;
    let secret = a.secret.trim();
    if secret.is_empty() || secret.len() > SECRET_MAX {
        return Err(invalid("server.error.login_secret_required", p.id));
    }
    let old = match &a.connection {
        Some(key) => {
            let c = store::require_connection(&env.cfg, key)?;
            if c.provider != p.id || c.setup.as_deref() != Some(setup.id) {
                return Err(AppError::invalid(format!(
                    "{key}: not a {} {}",
                    p.id, setup.id
                )));
            }
            Some((key, c))
        }
        None => None,
    };
    let old_server = |sends: bool| {
        let (key, _) = old?;
        env.cfg
            .accounts_of(key)
            .iter()
            .map(|n| &env.cfg.accounts[*n])
            .filter(|a| (a.source == SMTP) == sends)
            .find_map(|a| store::extra(a, "server"))
    };
    let username =
        field(a.username.as_deref()).or_else(|| old.and_then(|(_, c)| c.username.clone()));
    let password = method == Method::AppPassword;
    if password && username.as_deref().is_none_or(|u| u.len() > FIELD_MAX) {
        return Err(invalid("server.error.login_username_required", p.id));
    }
    let server = match field(a.server.as_deref()) {
        Some(s) if !setup.asks_server() => {
            return Err(AppError::invalid(format!("{}: server is fixed: {s}", p.id)));
        }
        Some(s) => Some(check_server(&s)?),
        None if setup.asks_server() => old_server(false),
        None => None,
    };
    let send_server = match field(a.send_server.as_deref()).filter(|_| setup.asks_send_server()) {
        Some(s) => {
            tting_os_mail::smtp::server(&s).map_err(|_| bad_server(&s))?;
            Some(s)
        }
        None if setup.asks_send_server() => old_server(true),
        None => None,
    };
    let except = a.connection.as_deref();
    let name = match field(a.name.as_deref()) {
        Some(n) => Some(names::check(&env.cfg, &n, except)?),
        None => None,
    };
    let note = names::check_note(a.note.as_deref().unwrap_or_default())?;
    let vault = match field(a.vault.as_deref()) {
        Some(v) if !env.cfg.vaults.contains_key(&v) => {
            return Err(AppError::invalid(format!("vault {v}")).keyed(
                "server.error.vault_not_found",
                "name",
                v.as_str(),
            ));
        }
        Some(v) => Some(v),
        None => env.cfg.default_vault().map(str::to_string),
    };
    let cred = Credential {
        username: username.filter(|_| password),
        secret: SecretString::new(secret),
        server,
        send_server,
    };
    let endpoints: Vec<&Endpoint> = setup
        .endpoints
        .iter()
        .filter(|e| {
            !matches!(e.transport, Transport::Smtp { .. }) || cred.server(e.transport).is_some()
        })
        .collect();
    let identity = probe(env, p, &endpoints, &cred).await?;
    let key = a
        .connection
        .clone()
        .or_else(|| store::existing_connection(&env.cfg, p.id, setup.id, None, &identity.id))
        .unwrap_or_else(|| store::new_connection_key(&env.cfg, p.id, &identity));
    let (mut ops, accounts) = store::save_ops(
        &env.cfg,
        &key,
        &Save {
            provider: p.id,
            setup: setup.id,
            method: method.as_str(),
            username: cred.username.as_deref(),
            identity: &identity,
            vault: vault.as_deref(),
            name: name.as_deref(),
            default_name: match (&cred.server, method) {
                (Some(s), _) => names::unused(&env.cfg, &host(s)),
                (None, Method::SecretUrl) => {
                    let own = identity.name.as_deref().unwrap_or(&identity.label);
                    names::unused(&env.cfg, own)
                }
                _ => env.default_name(p.name_key, &identity),
            },
            note: note.as_deref(),
            accounts: endpoints
                .iter()
                .map(|e| AccountEntry {
                    source: e.source,
                    mcp_url: None,
                    server: cred.server(e.transport),
                })
                .collect(),
        },
    );
    let sources: Vec<&'static str> = endpoints.iter().filter_map(|e| e.source).collect();
    for src in &sources {
        if let Some(v) = roster_value(src, &identity) {
            ops.extend(store::roster_ops(&env.cfg, src, &v, &identity));
        }
    }
    env.secrets
        .set(&Owner::connection(&key).key(kind)?, cred.secret.clone())
        .await?;
    tting_os_config::edit_config_file(&env.paths, None, &ops)?;
    Ok(Saved {
        connection: key,
        accounts,
        identity,
        sources,
    })
}

/// 명부 칸 값: linear 이메일 · slack 사용자 id · github 로그인.
fn roster_value(source: &str, id: &Identity) -> Option<String> {
    match source {
        "linear" => id.email.clone(),
        "github" => Some(id.label.clone()),
        "slack" => id.id.split_once(':').map(|(_, u)| u.to_string()),
        _ => None,
    }
}

/// `host[:port]` 또는 주소에서 호스트 이름.
fn host(server: &str) -> String {
    let url = if server.contains("://") {
        server.to_string()
    } else {
        format!("https://{server}")
    };
    url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

fn bad_server(s: &str) -> AppError {
    AppError::invalid(format!("invalid server: {s}")).keyed(
        "server.error.login_server_invalid",
        "server",
        s,
    )
}

/// https, 또는 개발용 http 루프백.
fn check_server(s: &str) -> AppResult<String> {
    let bad = || bad_server(s);
    if !s.contains("://") {
        return if s.len() <= FIELD_MAX
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        {
            Ok(s.to_ascii_lowercase())
        } else {
            Err(bad())
        };
    }
    let u = url::Url::parse(s).map_err(|_| bad())?;
    let loopback = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(u.scheme() == "https" || (u.scheme() == "http" && loopback)) || !u.username().is_empty() {
        return Err(bad());
    }
    Ok(s.trim_end_matches('/').to_string())
}

fn rejected(p: &Provider, e: AppError) -> AppError {
    match e {
        AppError::Forbidden(_) if e.key().is_none() => AppError::forbidden(format!(
            "{}: sign-in rejected",
            p.id
        ))
        .keyed("server.error.login_rejected", "provider", p.id),
        other => other,
    }
}

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .filter(|s| !s.is_empty())
}

/// 끝점마다 한 번씩 닿아 본다. 하나라도 안 되면 저장하지 않는다. 사람은 첫 끝점의 것.
/// 보내기는 쓰기를 켤 때 확인한다.
async fn probe(
    env: &Env,
    p: &Provider,
    endpoints: &[&Endpoint],
    c: &Credential,
) -> AppResult<Identity> {
    let mut first: Option<Identity> = None;
    let reads = |e: &&&Endpoint| !matches!(e.transport, Transport::Smtp { .. });
    for ep in endpoints.iter().filter(reads) {
        let id = probe_one(env, p, ep, c).await.map_err(|e| rejected(p, e))?;
        first.get_or_insert(id);
    }
    let id = first.unwrap_or_default();
    if id.id.is_empty() {
        return Err(AppError::unavailable(format!(
            "{}: no user in sign-in check",
            p.id
        )));
    }
    Ok(id)
}

/// CalDAV 는 사용자 principal 을 한 번 물어 비밀번호를 확인한다.
async fn probe_caldav(
    http: &dyn Http,
    server: Option<&str>,
    c: &Credential,
) -> AppResult<Identity> {
    let username = c.username.as_deref().unwrap_or_default();
    let server = server.ok_or_else(|| {
        AppError::invalid("CalDAV server address is required").keyed(
            "server.error.login_server_invalid",
            "server",
            "",
        )
    })?;
    let url = if server.contains("://") {
        server.to_string()
    } else {
        format!("https://{server}")
    };
    let host = host(&url);
    let r = http
        .exchange(
            "PROPFIND",
            &url,
            &[
                (
                    "Authorization".into(),
                    format!(
                        "Basic {}",
                        crate::oauth::basic_auth(username, c.secret.expose())
                    ),
                ),
                ("Depth".into(), "0".into()),
            ],
            Some(Body::Text {
                content_type: "application/xml; charset=utf-8",
                text: CALDAV_PRINCIPAL.into(),
            }),
        )
        .await?;
    match r.status {
        200..=299 => Ok(Identity {
            id: format!("{host}:{username}"),
            label: format!("{username} · {host}"),
            email: username
                .contains('@')
                .then(|| username.to_ascii_lowercase()),
            name: None,
        }),
        401 | 403 => Err(AppError::forbidden(format!("CalDAV {}", r.status))),
        s => Err(AppError::unavailable(format!("CalDAV PROPFIND {s}"))),
    }
}

async fn probe_imap(
    mailbox: &dyn tting_os_mail::Mailbox,
    server: Option<&str>,
    c: &Credential,
) -> AppResult<Identity> {
    let username = c.username.as_deref().unwrap_or_default();
    let srv = tting_os_mail::server(server.unwrap_or_default()).map_err(|_| {
        AppError::invalid("IMAP server address is required").keyed(
            "server.error.login_server_invalid",
            "server",
            server.unwrap_or_default(),
        )
    })?;
    mailbox.check(&srv, username, c.secret.expose()).await?;
    Ok(Identity {
        id: format!("{}:{username}", srv.host),
        label: format!("{username} · {}", srv.host),
        email: username
            .contains('@')
            .then(|| username.to_ascii_lowercase()),
        name: None,
    })
}

/// 주소를 한 번 받아 본다. 남는 것은 호스트와 주소의 지문뿐이다.
async fn probe_ics(feeds: &dyn Feeds, c: &Credential) -> AppResult<Identity> {
    let url = tting_os_feed::parse(c.secret.expose())?;
    let text = feeds.fetch(&c.secret).await?;
    let host = tting_os_feed::host(&url);
    Ok(Identity {
        id: format!("{host}:{}", &sha256_hex(url.as_str())[..16]),
        label: host,
        email: None,
        name: tting_os_feed::name(&text),
    })
}

async fn probe_one(env: &Env, p: &Provider, ep: &Endpoint, c: &Credential) -> AppResult<Identity> {
    let http = env.http.as_ref();
    let server = c.server(ep.transport);
    match ep.transport {
        Transport::CalDav { .. } => probe_caldav(http, server, c).await,
        Transport::Ics => probe_ics(env.feeds.as_ref(), c).await,
        Transport::Imap { .. } => probe_imap(env.mailbox.as_ref(), server, c).await,
        Transport::Rest { .. } | Transport::Mcp { .. } | Transport::Smtp { .. } => {
            probe_api_key(http, p, ep.source.unwrap_or_default(), c).await
        }
    }
}

async fn probe_api_key(
    http: &dyn Http,
    p: &Provider,
    source: &str,
    c: &Credential,
) -> AppResult<Identity> {
    let key = c.secret.expose();
    let bearer = || ("Authorization".to_string(), format!("Bearer {key}"));
    match source {
        "github" => http
            .request(
                "GET",
                GITHUB_USER,
                &[
                    bearer(),
                    ("Accept".into(), "application/vnd.github+json".into()),
                    ("User-Agent".into(), "tting-os".into()),
                ],
                None,
            )
            .await
            .map(|v| Identity {
                id: text(&v, "/id").unwrap_or_default(),
                label: text(&v, "/login").unwrap_or_default(),
                email: text(&v, "/email"),
                name: text(&v, "/name"),
            }),
        "linear" => http
            .request(
                "POST",
                LINEAR_GRAPHQL,
                &[("Authorization".into(), key.to_string())],
                Some(Body::Json(json!({"query": LINEAR_VIEWER}))),
            )
            .await
            .and_then(|v| {
                if v.get("errors").is_some() {
                    return Err(AppError::forbidden("linear: api key rejected"));
                }
                let user = text(&v, "/data/viewer/id").unwrap_or_default();
                let who = text(&v, "/data/viewer/email").or_else(|| text(&v, "/data/viewer/name"));
                Ok(
                    match (
                        text(&v, "/data/organization/id"),
                        text(&v, "/data/organization/name"),
                    ) {
                        (Some(org), Some(n)) => Identity {
                            id: format!("{org}:{user}"),
                            label: format!("{n} · {}", who.unwrap_or_default()),
                            email: text(&v, "/data/viewer/email"),
                            name: text(&v, "/data/viewer/name"),
                        },
                        _ => Identity {
                            id: user,
                            label: who.unwrap_or_default(),
                            email: text(&v, "/data/viewer/email"),
                            name: text(&v, "/data/viewer/name"),
                        },
                    },
                )
            }),
        "notion" => http
            .request(
                "GET",
                NOTION_ME,
                &[bearer(), ("Notion-Version".into(), NOTION_VERSION.into())],
                None,
            )
            .await
            .map(|v| Identity {
                id: text(&v, "/id").unwrap_or_default(),
                label: text(&v, "/bot/workspace_name")
                    .or_else(|| text(&v, "/name"))
                    .unwrap_or_default(),
                email: text(&v, "/bot/owner/user/person/email"),
                name: text(&v, "/bot/owner/user/name"),
            }),
        "slack" => http
            .request("POST", SLACK_AUTH_TEST, &[bearer()], None)
            .await
            .and_then(|v| {
                if v.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Err(AppError::forbidden(format!(
                        "slack: {}",
                        text(&v, "/error").unwrap_or_default()
                    )));
                }
                Ok(Identity {
                    id: format!(
                        "{}:{}",
                        text(&v, "/team_id").unwrap_or_default(),
                        text(&v, "/user_id").unwrap_or_default()
                    ),
                    label: format!(
                        "{} · {}",
                        text(&v, "/team").unwrap_or_default(),
                        text(&v, "/user").unwrap_or_default()
                    ),
                    email: None,
                    name: text(&v, "/user"),
                })
            }),
        "figma" => http
            .request(
                "GET",
                FIGMA_ME,
                &[("X-Figma-Token".into(), key.into())],
                None,
            )
            .await
            .map(|v| Identity {
                id: text(&v, "/id").unwrap_or_default(),
                label: text(&v, "/handle").unwrap_or_default(),
                email: text(&v, "/email"),
                name: text(&v, "/handle"),
            }),
        source => Err(AppError::invalid(format!(
            "{}: no sign-in check for {source}",
            p.id
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers() {
        assert_eq!(check_server("imap.naver.com").unwrap(), "imap.naver.com");
        assert_eq!(
            check_server("Mail.Example.com:993").unwrap(),
            "mail.example.com:993"
        );
        assert_eq!(
            check_server("https://dav.example.com/cal/").unwrap(),
            "https://dav.example.com/cal"
        );
        assert!(check_server("http://dav.example.com").is_err());
        assert!(check_server("http://127.0.0.1:5232").is_ok());
        assert!(check_server("https://u:p@dav.example.com").is_err());
        assert!(check_server("bad host/x").is_err());
    }
}
