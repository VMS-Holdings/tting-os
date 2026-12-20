//! 연결(`connections`)이 없던 설정을 옮긴다. 비밀을 새 자리에 써 다시 읽어 본 뒤 설정을 바꾸고, 그다음에 옛 자리를 지운다.
//! 어디서 끊겨도 다음 시작 때 이어서 끝난다. 토큰이 그대로라 다시 로그인하지 않는다.

use std::collections::BTreeMap;

use serde_yaml::{Mapping, Value as Yaml};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{AccountConfig, Config, EditOp, Paths};
use tting_task_manager_secrets::{SecretStore, SecretString};

use crate::flow::granted;
use crate::names;
use crate::oauth::TokenBundle;
use crate::providers::{self, Method};
use crate::store::{self, OAUTH, Owner, extra};

/// 계정에서 연결로 옮기는 설정 키. `login` 은 옛 묶음 표시라 버린다.
const MOVED: [&str; 5] = ["provider", "method", "identity", "username", "login"];

/// 옮긴 연결의 키. 옮길 것이 없으면 빈 목록.
pub async fn run(
    paths: &Paths,
    secrets: &dyn SecretStore,
    default_name: impl Fn(&Config, &str, &str) -> String,
) -> AppResult<Vec<String>> {
    let mut moved = Vec::new();
    loop {
        let cfg = tting_task_manager_config::load(paths)?;
        clean_up(&cfg, secrets).await?;
        let Some((key, members)) = next_group(&cfg) else {
            return Ok(moved);
        };
        move_group(paths, &cfg, secrets, &key, &members, &default_name).await?;
        moved.push(key);
    }
}

/// 연결이 없는 계정 묶음 하나. 묶음의 키는 앞장 계정 이름이다.
fn next_group(cfg: &Config) -> Option<(String, Vec<String>)> {
    let loose = |n: &&String| {
        let a = &cfg.accounts[*n];
        extra(a, "connection").is_none()
            && extra(a, "provider").is_some_and(|p| p != providers::TTING)
    };
    let first = cfg.accounts.keys().find(loose)?;
    let Some(login) = extra(&cfg.accounts[first], "login") else {
        return Some((first.clone(), vec![first.clone()]));
    };
    let members: Vec<String> = cfg
        .accounts
        .keys()
        .filter(loose)
        .filter(|n| extra(&cfg.accounts[*n], "login").as_deref() == Some(&login))
        .cloned()
        .collect();
    let key = members
        .iter()
        .find(|m| **m == login)
        .unwrap_or(&members[0])
        .clone();
    Some((key, members))
}

/// 설정은 옮겼는데 옛 비밀이 남아 있으면 지운다.
async fn clean_up(cfg: &Config, secrets: &dyn SecretStore) -> AppResult<()> {
    let left = secrets.list("accounts/").await?;
    for (name, _) in cfg
        .accounts
        .iter()
        .filter(|(n, _)| cfg.connection_of(n).is_some())
    {
        let prefix = format!("accounts/{}/", name.to_ascii_lowercase());
        for key in left.iter().filter(|k| k.as_str().starts_with(&prefix)) {
            secrets.delete(key).await?;
        }
    }
    Ok(())
}

/// 같은 로그인으로 만든 계정은 토큰 사본을 하나씩 들고 있었다. 살아 있고 가장 늦게 갱신된 것을 쓴다.
fn best(bundles: &BTreeMap<&String, TokenBundle>) -> Option<TokenBundle> {
    bundles
        .values()
        .max_by_key(|b| (!b.needs_reauth, b.refresh_token.is_some(), b.expires()))
        .cloned()
}

async fn put(secrets: &dyn SecretStore, to: &Owner, kind: &str, v: SecretString) -> AppResult<()> {
    let key = to.key(kind)?;
    secrets.set(&key, v.clone()).await?;
    let back = secrets.get(&key).await?;
    if back.as_ref().map(SecretString::expose) != Some(v.expose()) {
        return Err(AppError::unavailable(format!(
            "{key}: secret store did not keep the value"
        )));
    }
    Ok(())
}

async fn move_group(
    paths: &Paths,
    cfg: &Config,
    secrets: &dyn SecretStore,
    key: &str,
    members: &[String],
    default_name: &impl Fn(&Config, &str, &str) -> String,
) -> AppResult<()> {
    let lead = &cfg.accounts[key];
    let provider = extra(lead, "provider").unwrap_or_default();
    let (setup, method) = match extra(lead, "method").as_deref() {
        Some("password") => (
            providers::APP_PASSWORD,
            Method::AppPassword.as_str().to_string(),
        ),
        Some("api_key") => (providers::API_KEY, Method::ApiKey.as_str().to_string()),
        m => (providers::OAUTH, m.unwrap_or_default().to_string()),
    };
    let to = Owner::connection(key);
    let mut bundles = BTreeMap::new();
    for m in members {
        let from = Owner::account(&m.to_ascii_lowercase());
        if let Some(b) = store::load_bundle(secrets, &from).await? {
            bundles.insert(m, b);
        }
        for kind in store::KINDS.iter().filter(|k| **k != OAUTH) {
            if let Some(v) = secrets.get(&from.key(kind)?).await? {
                put(secrets, &to, kind, v).await?;
            }
        }
    }
    let bundle = best(&bundles);
    if let Some(b) = &bundle {
        put(secrets, &to, OAUTH, SecretString::new(b.to_json())).await?;
    }

    let mut c = Mapping::new();
    let label = store::identity_of(lead.extra.get("identity"))
        .1
        .unwrap_or_default();
    c.insert("name".into(), default_name(cfg, &provider, &label).into());
    c.insert("provider".into(), provider.as_str().into());
    c.insert("setup".into(), setup.into());
    c.insert("method".into(), method.into());
    for k in ["username", "identity"] {
        if let Some(v) = lead.extra.get(k) {
            c.insert(k.into(), v.clone());
        }
    }
    let mut ops = vec![EditOp::set(&["connections", key], Yaml::Mapping(c))];
    for m in members {
        let a = &cfg.accounts[m];
        // 쓰기는 이 계정의 일에 필요한 스코프를 실제로 받아 둔 때만 이어 간다.
        let scopes = providers::endpoint(&provider, &a.source).map(|e| {
            (
                e.caps.iter().any(|(c, _)| c.writes()),
                providers::scopes(e.caps, true),
            )
        });
        let (can, need) = scopes.unwrap_or((a.source.is_empty(), vec![]));
        let on = match bundles.get(m) {
            Some(b) => b.write && granted(&b.scope, &need),
            None => store::writable(a),
        };
        ops.push(EditOp::set(
            &["accounts", m.as_str()],
            Yaml::Mapping(entry(a, key, can && on)?),
        ));
    }
    tting_task_manager_config::edit_config_file(paths, None, &ops)?;
    tracing::info!(
        connection = key,
        accounts = members.len(),
        "account moved to a connection"
    );
    Ok(())
}

/// 옮긴 계정 설정. 연결로 간 값만 빼고 사용자가 더한 값은 그대로 둔다.
fn entry(a: &AccountConfig, key: &str, write: bool) -> AppResult<Mapping> {
    let old = serde_yaml::to_value(a).map_err(AppError::internal)?;
    let mut m = Mapping::new();
    for (k, v) in old.as_mapping().into_iter().flatten() {
        let gone = k
            .as_str()
            .is_some_and(|k| MOVED.contains(&k) || k == "write");
        let empty =
            v.is_null() || v.as_str() == Some("") || v.as_sequence().is_some_and(Vec::is_empty);
        if !gone && !empty {
            m.insert(k.clone(), v.clone());
        }
    }
    m.insert("connection".into(), key.into());
    if write {
        m.insert("write".into(), true.into());
    }
    Ok(m)
}

/// 옮긴 연결의 처음 이름: 제공자 이름. 사용자 지정 MCP 와 주소를 넣는 서버는 사람 표시에 든 호스트.
pub fn default_name(cfg: &Config, provider_name: &str, provider: &str, label: &str) -> String {
    let host = label.rsplit(" · ").next().unwrap_or_default();
    let base = match provider {
        providers::CUSTOM | "imap" | "caldav" if !host.is_empty() => host,
        _ => provider_name,
    };
    names::unused(cfg, base)
}
