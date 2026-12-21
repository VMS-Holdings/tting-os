//! 브라우저 로그인과 따로 붙는 길: 아이디 · 비밀번호, 캘린더 주소, 개인 토큰. 저장 전에 그 값으로 끝점마다 접속해 사람을 확인한다.
//! 비밀은 연결에 하나만 두고 그 연결의 계정(메일 · 캘린더)이 같이 쓴다.

use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex};
use tting_task_manager_feed::Feeds;
use tting_task_manager_mcp::{Body, Http};
use tting_task_manager_secrets::SecretString;

use crate::flow::Env;
use crate::providers::{self, Auth, Endpoint, Method, Provider, Setup, Transport};
use crate::store::{self, AccountEntry, Identity, Owner, Save};
use crate::{figma, names};

const CALDAV_PRINCIPAL: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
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
    pub start: store::Start,
}

/// 확인에 쓰는 값. 비밀번호는 `SecretString` 으로만 들고 다닌다.
struct Credential<'a> {
    /// 사용자가 넣은 아이디. 사람은 이것으로 부른다.
    typed: &'a str,
    username: &'a str,
    secret: &'a SecretString,
}

struct Ready {
    endpoint: &'static Endpoint,
    server: Option<String>,
    /// 이 끝점이 받은 아이디. 보내기는 쓰기를 켤 때 확인한다.
    username: Option<String>,
}

#[derive(Debug)]
pub struct Saved {
    pub connection: String,
    pub accounts: Vec<String>,
    pub identity: Identity,
    pub sources: Vec<&'static str>,
    pub renewed: bool,
}

fn invalid(key: &'static str, provider: &str) -> AppError {
    AppError::invalid(format!("{key}: {provider}")).keyed(key, "provider", provider)
}

fn field(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 비밀이 들어갈 자리와 설정에 남길 방식. 브라우저 로그인이면 없다.
fn slot(setup: &Setup) -> Option<(&'static str, Method)> {
    match setup.auth {
        Auth::AppPassword => Some((store::PASSWORD, Method::AppPassword)),
        Auth::SecretUrl => Some((store::URL, Method::SecretUrl)),
        Auth::PersonalToken => Some((store::OAUTH, Method::PersonalToken)),
        Auth::Browser(_) | Auth::Gh(_) | Auth::LocalApp | Auth::OwnApp => None,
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
    let username =
        field(a.username.as_deref()).or_else(|| old.and_then(|(_, c)| c.username.clone()));
    let password = method == Method::AppPassword;
    if password && username.as_deref().is_none_or(|u| u.len() > FIELD_MAX) {
        return Err(invalid("server.error.login_username_required", p.id));
    }
    let (server, send_server) = (field(a.server.as_deref()), field(a.send_server.as_deref()));
    if !password && let Some(s) = server.as_ref().or(send_server.as_ref()) {
        return Err(bad_server(s));
    }
    let server = server.as_deref().map(check_server).transpose()?;
    if let Some(s) = &send_server {
        tting_task_manager_mail::smtp::server(s).map_err(|_| bad_server(s))?;
    }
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
    let username = username.filter(|_| password);
    let secret = SecretString::new(secret);
    let old_server = |e: &Endpoint| {
        let (key, _) = old?;
        let names = env.cfg.accounts_of(key);
        let mut accounts = names.iter().map(|n| &env.cfg.accounts[*n]);
        accounts
            .find(|a| Some(a.source.as_str()) == e.source)
            .and_then(|a| store::extra(a, "server"))
    };
    // 넣은 것 → 쓰던 것 → 알려진 것
    let server_of = |e: &Endpoint| {
        let typed = match e.transport {
            Transport::Smtp { .. } => send_server.clone(),
            Transport::CalDav { server: Some(_) } => None,
            _ => server.clone(),
        };
        typed
            .or_else(|| old_server(e))
            .or_else(|| e.transport.server().map(str::to_string))
    };
    let mut endpoints: Vec<Ready> = setup
        .endpoints
        .iter()
        .map(|e| Ready {
            endpoint: e,
            server: server_of(e),
            username: None,
        })
        .filter(|r| !matches!(r.endpoint.transport, Transport::Smtp { .. }) || r.server.is_some())
        .collect();
    let ids = match &username {
        Some(u) => providers::login_ids(p.id, u),
        None => vec![String::new()],
    };
    let identity = probe(env, p, &mut endpoints, &ids, &secret).await?;
    let (key, renewed) = store::connection_for(
        &env.cfg,
        p.id,
        setup.id,
        None,
        &identity,
        a.connection.as_deref(),
    )?;
    let (name, note) = if renewed { (None, None) } else { (name, note) };
    let (mut ops, accounts) = store::save_ops(
        &env.cfg,
        &key,
        &Save {
            provider: p.id,
            setup: setup.id,
            method: method.as_str(),
            username: username.as_deref(),
            identity: &identity,
            vault: vault.as_deref(),
            name: name.as_deref(),
            default_name: match &server {
                Some(s) if setup.asks_server() => names::unused(&env.cfg, &host(s)),
                _ if method == Method::SecretUrl => {
                    let own = identity.name.as_deref().unwrap_or(&identity.label);
                    names::unused(&env.cfg, own)
                }
                _ => env.default_name(p.name_key(setup), &identity),
            },
            note: note.as_deref(),
            accounts: endpoints
                .iter()
                .map(|r| AccountEntry {
                    source: r.endpoint.source,
                    mcp_url: None,
                    server: r.server.as_deref(),
                    username: r
                        .username
                        .as_deref()
                        .filter(|u| Some(*u) != username.as_deref()),
                })
                .collect(),
        },
    );
    for (r, n) in endpoints.iter().zip(&accounts) {
        ops.extend(store::start_write(&env.cfg, n, r.endpoint.caps, a.start));
        ops.extend(store::start_task(&env.cfg, n, r.endpoint.source, a.start));
    }
    let sources: Vec<&'static str> = endpoints.iter().filter_map(|r| r.endpoint.source).collect();
    let secret = match method {
        Method::PersonalToken => SecretString::new(figma::bundle(secret.expose()).to_json()),
        _ => secret,
    };
    let owner = Owner::connection(&key);
    env.secrets.set(&owner.key(kind)?, secret).await?;
    if method == Method::PersonalToken {
        // 앞선 버전에서 키로 만든 연결을 이어받았다
        env.secrets.delete(&owner.key(store::TOKEN)?).await?;
    }
    tting_task_manager_config::edit_config_file(&env.paths, None, &ops)?;
    Ok(Saved {
        connection: key,
        accounts,
        identity,
        sources,
        renewed,
    })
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
    let loopback = providers::loopback(&u);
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

/// 끝점마다 닿아 본다. 하나라도 안 되면 저장하지 않는다. 사람은 첫 끝점의 것.
/// 거절되면 아이디를 바꿔 한 번 더 해 보고, 오류는 사용자가 넣은 아이디의 것을 보인다.
async fn probe(
    env: &Env,
    p: &Provider,
    endpoints: &mut [Ready],
    ids: &[String],
    secret: &SecretString,
) -> AppResult<Identity> {
    let mut first: Option<Identity> = None;
    for r in endpoints {
        let mut refused: Option<AppError> = None;
        for username in ids {
            let c = Credential {
                typed: &ids[0],
                username,
                secret,
            };
            let server = r.server.as_deref();
            let id = match r.endpoint.transport {
                Transport::CalDav { .. } => probe_caldav(env.http.as_ref(), server, &c).await,
                Transport::Ics => probe_ics(env.feeds.as_ref(), &c).await,
                Transport::Imap { .. } => probe_imap(env.mailbox.as_ref(), server, &c).await,
                Transport::Rest { .. } => {
                    figma::identify(env.http.as_ref(), c.secret.expose()).await
                }
                Transport::Smtp { .. } | Transport::Mcp { .. } | Transport::LocalApp => break,
            };
            match id {
                Ok(id) => {
                    r.username = Some(username.clone()).filter(|u| !u.is_empty());
                    first.get_or_insert(id);
                    refused = None;
                    break;
                }
                Err(e @ AppError::Forbidden(_)) => refused = refused.or(Some(e)),
                Err(e) => return Err(e),
            }
        }
        if let Some(e) = refused {
            return Err(rejected(p, e));
        }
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
    c: &Credential<'_>,
) -> AppResult<Identity> {
    let (typed, username) = (c.typed, c.username);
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
            id: format!("{host}:{typed}"),
            label: format!("{typed} · {host}"),
            email: typed.contains('@').then(|| typed.to_ascii_lowercase()),
            name: None,
        }),
        401 | 403 => Err(AppError::forbidden(format!("CalDAV {}", r.status))),
        s => Err(AppError::unavailable(format!("CalDAV PROPFIND {s}"))),
    }
}

async fn probe_imap(
    mailbox: &dyn tting_task_manager_mail::Mailbox,
    server: Option<&str>,
    c: &Credential<'_>,
) -> AppResult<Identity> {
    let (typed, username) = (c.typed, c.username);
    let srv = tting_task_manager_mail::server(server.unwrap_or_default()).map_err(|_| {
        AppError::invalid("IMAP server address is required").keyed(
            "server.error.login_server_invalid",
            "server",
            server.unwrap_or_default(),
        )
    })?;
    mailbox.check(&srv, username, c.secret.expose()).await?;
    Ok(Identity {
        id: format!("{}:{typed}", srv.host),
        label: format!("{typed} · {}", srv.host),
        email: typed.contains('@').then(|| typed.to_ascii_lowercase()),
        name: None,
    })
}

/// 주소를 한 번 받아 본다. 남는 것은 호스트와 주소의 지문뿐이다.
async fn probe_ics(feeds: &dyn Feeds, c: &Credential<'_>) -> AppResult<Identity> {
    let url = tting_task_manager_feed::parse(c.secret.expose())?;
    let text = feeds.fetch(c.secret).await?;
    let host = tting_task_manager_feed::host(&url);
    Ok(Identity {
        id: format!("{host}:{}", &sha256_hex(url.as_str())[..16]),
        label: host,
        email: None,
        name: tting_task_manager_feed::name(&text),
    })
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
