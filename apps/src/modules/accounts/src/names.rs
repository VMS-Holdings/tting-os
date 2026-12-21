//! 연결 이름: 화면과 AI 가 연결을 부르는 말. 원문 · 설정에는 바뀌지 않는 키를 쓰고, 보일 때만 이름으로 바꾼다.

use std::sync::Arc;

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::{AccountConfig, Config, ConnectionConfig};
use tting_task_manager_mcp::ResultHook;
use tting_task_manager_runtime::Ctx;

pub const NAME_MAX: usize = 20;
pub const NOTE_MAX: usize = 200;

/// 겹침은 공백 · 대소문자를 무시하고 본다.
fn folded(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

fn taken(cfg: &Config, name: &str, except: Option<&str>) -> bool {
    let want = folded(name);
    cfg.connections
        .iter()
        .any(|(k, c)| Some(k.as_str()) != except && folded(&c.name) == want)
}

/// 사용자가 넣은 이름. `except` 는 이름을 바꾸는 연결의 키.
pub fn check(cfg: &Config, name: &str, except: Option<&str>) -> AppResult<String> {
    let name = name.trim();
    let count = name.chars().count();
    if folded(name).is_empty() || count > NAME_MAX || name.chars().any(char::is_control) {
        return Err(AppError::invalid(format!(
            "connection name must be 1..={NAME_MAX} characters"
        ))
        .keyed("server.error.connection_name_invalid", "max", NAME_MAX));
    }
    if taken(cfg, name, except) {
        return Err(
            AppError::conflict(format!("connection name already used: {name}")).keyed(
                "server.error.connection_name_taken",
                "name",
                name,
            ),
        );
    }
    Ok(name.to_string())
}

pub fn check_note(note: &str) -> AppResult<Option<String>> {
    let note = note.trim();
    if note.chars().count() > NOTE_MAX {
        return Err(
            AppError::invalid(format!("note must be up to {NOTE_MAX} characters")).keyed(
                "server.error.connection_note_invalid",
                "max",
                NOTE_MAX,
            ),
        );
    }
    Ok((!note.is_empty()).then(|| note.to_string()))
}

/// `base`, 겹치면 `base 2`, `base 3` …
pub fn unused(cfg: &Config, base: &str) -> String {
    let base = base.trim();
    (1..)
        .map(|n| {
            let tail = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let head: String = base.chars().take(NAME_MAX - tail.chars().count()).collect();
            format!("{}{tail}", head.trim_end())
        })
        .find(|n| !taken(cfg, n, None))
        .expect("endless candidates")
}

/// 서비스 이름. 그 서비스의 계정이 이미 있으면 워크스페이스나 사람을 덧붙인다 (`Linear` → `Linear Acme`).
pub fn for_account(cfg: &Config, service: &str, identity: &str) -> String {
    if !taken(cfg, service, None) {
        return unused(cfg, service);
    }
    let whose = identity.split(" · ").next().unwrap_or_default();
    let whose = whose.split('@').next().unwrap_or_default().trim();
    unused(cfg, &format!("{service} {whose}"))
}

/// 계정이 화면 · 도구에 보이는 이름.
pub fn of_account(cfg: &Config, account: &str) -> String {
    cfg.connection_of(account)
        .map(|(_, c)| c.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| account.to_string())
}

fn find<'a>(cfg: &'a Config, name: &str) -> Option<(&'a String, &'a ConnectionConfig)> {
    let want = folded(name);
    cfg.connections
        .iter()
        .find(|(_, c)| folded(&c.name) == want)
        .or_else(|| cfg.connections.get_key_value(name.trim()))
}

/// 이름(또는 내부 키 · 계정 이름)으로 `usable` 계정을 고른다. 없으면 고를 수 있는 이름을 오류에 같이 준다.
pub fn pick<'a>(
    cfg: &'a Config,
    name: &str,
    usable: impl Fn(&str, &AccountConfig) -> bool,
) -> AppResult<(&'a String, &'a AccountConfig)> {
    let key = find(cfg, name).map(|(k, _)| k.as_str());
    let hit = cfg.accounts.iter().find(|(n, a)| {
        let mine = match key {
            Some(k) => cfg.connection_of(n).is_some_and(|(x, _)| x == k),
            None => n.as_str() == name.trim(),
        };
        mine && usable(n, a)
    });
    hit.ok_or_else(|| {
        let mut names: Vec<String> = cfg
            .accounts
            .iter()
            .filter(|(n, a)| usable(n, a))
            .map(|(n, _)| of_account(cfg, n))
            .collect();
        names.dedup();
        let names = if names.is_empty() {
            "-".to_string()
        } else {
            names.join(", ")
        };
        AppError::not_found(format!(
            "no connection named {name}; choose one of: {names}"
        ))
        .with_key(
            "server.error.connection_not_found",
            vars(&[("name", name), ("names", &names)]),
        )
    })
}

/// 이 소스를 연결했는가.
pub fn connected(cfg: &Config, source: &str) -> bool {
    cfg.accounts.values().any(|a| a.source == source)
}

/// 연결 이름으로 고른 이 소스의 계정. 하나뿐이면 이름을 비워도 된다.
pub fn of_source(cfg: &Config, source: &str, name: Option<&str>) -> AppResult<String> {
    if let Some(n) = name {
        return Ok(pick(cfg, n, |_, a| a.source == source)?.0.clone());
    }
    let mut mine = cfg.accounts.iter().filter(|(_, a)| a.source == source);
    let first = mine
        .next()
        .ok_or_else(|| crate::client::not_connected(source))?;
    if mine.next().is_some() {
        // 다른 곳을 읽거나 거기로 보내지 않게 고르게 한다
        pick(cfg, "", |_, a| a.source == source)?;
    }
    Ok(first.0.clone())
}

/// 도구 결과의 `account` 값(내부 키)을 이름으로 바꾼다.
pub fn relabel(cfg: &Config, v: &mut Value) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(|x| relabel(cfg, x)),
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                match x {
                    Value::String(s) if k == "account" && cfg.accounts.contains_key(s) => {
                        *s = of_account(cfg, s);
                    }
                    x => relabel(cfg, x),
                }
            }
        }
        _ => {}
    }
}

/// MCP 서버가 결과를 내보낼 때 거는 [`relabel`].
pub fn hook(ctx: &Arc<Ctx>) -> ResultHook {
    let ctx = ctx.clone();
    Arc::new(move |v| relabel(&ctx.config(), v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        tting_task_manager_config::parse(
            "connections:\n  naver_jin: {name: 개인, provider: naver, setup: app_password, username: jin}\n  g1: {name: My Work, provider: google, setup: oauth}\naccounts:\n  w_imap: {source: imap, connection: naver_jin}\n  w_caldav: {source: caldav, connection: naver_jin}\n  w_gcal: {source: gcal, connection: g1}\n  tting: {provider: tting}\n",
        )
        .unwrap()
    }

    #[test]
    fn names_are_unique_and_short() {
        let c = cfg();
        assert_eq!(check(&c, " 회사 ", None).unwrap(), "회사");
        assert_eq!(
            check(&c, "my  WORK", None).unwrap_err().key(),
            Some("server.error.connection_name_taken")
        );
        assert!(
            check(&c, "my work", Some("g1")).is_ok(),
            "자기 이름은 겹침이 아니다"
        );
        assert!(check(&c, &"가".repeat(20), None).is_ok());
        for bad in [
            "",
            "  ",
            "a\nb",
            "가가가가가가가가가가가가가가가가가가가가가",
        ] {
            assert_eq!(
                check(&c, bad, None).unwrap_err().key(),
                Some("server.error.connection_name_invalid")
            );
        }
        assert_eq!(unused(&c, "Notion"), "Notion");
        assert_eq!(unused(&c, "개인"), "개인 2");
        assert_eq!(unused(&c, &"x".repeat(40)).chars().count(), NAME_MAX);
    }

    #[test]
    fn a_second_account_is_named_after_its_workspace() {
        let c: Config =
            tting_task_manager_config::parse("connections: {a: {name: Linear, provider: linear}}")
                .unwrap();
        assert_eq!(for_account(&c, "Notion", "Acme · a@x.io"), "Notion");
        assert_eq!(for_account(&c, "Linear", "Acme · a@x.io"), "Linear Acme");
        assert_eq!(for_account(&c, "Linear", "alex@x.io"), "Linear alex");
        assert_eq!(
            for_account(&c, "Linear", "Very Long Workspace Name · a@x.io"),
            "Linear Very Long Wor"
        );
        assert_eq!(for_account(&c, "Linear", ""), "Linear 2");
    }

    #[test]
    fn pick_by_name_lists_choices() {
        let c = cfg();
        let cal = |_: &str, a: &AccountConfig| ["caldav", "gcal"].contains(&a.source.as_str());
        assert_eq!(pick(&c, "개인", cal).unwrap().0, "w_caldav");
        assert_eq!(pick(&c, "mywork", cal).unwrap().0, "w_gcal");
        assert_eq!(pick(&c, "naver_jin", cal).unwrap().0, "w_caldav");
        assert_eq!(pick(&c, "w_caldav", cal).unwrap().0, "w_caldav");
        let e = pick(&c, "회사", cal).unwrap_err();
        assert!(
            e.text().contains("개인") && e.text().contains("My Work"),
            "{e}"
        );
        assert!(pick(&c, "w_imap", cal).is_err());
    }

    #[test]
    fn results_show_names() {
        let mut v = serde_json::json!({"items": [{"account": "w_imap", "meta": {"account": "w_gcal"}}, {"account": "else"}]});
        relabel(&cfg(), &mut v);
        assert_eq!(v["items"][0]["account"], "개인");
        assert_eq!(v["items"][0]["meta"]["account"], "My Work");
        assert_eq!(v["items"][1]["account"], "else");
    }
}
