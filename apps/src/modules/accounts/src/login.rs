//! OAuth 와 따로 붙는 길: 아이디 · 비밀번호, API 키. 저장 전에 그 값으로 사람을 확인한다.
//! 로그인 하나가 소스 여럿을 열면(예: 메일 + 캘린더) 계정마다 비밀을 두고 `login` 으로 묶는다.

use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml::{Mapping, Value as Yaml};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{Config, EditOp};
use tting_os_mcp::{Body, Http};
use tting_os_secrets::SecretString;

use crate::flow::Env;
use crate::providers::{self, Login, LoginEndpoint, LoginKind, Provider};
use crate::store::{self, Identity};

const GITHUB_USER: &str = "https://api.github.com/user";
const LINEAR_GRAPHQL: &str = "https://api.linear.app/graphql";
const NOTION_ME: &str = "https://api.notion.com/v1/users/me";
const NOTION_VERSION: &str = "2022-06-28";
const SLACK_AUTH_TEST: &str = "https://slack.com/api/auth.test";
const CALDAV_PRINCIPAL: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
const LINEAR_VIEWER: &str = "{ viewer { id name email } organization { id name } }";
const SECRET_MAX: usize = 4096;
const FIELD_MAX: usize = 300;

#[derive(Debug, Deserialize)]
pub struct LoginArgs {
    pub provider: String,
    pub kind: LoginKind,
    pub username: Option<String>,
    pub secret: String,
    pub server: Option<String>,
    pub vault: Option<String>,
    /// 바꿀 계정. 같은 로그인으로 만든 계정도 함께 바뀐다.
    pub account: Option<String>,
}

/// 확인에 쓰는 값. 비밀번호 · 키는 `SecretString` 으로만 들고 다닌다.
pub struct Credential {
    pub kind: LoginKind,
    pub username: Option<String>,
    pub secret: SecretString,
    pub server: Option<String>,
}

#[derive(Debug)]
pub struct Saved {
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

pub async fn save(env: &Env, a: LoginArgs) -> AppResult<Saved> {
    let p = providers::provider(&a.provider)?;
    let login = p
        .login(a.kind)
        .ok_or_else(|| invalid("server.error.login_not_supported", p.id))?;
    let secret = a.secret.trim();
    if secret.is_empty() || secret.len() > SECRET_MAX {
        return Err(invalid("server.error.login_secret_required", p.id));
    }
    let group = match &a.account {
        Some(n) => existing_group(&env.cfg, p, a.kind, n)?,
        None => vec![],
    };
    let first = group.first().and_then(|n| env.cfg.accounts.get(n));
    let username =
        field(a.username.as_deref()).or_else(|| first.and_then(|x| store::extra(x, "username")));
    if a.kind == LoginKind::Password && username.is_none() {
        return Err(invalid("server.error.login_username_required", p.id));
    }
    let server = match field(a.server.as_deref()) {
        Some(s) if !login.custom_server => {
            return Err(AppError::invalid(format!("{}: server is fixed: {s}", p.id)));
        }
        Some(s) => Some(check_server(&s)?),
        None if login.custom_server => first.and_then(|x| store::extra(x, "server")),
        None => None,
    };
    if username.as_deref().is_some_and(|u| u.len() > FIELD_MAX) {
        return Err(invalid("server.error.login_username_required", p.id));
    }
    let cred = Credential {
        kind: a.kind,
        username,
        secret: SecretString::new(secret),
        server,
    };
    let identity = probe(env, p, login, &cred).await?;
    let vault = match field(a.vault.as_deref()) {
        Some(v) if !env.cfg.vaults.contains_key(&v) => {
            return Err(AppError::invalid(format!("vault {v}")).keyed(
                "server.error.vault_not_found",
                "name",
                v.as_str(),
            ));
        }
        Some(v) => Some(v),
        None => first
            .and_then(|x| x.vault.clone())
            .or_else(|| env.cfg.default_vault().map(str::to_string)),
    };
    let names = account_names(&env.cfg, p, login, &group, &identity, vault.as_deref());
    let group_key = (names.len() > 1).then(|| names[0].clone());
    let mut ops = Vec::new();
    let mut fresh = Mapping::new();
    for (name, ep) in names.iter().zip(login.endpoints) {
        if env.cfg.accounts.contains_key(name) {
            ops.extend(update_ops(name, &cred, &identity, group_key.as_deref()));
        } else {
            let entry = entry(
                p,
                ep,
                &cred,
                &identity,
                vault.as_deref(),
                group_key.as_deref(),
            );
            fresh.insert(name.as_str().into(), entry);
        }
    }
    if !fresh.is_empty() {
        if env.cfg.accounts.is_empty() {
            ops.push(EditOp::set(&["accounts"], Yaml::Mapping(fresh)));
        } else {
            for (k, v) in fresh {
                let name = k.as_str().unwrap_or_default().to_string();
                ops.push(EditOp::set(&["accounts", name.as_str()], v));
            }
        }
    }
    for ep in login.endpoints {
        if let Some(v) = roster_value(ep.source, &identity) {
            ops.extend(store::roster_ops(&env.cfg, ep.source, &v, &identity));
        }
    }
    for name in &names {
        store::save_login_secret(env.secrets.as_ref(), name, a.kind, cred.secret.expose()).await?;
    }
    tting_os_config::edit_config_file(&env.paths, None, &ops)?;
    Ok(Saved {
        accounts: names,
        identity,
        sources: login.endpoints.iter().map(|e| e.source).collect(),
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

fn existing_group(
    cfg: &Config,
    p: &Provider,
    kind: LoginKind,
    account: &str,
) -> AppResult<Vec<String>> {
    let a = store::require_account(cfg, account)?;
    if store::extra(a, "provider").as_deref() != Some(p.id) || store::login_kind(a) != Some(kind) {
        return Err(AppError::invalid(format!(
            "{account}: not a {} {} login",
            p.id,
            kind.as_str()
        )));
    }
    Ok(store::login_group(cfg, account))
}

/// https, 또는 개발용 http 루프백.
fn check_server(s: &str) -> AppResult<String> {
    let bad = || {
        AppError::invalid(format!("invalid server: {s}")).keyed(
            "server.error.login_server_invalid",
            "server",
            s,
        )
    };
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

/// 로그인 끝점마다 계정 이름. 바꾸기면 그 묶음에서 같은 소스, 아니면 같은 사람의 계정, 아니면 새 이름.
fn account_names(
    cfg: &Config,
    p: &Provider,
    login: &Login,
    group: &[String],
    id: &Identity,
    vault: Option<&str>,
) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    for ep in login.endpoints {
        let same_source = |n: &&String| {
            cfg.accounts
                .get(n.as_str())
                .is_some_and(|a| a.source == ep.source)
        };
        let found = group.iter().find(same_source).cloned().or_else(|| {
            cfg.accounts
                .iter()
                .find(|(_, a)| {
                    a.source == ep.source
                        && store::extra(a, "provider").as_deref() == Some(p.id)
                        && store::login_kind(a) == Some(login.kind)
                        && store::identity_of(a).0.as_deref() == Some(id.id.as_str())
                })
                .map(|(n, _)| n.clone())
        });
        let name = found.unwrap_or_else(|| {
            let stem = match vault {
                Some(v) => format!("{v}_{}", ep.source),
                None => ep.source.to_string(),
            };
            let mut view = cfg.clone();
            for t in &taken {
                view.accounts.insert(t.clone(), Default::default());
            }
            store::new_account_name(&view, &stem, id)
        });
        taken.push(name);
    }
    taken
}

fn entry(
    p: &Provider,
    ep: &LoginEndpoint,
    cred: &Credential,
    id: &Identity,
    vault: Option<&str>,
    group: Option<&str>,
) -> Yaml {
    let mut m = Mapping::new();
    m.insert("source".into(), ep.source.into());
    m.insert("provider".into(), p.id.into());
    m.insert("method".into(), cred.kind.as_str().into());
    if let Some(v) = vault {
        m.insert("vault".into(), v.into());
    }
    m.insert("identity".into(), store::identity_yaml(id));
    if let Some(u) = &cred.username {
        m.insert("username".into(), u.as_str().into());
    }
    if let Some(s) = cred.server.as_deref().or(ep.server) {
        m.insert("server".into(), s.into());
    }
    if let Some(g) = group {
        m.insert("login".into(), g.into());
    }
    Yaml::Mapping(m)
}

fn update_ops(name: &str, cred: &Credential, id: &Identity, group: Option<&str>) -> Vec<EditOp> {
    let mut ops = vec![store::identity_op(name, id)];
    if let Some(u) = &cred.username {
        ops.push(EditOp::set(&["accounts", name, "username"], u.as_str()));
    }
    if let Some(s) = &cred.server {
        ops.push(EditOp::set(&["accounts", name, "server"], s.as_str()));
    }
    if let Some(g) = group {
        ops.push(EditOp::set(&["accounts", name, "login"], g));
    }
    ops
}

fn rejected(p: &Provider, e: AppError) -> AppError {
    match e {
        AppError::Forbidden(_) => AppError::forbidden(format!("{}: sign-in rejected", p.id)).keyed(
            "server.error.login_rejected",
            "provider",
            p.id,
        ),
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

/// 그 값으로 서비스에 한 번 닿아 사람을 읽는다. 닿지 않으면 저장하지 않는다.
/// 끝점마다 한 번씩 닿아 본다. 사람은 첫 끝점의 것.
pub async fn probe(env: &Env, p: &Provider, login: &Login, c: &Credential) -> AppResult<Identity> {
    let mut first: Option<Identity> = None;
    for ep in login.endpoints {
        let server = c.server.as_deref().or(ep.server);
        let id = probe_one(env, p, ep.source, server, c)
            .await
            .map_err(|e| rejected(p, e))?;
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
    let host = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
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

async fn probe_one(
    env: &Env,
    p: &Provider,
    source: &str,
    server: Option<&str>,
    c: &Credential,
) -> AppResult<Identity> {
    let http = env.http.as_ref();
    if (c.kind, source) == (LoginKind::Password, "caldav") {
        return probe_caldav(http, server, c).await;
    }
    if (c.kind, source) == (LoginKind::Password, "imap") {
        return probe_imap(env.mailbox.as_ref(), server, c).await;
    }
    let key = c.secret.expose();
    let bearer = || ("Authorization".to_string(), format!("Bearer {key}"));
    match (c.kind, source) {
        (LoginKind::ApiKey, "github") => http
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
        (LoginKind::ApiKey, "linear") => http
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
        (LoginKind::ApiKey, "notion") => http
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
        (LoginKind::ApiKey, "slack") => http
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
        (kind, source) => Err(AppError::invalid(format!(
            "{}: no sign-in check for {source} {}",
            p.id,
            kind.as_str()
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
