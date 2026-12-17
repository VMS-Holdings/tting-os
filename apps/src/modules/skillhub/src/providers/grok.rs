//! Grok 1.0.112 로 확인한 규칙.

use std::path::{Path, PathBuf};

use super::toml_config::{self, CompatView, McpView, SkillsView};
use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Scope, Source, UserRoot, child_dirs,
    skill_dirs, user_skills,
};
use crate::usage::grok::{CHAT_FILE, UPDATES_FILE};
use crate::usage::{self, LogSource};

const BIN: &str = "grok";
const CLAUDE_ORIGIN: &str = ".claude";

pub(super) struct Grok;

fn config(h: &Homes) -> PathBuf {
    h.grok.join("config.toml")
}

fn sessions(h: &Homes) -> PathBuf {
    h.grok.join("sessions")
}

fn log_files(h: &Homes) -> Vec<PathBuf> {
    child_dirs(&sessions(h))
        .into_iter()
        .flat_map(|(_, cwd)| child_dirs(&cwd))
        .flat_map(|(_, session)| [session.join(UPDATES_FILE), session.join(CHAT_FILE)])
        .filter(|p| p.is_file())
        .collect()
}

impl Agent for Grok {
    fn installed(&self, h: &Homes) -> bool {
        h.has_bin(BIN) || sessions(h).is_dir() || h.grok.join("skills").is_dir()
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![UserRoot::own(h.grok.join("skills")), UserRoot::shared(h)]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        let disabled = toml_config::read::<SkillsView>(&config(h)).skills.disabled;
        let on = |name: &str| !disabled.iter().any(|x| x == name);
        let mut out = user_skills(Provider::Grok, &self.user_roots(h), |name, _: &Path| {
            on(name)
        });
        // Grok 은 Claude 의 사용자 스킬도 읽는다(기본 켬). 남의 폴더라 넣기 · 빼기 대상이 아니다.
        let compat = toml_config::read::<CompatView>(&config(h))
            .compat
            .claude
            .skills;
        if compat != Some(false) {
            for (skill, dir) in skill_dirs(&h.claude.join("skills")) {
                out.push(Found {
                    provider: Provider::Grok,
                    enabled: on(&skill),
                    id: skill,
                    source: Source::User,
                    origin: Some(CLAUDE_ORIGIN.into()),
                    dir,
                    removable: false,
                });
            }
        }
        out
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        toml_config::read::<McpView>(&config(h))
            .mcp_servers
            .iter()
            .map(|(k, c)| c.entry(Provider::Grok, k, Scope::User, None))
            .collect()
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::grok::parser,
        }
    }

    fn mcp_cli(&self) -> Option<McpCli> {
        Some(McpCli {
            bin: BIN,
            add: &[
                "mcp",
                "add",
                "--scope",
                "user",
                "--transport",
                "http",
                "{name}",
                "{url}",
            ],
            remove: &["mcp", "remove", "--scope", "user", "{name}"],
        })
    }
}
