//! 계정 저장: 키 저장소 `accounts/<계정>/oauth` · `/token` 과 config.yml `accounts.<계정>`.
//! config 항목은 `{source, provider, method, mcp_url, vault, identity}` 만 쓴다.

use serde_yaml::{Mapping, Value as Yaml};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{AccountConfig, Config, EditOp, Paths};
use tting_os_secrets::{SecretKey, SecretStore, SecretString};

use crate::oauth::TokenBundle;
use crate::providers::LoginKind;

const SLUG_MAX: usize = 20;

fn key(account: &str, kind: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&format!(
        "accounts/{}/{kind}",
        account.trim().to_ascii_lowercase()
    ))
}

pub fn client_secret_key(provider: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&format!("oauth_clients/{provider}/secret"))
}

pub async fn load_bundle(s: &dyn SecretStore, account: &str) -> AppResult<Option<TokenBundle>> {
    Ok(s.get(&key(account, "oauth")?)
        .await?
        .and_then(|v| TokenBundle::parse(v.expose())))
}

pub async fn save_bundle(s: &dyn SecretStore, account: &str, b: &TokenBundle) -> AppResult<()> {
    s.set(&key(account, "oauth")?, SecretString::new(b.to_json()))
        .await
}

pub async fn load_plain(s: &dyn SecretStore, account: &str) -> AppResult<Option<SecretString>> {
    Ok(s.get(&key(account, "token")?)
        .await?
        .filter(|v| !v.is_empty()))
}

/// 아이디 · 비밀번호 로그인의 비밀번호.
pub async fn load_password(s: &dyn SecretStore, account: &str) -> AppResult<Option<SecretString>> {
    Ok(s.get(&key(account, "password")?)
        .await?
        .filter(|v| !v.is_empty()))
}

/// 로그인 비밀을 그 종류의 자리에 둔다(API 키 = `token`, 비밀번호 = `password`).
pub async fn save_login_secret(
    s: &dyn SecretStore,
    account: &str,
    kind: LoginKind,
    secret: &str,
) -> AppResult<()> {
    let slot = match kind {
        LoginKind::ApiKey => "token",
        LoginKind::Password => "password",
    };
    s.set(&key(account, slot)?, SecretString::new(secret)).await
}

pub async fn delete_account_secrets(s: &dyn SecretStore, account: &str) -> AppResult<()> {
    for kind in ["oauth", "token", "password"] {
        s.delete(&key(account, kind)?).await?;
    }
    Ok(())
}

/// 연결한 사람. `id` 로 같은 사람을 알아본다.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Identity {
    pub id: String,
    pub label: String,
    pub email: Option<String>,
    pub name: Option<String>,
}

pub fn identity_of(a: &AccountConfig) -> (Option<String>, Option<String>) {
    match a.extra.get("identity") {
        Some(Yaml::Mapping(m)) => {
            let s = |k: &str| m.get(k).and_then(Yaml::as_str).map(str::to_string);
            (s("id"), s("label"))
        }
        _ => (None, None),
    }
}

pub fn extra(a: &AccountConfig, k: &str) -> Option<String> {
    a.extra.get(k).and_then(Yaml::as_str).map(str::to_string)
}

pub fn login_kind(a: &AccountConfig) -> Option<LoginKind> {
    extra(a, "method").as_deref().and_then(LoginKind::parse)
}

/// 같은 로그인으로 만든 계정들(자기 포함). `login` 이 없으면 자기 하나.
pub fn login_group(cfg: &Config, account: &str) -> Vec<String> {
    let Some(a) = cfg.accounts.get(account) else {
        return vec![];
    };
    match extra(a, "login") {
        Some(g) => cfg
            .accounts
            .iter()
            .filter(|(_, x)| extra(x, "login").as_deref() == Some(g.as_str()))
            .map(|(n, _)| n.clone())
            .collect(),
        None => vec![account.to_string()],
    }
}

fn slug(label: &str) -> String {
    let head = label.split(" · ").next().unwrap_or(label);
    let head = head.split('@').next().unwrap_or(head);
    let mut s = String::new();
    for c in head.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('_') && !s.is_empty() {
            s.push('_');
        }
    }
    let s: String = s.trim_end_matches('_').chars().take(SLUG_MAX).collect();
    s.trim_end_matches('_').to_string()
}

/// 이미 이 사람으로 연결한 계정.
pub fn existing_account(
    cfg: &Config,
    provider: &str,
    source: Option<&str>,
    mcp_url: &str,
    id: &str,
) -> Option<String> {
    cfg.accounts
        .iter()
        .find(|(_, a)| {
            extra(a, "provider").as_deref() == Some(provider)
                && source.is_none_or(|s| a.source == s)
                && extra(a, "mcp_url").as_deref() == Some(mcp_url)
                && identity_of(a).0.as_deref() == Some(id)
        })
        .map(|(n, _)| n.clone())
}

/// 새 계정 이름 `<stem>` → `<stem>_<사람>` → `<stem>_<사람>_2` …
pub fn new_account_name(cfg: &Config, stem: &str, id: &Identity) -> String {
    let s = slug(&id.label);
    let with = if s.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}_{s}")
    };
    let mut candidates = vec![stem.to_string(), with.clone()];
    candidates.extend((2..102).map(|n| format!("{with}_{n}")));
    candidates
        .into_iter()
        .find(|c| !cfg.accounts.contains_key(c))
        .unwrap_or_else(|| format!("{with}_{}", tting_os_base::ids::new_id().to_lowercase()))
}

pub struct NewAccount<'a> {
    pub source: Option<&'a str>,
    pub provider: &'a str,
    pub method: &'a str,
    pub mcp_url: &'a str,
    pub vault: Option<&'a str>,
    pub identity: &'a Identity,
}

pub(crate) fn identity_yaml(id: &Identity) -> Yaml {
    let mut m = Mapping::new();
    m.insert("id".into(), id.id.as_str().into());
    m.insert("label".into(), id.label.as_str().into());
    Yaml::Mapping(m)
}

/// 다시 연결해 확인한 사람이 바뀌었으면(이름 · 워크스페이스 포함) 그 값으로.
pub fn identity_op(name: &str, id: &Identity) -> EditOp {
    EditOp::set(&["accounts", name, "identity"], identity_yaml(id))
}

fn account_entry(n: &NewAccount<'_>) -> Yaml {
    let mut m = Mapping::new();
    if let Some(s) = n.source {
        m.insert("source".into(), s.into());
    }
    m.insert("provider".into(), n.provider.into());
    m.insert("method".into(), n.method.into());
    m.insert("mcp_url".into(), n.mcp_url.into());
    if let Some(v) = n.vault {
        m.insert("vault".into(), v.into());
    }
    m.insert("identity".into(), identity_yaml(n.identity));
    Yaml::Mapping(m)
}

/// 새 계정을 쓰는 편집. `accounts: {}` 아래에는 자식을 붙일 수 없어 처음에는 통째로 쓴다.
pub fn add_account_ops(cfg: &Config, name: &str, n: &NewAccount<'_>) -> Vec<EditOp> {
    let known: Vec<String> = cfg.accounts.keys().cloned().collect();
    add_account_ops_after(&known, name, n)
}

/// 같은 편집에서 앞서 더한 계정(`known`)이 있어도 맞는 연산. 계정이 하나도 없으면 `accounts` 를 통째로 쓴다.
pub fn add_account_ops_after(known: &[String], name: &str, n: &NewAccount<'_>) -> Vec<EditOp> {
    if known.is_empty() {
        let mut all = Mapping::new();
        all.insert(name.into(), account_entry(n));
        return vec![EditOp::set(&["accounts"], Yaml::Mapping(all))];
    }
    vec![EditOp::set(&["accounts", name], account_entry(n))]
}

pub fn remove_account(paths: &Paths, cfg: &Config, name: &str) -> AppResult<()> {
    remove_accounts(paths, cfg, &[name.to_string()])
}

/// 마지막 계정까지 지우면 `accounts: {}` 로 둔다(빈 키는 null 이 되어 설정을 못 읽는다).
pub fn remove_accounts(paths: &Paths, cfg: &Config, names: &[String]) -> AppResult<()> {
    let names: Vec<&String> = names
        .iter()
        .filter(|n| cfg.accounts.contains_key(n.as_str()))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    let ops = if names.len() == cfg.accounts.len() {
        vec![EditOp::set(&["accounts"], Yaml::Mapping(Mapping::new()))]
    } else {
        names
            .iter()
            .map(|n| EditOp::delete(&["accounts", n.as_str()]))
            .collect()
    };
    tting_os_config::edit_config_file(paths, None, &ops).map(|_| ())
}

/// 수집 소스 → 명부 칸. Jira 는 Atlassian 계정 id 로 잇는다.
fn roster_field(source: &str) -> Option<&'static str> {
    match source {
        "linear" => Some("linear"),
        "slack" => Some("slack"),
        "github" => Some("github"),
        "jira" => Some("atlassian"),
        "notion" => Some("notion"),
        _ => None,
    }
}

/// OAuth 로 연결한 본인의 명부 값: Atlassian 은 계정 id, Notion 은 사용자 id(`워크스페이스:사용자` 의 뒤), 나머지는 이메일.
pub fn oauth_roster_value<'a>(source: &str, id: &'a Identity) -> Option<&'a str> {
    match roster_field(source)? {
        "atlassian" => Some(id.id.as_str()),
        "notion" => id.id.rsplit(':').next(),
        _ => id.email.as_deref(),
    }
}

/// 연결한 본인을 명부 `me` 에 잇는다. 명부가 비면 `me` 를 만들고, `me` 에 그 소스 값이 없으면 채운다.
pub fn roster_ops(cfg: &Config, source: &str, value: &str, id: &Identity) -> Vec<EditOp> {
    let Some(field) = roster_field(source).filter(|_| !value.is_empty()) else {
        return vec![];
    };
    let Some(me) = cfg.people.iter().position(|p| p.me) else {
        if !cfg.people.is_empty() {
            return vec![];
        }
        let mut m = Mapping::new();
        m.insert("handle".into(), "me".into());
        m.insert(
            "name".into(),
            id.name.clone().unwrap_or_else(|| "Me".into()).into(),
        );
        m.insert("me".into(), true.into());
        if let Some(e) = &id.email {
            m.insert("email".into(), e.as_str().into());
        }
        m.insert(field.into(), value.into());
        return vec![EditOp::set(
            &["people"],
            Yaml::Sequence(vec![Yaml::Mapping(m)]),
        )];
    };
    if cfg.people[me].id(field).is_some() {
        return vec![];
    }
    let list = cfg
        .people
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut m = p.to_yaml();
            if i == me {
                m.insert(field.into(), value.into());
            }
            Yaml::Mapping(m)
        })
        .collect();
    vec![EditOp::set(&["people"], Yaml::Sequence(list))]
}

pub fn require_account<'a>(cfg: &'a Config, name: &str) -> AppResult<&'a AccountConfig> {
    cfg.accounts.get(name).ok_or_else(|| {
        AppError::not_found(format!("account {name}")).keyed(
            "server.error.account_not_found",
            "account",
            name,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(y: &str) -> Config {
        tting_os_config::parse(y).unwrap()
    }

    fn who(id: &str, label: &str) -> Identity {
        Identity {
            id: id.into(),
            label: label.into(),
            ..Default::default()
        }
    }

    fn apply(text: &str, ops: &[EditOp]) -> Config {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::at(tmp.path(), tmp.path());
        std::fs::write(paths.config_file(), text).unwrap();
        tting_os_config::edit_config_file(&paths, None, ops).unwrap();
        tting_os_config::load(&paths).unwrap()
    }

    #[test]
    fn slugs_and_names() {
        assert_eq!(slug("Acme Corp · jo"), "acme_corp");
        assert_eq!(slug("me.dev@example.com"), "me_dev");
        let c = cfg("accounts: {}\n");
        assert_eq!(
            new_account_name(&c, "work_linear", &who("1", "Acme · a@b.c")),
            "work_linear"
        );
        let c = cfg("accounts:\n  work_linear: {source: linear}\n");
        assert_eq!(
            new_account_name(&c, "work_linear", &who("2", "Beta · a@b.c")),
            "work_linear_beta"
        );
    }

    #[test]
    fn entry_has_only_contract_fields() {
        let id = who("w1:u1", "Acme · a@b.c");
        let n = NewAccount {
            source: Some("linear"),
            provider: "linear",
            method: "dcr",
            mcp_url: "https://mcp.example.com/mcp",
            vault: Some("work"),
            identity: &id,
        };
        let c = apply(
            "language: en\naccounts: {}\n",
            &add_account_ops(&cfg("accounts: {}\n"), "work_linear", &n),
        );
        let a = &c.accounts["work_linear"];
        let mut keys: Vec<&str> = a.extra.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, vec!["identity", "mcp_url", "method", "provider"]);
        assert_eq!(
            identity_of(a),
            (Some("w1:u1".into()), Some("Acme · a@b.c".into()))
        );
        assert_eq!(
            existing_account(&c, "linear", None, "https://mcp.example.com/mcp", "w1:u1").as_deref(),
            Some("work_linear")
        );
    }

    #[test]
    fn roster_me() {
        let id = Identity {
            id: "u1".into(),
            label: "a@b.c".into(),
            email: Some("a@b.c".into()),
            name: Some("Ada".into()),
        };
        let start = "accounts: {}\n";
        let c = apply(start, &roster_ops(&cfg(start), "linear", "a@b.c", &id));
        assert!(c.people[0].me);
        assert_eq!(c.people[0].linear.as_deref(), Some("a@b.c"));
        assert!(roster_ops(&cfg("people:\n  - {handle: bob}\n"), "linear", "x", &id).is_empty());
        assert!(roster_ops(&c, "linear", "a@b.c", &id).is_empty());
        assert!(roster_ops(&c, "gcal", "x", &id).is_empty());
    }

    #[test]
    fn roster_me_atlassian_account_id() {
        let id = Identity {
            id: "5b10a2844c20165700ede21g".into(),
            label: "a@b.c".into(),
            email: Some("a@b.c".into()),
            name: Some("Ada".into()),
        };
        assert_eq!(oauth_roster_value("jira", &id), Some(id.id.as_str()));
        assert_eq!(oauth_roster_value("linear", &id), Some("a@b.c"));
        assert_eq!(oauth_roster_value("gcal", &id), None);
        let start =
            "people:\n  - {handle: me, me: true, linear: a@b.c, group: VMS}\n  - {handle: bob}\n";
        let c = apply(start, &roster_ops(&cfg(start), "jira", &id.id, &id));
        assert_eq!(c.people[0].atlassian.as_deref(), Some(id.id.as_str()));
        assert_eq!(c.people[0].linear.as_deref(), Some("a@b.c"));
        assert_eq!(c.people[0].group.as_deref(), Some("VMS"));
        assert_eq!(c.people[1].handle, "bob");
        assert!(roster_ops(&c, "jira", "other", &id).is_empty());
    }

    #[test]
    fn roster_me_notion_user_id() {
        let id = Identity {
            id: "9c29afa0-79ae:338d872b-594c".into(),
            label: "Acme · a@b.c".into(),
            email: Some("a@b.c".into()),
            name: Some("Ada".into()),
        };
        assert_eq!(oauth_roster_value("notion", &id), Some("338d872b-594c"));
        let start = "people:\n  - {handle: me, me: true, linear: a@b.c}\n";
        let c = apply(
            start,
            &roster_ops(&cfg(start), "notion", "338d872b-594c", &id),
        );
        assert_eq!(c.people[0].notion.as_deref(), Some("338d872b-594c"));
        assert_eq!(c.people[0].linear.as_deref(), Some("a@b.c"));
        assert!(roster_ops(&c, "notion", "other", &id).is_empty());
    }
}
