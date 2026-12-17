//! Codex CLI 0.178.0 으로 확인한 규칙.

use std::path::{Path, PathBuf};

use super::toml_config::{self, McpView, SkillRule, SkillsView};
use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Scope, Source, UserRoot, skill_dirs,
    user_skills,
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
}
