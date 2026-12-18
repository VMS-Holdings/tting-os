//! Codex CLI 0.178.0 으로 확인한 규칙.

use std::path::{Path, PathBuf};

use super::toml_config::{self, McpView, SkillRule, SkillsView};
use serde::Deserialize;

use super::{
    Agent, Checked, Found, Homes, McpAuthCli, McpCli, McpEntry, McpStatus, Provider, Scope, Source,
    Transport, UserRoot, command_name, skill_dirs, url_host, user_skills,
};
use crate::usage::{self, LogSource};

/// Codex 가 스스로 만들어 두는 내장 스킬.
const SYSTEM_DIR: &str = ".system";
const BIN: &str = "codex";

pub(super) struct Codex;

fn config(h: &Homes) -> PathBuf {
    h.codex.join("config.toml")
}

fn sessions(h: &Homes) -> PathBuf {
    h.codex.join("sessions")
}

fn turned_off(rules: &[SkillRule], h: &Homes, name: &str, dir: &Path) -> bool {
    rules.iter().filter(|r| r.enabled == Some(false)).any(|r| {
        let by_path = r.path.as_deref().map(|p| h.expand(p));
        r.name.as_deref() == Some(name)
            || by_path.is_some_and(|p| p == dir || p == dir.join(crate::folder::SKILL_FILE))
    })
}

fn log_files(h: &Homes) -> Vec<PathBuf> {
    walkdir::WalkDir::new(sessions(h))
        .max_depth(5)
        .into_iter()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            e.file_type().is_file() && name.starts_with("rollout-") && name.ends_with(".jsonl")
        })
        .map(walkdir::DirEntry::into_path)
        .collect()
}

impl Agent for Codex {
    fn installed(&self, h: &Homes) -> bool {
        h.has_bin(BIN) || config(h).is_file() || sessions(h).is_dir()
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![UserRoot::shared(h), UserRoot::own(h.codex.join("skills"))]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        let rules = toml_config::read::<SkillsView>(&config(h)).skills.config;
        let on = |name: &str, dir: &Path| !turned_off(&rules, h, name, dir);
        let mut out = user_skills(Provider::Codex, &self.user_roots(h), on);
        for (skill, dir) in skill_dirs(&h.codex.join("skills").join(SYSTEM_DIR)) {
            out.push(Found {
                provider: Provider::Codex,
                enabled: on(&skill, &dir),
                id: skill,
                source: Source::Builtin,
                origin: None,
                dir,
                removable: false,
            });
        }
        out
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        toml_config::read::<McpView>(&config(h))
            .mcp_servers
            .iter()
            .map(|(k, c)| c.entry(Provider::Codex, k, Scope::User, None))
            .collect()
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::codex::parser,
        }
    }

    fn mcp_cli(&self) -> Option<McpCli> {
        Some(McpCli {
            bin: BIN,
            add: &["mcp", "add", "{name}", "--url", "{url}"],
            remove: &["mcp", "remove", "{name}"],
        })
    }

    /// `codex mcp list` 는 서버에 붙어 보지 않고 로그인 여부(`auth_status`)만 준다. 서버 하나만 묻는 명령은 이 값을 주지 않는다.
    fn mcp_auth(&self) -> Option<McpAuthCli> {
        Some(McpAuthCli {
            bin: BIN,
            list: &["mcp", "list", "--json"],
            get: &["mcp", "list", "--json"],
            login: &["mcp", "login", "{name}"],
            parse_list,
            parse_get,
        })
    }
}

#[derive(Deserialize)]
struct Listed {
    name: String,
    #[serde(default)]
    transport: ListedTransport,
    #[serde(default)]
    auth_status: String,
}

#[derive(Default, Deserialize)]
struct ListedTransport {
    #[serde(rename = "type", default)]
    kind: String,
    url: Option<String>,
    command: Option<String>,
}

fn checked(s: &Listed) -> Checked {
    let status = match s.auth_status.as_str() {
        "not_logged_in" => McpStatus::NeedsLogin,
        "o_auth" | "oauth" | "bearer_token" => McpStatus::Connected,
        _ => McpStatus::Unchecked,
    };
    let t = &s.transport;
    let (transport, target) = match (t.kind.as_str(), &t.url, &t.command) {
        ("stdio", _, Some(c)) => (Transport::Stdio, command_name(c)),
        (_, Some(u), _) => (Transport::Http, url_host(u)),
        _ => (Transport::Unknown, None),
    };
    Checked {
        status,
        issue: None,
        transport,
        target,
    }
}

fn listed(text: &str) -> Vec<Listed> {
    let json = text.find('[').map_or("", |at| &text[at..]);
    serde_json::from_str(json).unwrap_or_default()
}

fn parse_list(text: &str) -> Vec<(String, Checked)> {
    listed(text)
        .iter()
        .map(|s| (s.name.clone(), checked(s)))
        .collect()
}

fn parse_get(text: &str, name: &str) -> Option<Checked> {
    listed(text).iter().find(|s| s.name == name).map(checked)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codex CLI 0.179.0 의 `codex mcp list --json`.
    const LIST: &str = r#"[
      {"name": "hex", "enabled": true, "disabled_reason": null,
       "transport": {"type": "streamable_http", "url": "https://app.hex.tech/mcp", "bearer_token_env_var": null},
       "startup_timeout_sec": null, "tool_timeout_sec": null, "auth_status": "not_logged_in"},
      {"name": "local-echo", "enabled": true,
       "transport": {"type": "stdio", "command": "/bin/echo", "args": ["hi"]}, "auth_status": "unsupported"},
      {"name": "notion", "enabled": true,
       "transport": {"type": "streamable_http", "url": "https://mcp.notion.com/mcp"}, "auth_status": "o_auth"}
    ]"#;

    #[test]
    fn reads_the_sign_in_state_of_every_server() {
        let got = parse_list(&format!("warning: something\n{LIST}"));
        let shown: Vec<_> = got
            .iter()
            .map(|(n, c)| (n.as_str(), c.status, c.transport, c.target.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "hex",
                    McpStatus::NeedsLogin,
                    Transport::Http,
                    Some("app.hex.tech")
                ),
                (
                    "local-echo",
                    McpStatus::Unchecked,
                    Transport::Stdio,
                    Some("echo")
                ),
                (
                    "notion",
                    McpStatus::Connected,
                    Transport::Http,
                    Some("mcp.notion.com")
                ),
            ]
        );
        assert_eq!(
            parse_get(LIST, "notion").unwrap().status,
            McpStatus::Connected
        );
        assert_eq!(parse_get(LIST, "gone"), None);
        assert!(parse_list("Error: no config").is_empty());
    }
}
