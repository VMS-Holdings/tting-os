//! 계정 저장: 연결마다 하나인 비밀(키 저장소 `connections/<키>/*`)과 config.yml `connections` · `accounts`.
//! 연결이 없는 계정(tting 로그인)의 비밀은 `accounts/<계정>/*` 에 둔다.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_yaml::{Mapping, Value as Yaml};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{AccountConfig, Config, EditOp, Paths};
use tting_task_manager_secrets::{SecretKey, SecretStore, SecretString};

use crate::names;
use crate::oauth::TokenBundle;
use crate::providers;

const SLUG_MAX: usize = 20;
const CONNECTIONS: &str = "connections";
const ACCOUNTS: &str = "accounts";
pub const TASK: &str = "task";

/// 비밀 종류: 브라우저 로그인 토큰 묶음 · 앞선 버전의 API 키 · 비밀번호 · 캘린더 주소.
pub(crate) const OAUTH: &str = "oauth";
pub(crate) const TOKEN: &str = "token";
pub(crate) const PASSWORD: &str = "password";
pub(crate) const URL: &str = "url";
pub(crate) const KINDS: [&str; 4] = [OAUTH, TOKEN, PASSWORD, URL];

/// 비밀이 있는 자리 하나. 같은 연결의 계정들은 자리가 같다.
#[derive(Debug, Clone)]
pub struct Owner {
    base: String,
    /// 알림 · 오류에 보이는 이름
    pub label: String,
}

impl Owner {
    /// 설정에서 이 계정의 비밀이 있는 자리.
    pub fn of(cfg: &Config, account: &str) -> Self {
        let account = account.trim().to_ascii_lowercase();
        match cfg.connection_of(&account) {
            Some((key, _)) => Self {
                label: names::of_account(cfg, &account),
                ..Self::connection(key)
            },
            None => Self::account(&account),
        }
    }

    pub fn connection(key: &str) -> Self {
        Self {
            base: format!("{CONNECTIONS}/{key}"),
            label: key.into(),
        }
    }

    pub fn account(name: &str) -> Self {
        Self {
            base: format!("{ACCOUNTS}/{name}"),
            label: name.into(),
        }
    }

    pub(crate) fn base(&self) -> &str {
        &self.base
    }

    /// 연결의 키, 연결이 없으면 계정 이름
    pub(crate) fn name(&self) -> &str {
        self.base.split_once('/').map_or(&self.base, |(_, n)| n)
    }

    pub(crate) fn key(&self, kind: &str) -> AppResult<SecretKey> {
        SecretKey::parse(&format!("{}/{kind}", self.base))
    }
}

pub fn client_secret_key(provider: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&format!("oauth_clients/{provider}/secret"))
}

pub async fn load_bundle(s: &dyn SecretStore, o: &Owner) -> AppResult<Option<TokenBundle>> {
    Ok(s.get(&o.key(OAUTH)?)
        .await?
        .and_then(|v| TokenBundle::parse(v.expose())))
}

pub async fn save_bundle(s: &dyn SecretStore, o: &Owner, b: &TokenBundle) -> AppResult<()> {
    s.set(&o.key(OAUTH)?, SecretString::new(b.to_json())).await
}

async fn load(s: &dyn SecretStore, o: &Owner, kind: &str) -> AppResult<Option<SecretString>> {
    Ok(s.get(&o.key(kind)?).await?.filter(|v| !v.is_empty()))
}

/// 앞선 버전에서 붙여 넣은 API 키.
pub async fn load_token(s: &dyn SecretStore, o: &Owner) -> AppResult<Option<SecretString>> {
    load(s, o, TOKEN).await
}

/// 사용자가 넣은 비밀번호나 캘린더 주소. 한 연결에는 하나뿐이다.
pub async fn load_secret(s: &dyn SecretStore, o: &Owner) -> AppResult<Option<SecretString>> {
    match load(s, o, PASSWORD).await? {
        Some(v) => Ok(Some(v)),
        None => load(s, o, URL).await,
    }
}

/// API 키 · 비밀번호 · 캘린더 주소 가운데 하나가 있는가.
pub(crate) async fn has_login(s: &dyn SecretStore, o: &Owner) -> AppResult<bool> {
    Ok(load_token(s, o).await?.is_some() || load_secret(s, o).await?.is_some())
}

pub async fn delete_secrets(s: &dyn SecretStore, o: &Owner) -> AppResult<()> {
    for kind in KINDS {
        s.delete(&o.key(kind)?).await?;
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

pub fn identity_of(v: Option<&Yaml>) -> (Option<String>, Option<String>) {
    match v {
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

/// 이 계정으로 바깥에 써도 되는가. 사용자가 계정마다 켠다.
pub fn writable(a: &AccountConfig) -> bool {
    a.extra.get("write").and_then(Yaml::as_bool) == Some(true)
}

/// 사용자가 쓰기를 켜거나 끈 적이 있다. 끈 계정은 다시 연결해도 끈 채로 둔다.
pub fn write_decided(a: &AccountConfig) -> bool {
    a.extra.contains_key("write")
}

/// 새 계정이 켠 채로 시작할 것. 연결을 추가하는 창의 체크박스가 정하고, 정하지 않으면 모두 켠다.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default)]
pub struct Start {
    pub task: bool,
    pub write: bool,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            task: true,
            write: true,
        }
    }
}

/// 쓸 수 있는 계정의 쓰기를 정한다. 사용자가 정한 계정은 그대로 둔다.
pub(crate) fn start_write(
    cfg: &Config,
    account: &str,
    caps: &[providers::CapScopes],
    start: Start,
) -> Option<EditOp> {
    let can = caps.iter().any(|(c, _)| c.writes());
    let decided = cfg.accounts.get(account).is_some_and(write_decided);
    (can && !decided).then(|| EditOp::set(&[ACCOUNTS, account, "write"], start.write))
}

/// 새 계정을 Task MCP 로 켠다. 끈 계정은 설정에 남는 값이 없어, 이미 있던 계정은 건드리지 않는다.
pub(crate) fn start_task(
    cfg: &Config,
    account: &str,
    source: Option<&str>,
    start: Start,
) -> Option<EditOp> {
    let can = source.is_some_and(providers::task_source);
    (can && start.task && !cfg.accounts.contains_key(account))
        .then(|| EditOp::set(&[ACCOUNTS, account, TASK], true))
}

pub fn is_task(a: &AccountConfig) -> bool {
    a.extra.get(TASK).and_then(Yaml::as_bool) == Some(true) && providers::task_source(&a.source)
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

/// 새 이름 `<stem>` → `<stem>_<사람>` → `<stem>_<사람>_2` …
fn new_name(stem: &str, id: &Identity, taken: impl Fn(&str) -> bool) -> String {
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
        .find(|c| !taken(c))
        .unwrap_or_else(|| {
            format!(
                "{with}_{}",
                tting_task_manager_base::ids::new_id().to_lowercase()
            )
        })
}

pub(crate) fn identity_yaml(id: &Identity) -> Yaml {
    let mut m = Mapping::new();
    m.insert("id".into(), id.id.as_str().into());
    m.insert("label".into(), id.label.as_str().into());
    Yaml::Mapping(m)
}

/// 끝점 하나의 계정 설정.
pub(crate) struct AccountEntry<'a> {
    pub source: Option<&'a str>,
    pub mcp_url: Option<&'a str>,
    pub server: Option<&'a str>,
    /// 연결의 아이디와 다른 것만.
    pub username: Option<&'a str>,
}

/// 연결 하나를 저장할 때 쓰는 값.
pub(crate) struct Save<'a> {
    pub provider: &'a str,
    pub setup: &'a str,
    pub method: &'a str,
    pub username: Option<&'a str>,
    pub identity: &'a Identity,
    pub vault: Option<&'a str>,
    pub name: Option<&'a str>,
    /// 이름을 안 정했을 때
    pub default_name: String,
    pub note: Option<&'a str>,
    pub accounts: Vec<AccountEntry<'a>>,
}

/// 이미 이 사람으로 연결한 것. API 키로 만든 연결은 브라우저 로그인이나 개인 토큰이 이어받는다. 사용자 지정 MCP 는 주소까지 같아야 한다.
pub(crate) fn existing_connection(
    cfg: &Config,
    provider: &str,
    setup: &str,
    mcp_url: Option<&str>,
    id: &str,
) -> Option<String> {
    let same_setup = |s: Option<&str>| {
        let takes_over = matches!(setup, providers::OAUTH | providers::PERSONAL_TOKEN);
        s == Some(setup) || (takes_over && s == Some(providers::API_KEY))
    };
    cfg.connections
        .iter()
        .find(|(k, c)| {
            c.provider == provider
                && same_setup(c.setup.as_deref())
                && identity_of(c.identity.as_ref()).0.as_deref() == Some(id)
                && mcp_url.is_none_or(|u| {
                    cfg.accounts_of(k)
                        .iter()
                        .any(|a| extra(&cfg.accounts[*a], "mcp_url").as_deref() == Some(u))
                })
        })
        .map(|(k, _)| k.clone())
}

/// 로그인한 계정을 둘 연결과, 이미 있던 연결인지. 다시 연결하는 연결(`again`) 말고 다른 연결에
/// 같은 계정이 있으면 두 줄이 되므로 거절한다.
pub(crate) fn connection_for(
    cfg: &Config,
    provider: &str,
    setup: &str,
    mcp_url: Option<&str>,
    identity: &Identity,
    again: Option<&str>,
) -> AppResult<(String, bool)> {
    match (
        again,
        existing_connection(cfg, provider, setup, mcp_url, &identity.id),
    ) {
        (Some(a), Some(b)) if a != b => {
            let mut vars = serde_json::Map::new();
            vars.insert("identity".into(), identity.label.clone().into());
            vars.insert("name".into(), cfg.connections[&b].name.clone().into());
            Err(
                AppError::conflict(format!("{provider}: already connected as {b}"))
                    .with_key("server.error.account_already_connected", vars),
            )
        }
        (Some(a), _) => Ok((a.to_string(), false)),
        (None, Some(b)) => Ok((b, true)),
        (None, None) => Ok((new_connection_key(cfg, provider, identity), false)),
    }
}

pub(crate) fn new_connection_key(cfg: &Config, provider: &str, id: &Identity) -> String {
    new_name(provider, id, |c| cfg.connections.contains_key(c))
}

fn put(m: &mut Mapping, k: &str, v: Option<&str>) {
    if let Some(v) = v.filter(|v| !v.is_empty()) {
        m.insert(k.into(), v.into());
    }
}

/// 연결과 그 계정을 쓰는 편집. 있던 연결이면 바뀐 값과 없는 끝점만 더한다. 계정 이름을 끝점 순서로 돌려준다.
pub(crate) fn save_ops(cfg: &Config, key: &str, s: &Save<'_>) -> (Vec<EditOp>, Vec<String>) {
    let mut ops = Vec::new();
    if cfg.connections.contains_key(key) {
        let mut fields = vec![
            ("setup", Yaml::from(s.setup)),
            ("method", Yaml::from(s.method)),
            ("identity", identity_yaml(s.identity)),
        ];
        for (k, v) in [("username", s.username), ("name", s.name), ("note", s.note)] {
            fields.extend(v.map(|v| (k, Yaml::from(v))));
        }
        ops.extend(
            fields
                .into_iter()
                .map(|(k, v)| EditOp::set(&[CONNECTIONS, key, k], v)),
        );
    } else {
        let mut m = Mapping::new();
        put(&mut m, "name", Some(s.name.unwrap_or(&s.default_name)));
        put(&mut m, "note", s.note);
        put(&mut m, "provider", Some(s.provider));
        put(&mut m, "setup", Some(s.setup));
        put(&mut m, "method", Some(s.method));
        put(&mut m, "username", s.username);
        m.insert("identity".into(), identity_yaml(s.identity));
        ops.push(EditOp::set(&[CONNECTIONS, key], Yaml::Mapping(m)));
    }
    let mine = cfg.accounts_of(key);
    let mut accounts: Vec<String> = Vec::new();
    for e in &s.accounts {
        let same = |n: &&&String| {
            e.source.is_none() || cfg.accounts[**n].source == e.source.unwrap_or_default()
        };
        if let Some(n) = mine.iter().find(same) {
            for (k, v) in [("server", e.server), ("mcp_url", e.mcp_url)] {
                ops.extend(v.map(|v| EditOp::set(&[ACCOUNTS, n.as_str(), k], v)));
            }
            let path = [ACCOUNTS, n.as_str(), "username"];
            let had = extra(&cfg.accounts[*n], "username") != cfg.connections[key].username;
            match e.username {
                Some(u) => ops.push(EditOp::set(&path, u)),
                None if had => ops.push(EditOp::delete(&path)),
                None => {}
            }
            accounts.push((*n).clone());
            continue;
        }
        let stem = match (e.source, s.vault) {
            (Some(x), Some(v)) => format!("{v}_{x}"),
            (Some(x), None) => x.to_string(),
            (None, _) => mcp_stem(e.mcp_url.unwrap_or_default()),
        };
        let name = new_name(&stem, s.identity, |c| {
            cfg.accounts.contains_key(c) || accounts.iter().any(|a| a == c)
        });
        let mut m = Mapping::new();
        put(&mut m, "source", e.source);
        put(&mut m, "connection", Some(key));
        put(&mut m, "vault", s.vault);
        put(&mut m, "mcp_url", e.mcp_url);
        put(&mut m, "server", e.server);
        put(&mut m, "username", e.username);
        ops.push(EditOp::set(&[ACCOUNTS, name.as_str()], Yaml::Mapping(m)));
        accounts.push(name);
    }
    (ops, accounts)
}

/// 같은 계정이 든 연결들을 하나로 합치는 편집과 지울 연결. Task MCP 를 켠 쪽을, 없으면 키가 앞선
/// 쪽을 남기고 지울 쪽 계정에만 있던 설정은 남길 쪽으로 옮긴다.
pub(crate) fn merge_duplicates(cfg: &Config) -> (Vec<EditOp>, Vec<String>) {
    let mut groups: BTreeMap<(&str, &str, String, Vec<String>), Vec<&String>> = BTreeMap::new();
    for (k, c) in &cfg.connections {
        let Some(id) = identity_of(c.identity.as_ref()).0 else {
            continue;
        };
        let mut urls: Vec<String> = cfg
            .accounts_of(k)
            .iter()
            .filter(|_| c.provider == providers::CUSTOM)
            .filter_map(|a| extra(&cfg.accounts[*a], "mcp_url"))
            .collect();
        urls.sort();
        let setup = c.setup.as_deref().unwrap_or_default();
        groups
            .entry((c.provider.as_str(), setup, id, urls))
            .or_default()
            .push(k);
    }
    let tasks = |k: &str| {
        cfg.accounts_of(k)
            .iter()
            .any(|a| is_task(&cfg.accounts[*a]))
    };
    let (mut ops, mut gone) = (Vec::new(), Vec::new());
    for keys in groups.into_values().filter(|g| g.len() > 1) {
        let keep = *keys.iter().find(|k| tasks(k)).unwrap_or(&keys[0]);
        let mine = cfg.accounts_of(keep);
        for dup in keys.into_iter().filter(|k| *k != keep) {
            for a in cfg.accounts_of(dup) {
                let old = &cfg.accounts[a];
                let Some(m) = mine.iter().find(|m| cfg.accounts[**m].source == old.source) else {
                    ops.push(EditOp::set(
                        &[ACCOUNTS, a.as_str(), "connection"],
                        keep.as_str(),
                    ));
                    continue;
                };
                let kept = &cfg.accounts[*m];
                for (f, v) in &old.extra {
                    if f != "connection" && !kept.extra.contains_key(f) {
                        ops.push(EditOp::set(&[ACCOUNTS, m.as_str(), f.as_str()], v.clone()));
                    }
                }
                ops.push(EditOp::delete(&[ACCOUNTS, a.as_str()]));
            }
            ops.push(EditOp::delete(&[CONNECTIONS, dup.as_str()]));
            gone.push(dup.clone());
        }
    }
    (ops, gone)
}

/// 주소가 정해진 끝점이 카탈로그에 새로 생겼을 때, 있던 연결에 그 계정을 더하는 편집.
pub(crate) fn missing_accounts(cfg: &Config) -> Vec<EditOp> {
    let mut ops = Vec::new();
    let mut named: Vec<String> = Vec::new();
    for (key, c) in &cfg.connections {
        let mine = cfg.accounts_of(key);
        let setup = providers::provider(&c.provider)
            .and_then(|p| p.setup(c.setup.as_deref()))
            .ok()
            .filter(|_| !mine.is_empty());
        let Some(setup) = setup else { continue };
        let vault = mine.iter().find_map(|n| cfg.accounts[*n].vault.as_deref());
        for e in setup.endpoints {
            let (Some(source), Some(server)) = (e.source, e.transport.server()) else {
                continue;
            };
            if mine.iter().any(|n| cfg.accounts[*n].source == source) {
                continue;
            }
            let stem = vault.map_or(source.to_string(), |v| format!("{v}_{source}"));
            let (id, label) = identity_of(c.identity.as_ref());
            let who = Identity {
                id: id.unwrap_or_default(),
                label: label.unwrap_or_default(),
                ..Default::default()
            };
            let name = new_name(&stem, &who, |n| {
                cfg.accounts.contains_key(n) || named.iter().any(|x| x == n)
            });
            let mut m = Mapping::new();
            put(&mut m, "source", Some(source));
            put(&mut m, "connection", Some(key));
            put(&mut m, "vault", vault);
            put(&mut m, "server", Some(server));
            ops.push(EditOp::set(&[ACCOUNTS, name.as_str()], Yaml::Mapping(m)));
            ops.extend(start_write(cfg, &name, e.caps, Start::default()));
            named.push(name);
        }
    }
    ops
}

fn mcp_stem(url: &str) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let h: String = host
        .split('.')
        .find(|p| !matches!(*p, "mcp" | "api" | "www"))
        .unwrap_or("custom")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("mcp_{h}")
}

/// 연결 없이 두는 계정 하나(tting 로그인). 있으면 사람만 바꾼다.
pub(crate) fn plain_account_ops(
    cfg: &Config,
    name: &str,
    provider: &str,
    method: &str,
    mcp_url: &str,
    id: &Identity,
) -> Vec<EditOp> {
    if cfg.accounts.contains_key(name) {
        return vec![EditOp::set(
            &[ACCOUNTS, name, "identity"],
            identity_yaml(id),
        )];
    }
    let mut m = Mapping::new();
    put(&mut m, "provider", Some(provider));
    put(&mut m, "method", Some(method));
    put(&mut m, "mcp_url", Some(mcp_url));
    m.insert("identity".into(), identity_yaml(id));
    vec![EditOp::set(&[ACCOUNTS, name], Yaml::Mapping(m))]
}

/// 연결과 그 계정을 지우는 편집. 마지막 계정까지 지우면 `accounts: {}` 로 둔다(빈 키는 null 이 되어 설정을 못 읽는다).
pub(crate) fn remove(
    paths: &Paths,
    cfg: &Config,
    connection: Option<&str>,
    accounts: &[String],
) -> AppResult<()> {
    let mut ops = Vec::new();
    if let Some(key) = connection {
        ops.push(match cfg.connections.len() {
            1 => EditOp::delete(&[CONNECTIONS]),
            _ => EditOp::delete(&[CONNECTIONS, key]),
        });
    }
    if !accounts.is_empty() && accounts.len() == cfg.accounts.len() {
        ops.push(EditOp::set(&[ACCOUNTS], Yaml::Mapping(Mapping::new())));
    } else {
        ops.extend(
            accounts
                .iter()
                .map(|n| EditOp::delete(&[ACCOUNTS, n.as_str()])),
        );
    }
    tting_task_manager_config::edit_config_file(paths, None, &ops).map(|_| ())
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

/// 브라우저로 로그인한 본인의 명부 값: Atlassian 은 계정 id, Notion · Slack 은 사용자 id(`워크스페이스:사용자` 의 뒤), GitHub 는 로그인 이름, 나머지는 이메일.
pub fn oauth_roster_value<'a>(source: &str, id: &'a Identity) -> Option<&'a str> {
    match roster_field(source)? {
        "atlassian" => Some(id.id.as_str()),
        "notion" | "slack" => id.id.rsplit(':').next(),
        "github" => Some(id.label.as_str()),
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

pub fn require_connection<'a>(
    cfg: &'a Config,
    key: &str,
) -> AppResult<&'a tting_task_manager_config::ConnectionConfig> {
    cfg.connections.get(key).ok_or_else(|| {
        AppError::not_found(format!("connection {key}")).keyed(
            "server.error.account_not_found",
            "account",
            key,
        )
    })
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
        tting_task_manager_config::parse(y).unwrap()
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
        tting_task_manager_config::edit_config_file(&paths, None, ops).unwrap();
        tting_task_manager_config::load(&paths).unwrap()
    }

    #[test]
    fn slugs_and_names() {
        assert_eq!(slug("Acme Corp · jo"), "acme_corp");
        assert_eq!(slug("me.dev@example.com"), "me_dev");
        let free = |_: &str| false;
        let acme = who("1", "Acme · a@b.c");
        assert_eq!(new_name("work_linear", &acme, free), "work_linear");
        let beta = who("2", "Beta · a@b.c");
        assert_eq!(
            new_name("work_linear", &beta, |n| n == "work_linear"),
            "work_linear_beta"
        );
        assert_eq!(mcp_stem("https://mcp.example.org/mcp"), "mcp_example");
    }

    fn save<'a>(id: &'a Identity, name: Option<&'a str>) -> Save<'a> {
        let entry = |source, server| AccountEntry {
            source: Some(source),
            mcp_url: None,
            server: Some(server),
            username: None,
        };
        Save {
            provider: "naver",
            setup: "app_password",
            method: "app_password",
            username: Some("jin"),
            identity: id,
            vault: Some("work"),
            name,
            default_name: "네이버".into(),
            note: None,
            accounts: vec![
                entry("imap", "imap.naver.com:993"),
                entry("caldav", "https://c"),
            ],
        }
    }

    #[test]
    fn connection_holds_shared_values_once() {
        let id = who("imap.naver.com:jin", "jin");
        for start in [
            "accounts: {}\n",
            "connections: {}\naccounts: {}\n",
            "language: en\n",
        ] {
            let cfg0 = cfg(start);
            let (ops, names) = save_ops(&cfg0, "naver_jin", &save(&id, None));
            assert_eq!(names, ["work_imap", "work_caldav"]);
            let c = apply(start, &ops);
            let a = &c.accounts["work_caldav"];
            assert_eq!(
                extra(a, "username").as_deref(),
                Some("jin"),
                "연결의 값을 계정에서 읽는다"
            );
            assert_eq!(names::of_account(&c, "work_imap"), "네이버");
            assert_eq!(c.accounts_of("naver_jin").len(), 2);
            assert_eq!(
                Owner::of(&c, "work_imap").key(PASSWORD).unwrap().as_str(),
                "connections/naver_jin/password"
            );
            assert_eq!(
                existing_connection(&c, "naver", "app_password", None, "imap.naver.com:jin")
                    .as_deref(),
                Some("naver_jin")
            );
            let (ops, again) = save_ops(&c, "naver_jin", &save(&id, Some("개인")));
            assert_eq!(again, names, "다시 연결해도 계정이 늘지 않는다");
            assert!(
                ops.iter()
                    .all(|o| matches!(o, EditOp::Set { path, .. } if path.len() == 3))
            );
        }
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
