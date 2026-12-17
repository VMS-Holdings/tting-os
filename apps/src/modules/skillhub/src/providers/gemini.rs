//! Gemini CLI 0.74.0 으로 확인한 규칙. 홈이 Antigravity 와 같은 `~/.gemini` 다.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Scope, ServerCfg, Source, UserRoot,
    child_dirs, read_json, skill_dirs, user_skills,
};
use crate::usage::{self, LogSource};

const BIN: &str = "gemini";
const EXTENSION_FILE: &str = "gemini-extension.json";
const CHATS: &str = "chats";
/// `chats/<세션>` 과 그 아래 서브에이전트의 `chats/<부모 세션>/<세션>`.
const CHAT_DEPTH: usize = 2;

pub(super) struct Gemini;

#[derive(Default, Deserialize)]
struct Settings {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, ServerCfg>,
    #[serde(default)]
    mcp: McpRules,
    #[serde(default)]
    skills: SkillRules,
}

#[derive(Default, Deserialize)]
struct McpRules {
    #[serde(default)]
    excluded: Vec<String>,
}

#[derive(Default, Deserialize)]
struct SkillRules {
    #[serde(default)]
    disabled: Vec<String>,
}

fn settings(h: &Homes) -> Settings {
    read_json(&h.gemini.join("settings.json"))
}

fn extensions(h: &Homes) -> Vec<(String, PathBuf)> {
    child_dirs(&h.gemini.join("extensions"))
        .into_iter()
        .filter(|(_, dir)| dir.join(EXTENSION_FILE).is_file())
        .collect()
}

fn log_files(h: &Homes) -> Vec<PathBuf> {
    child_dirs(&h.gemini.join("tmp"))
        .into_iter()
        .flat_map(|(_, project)| walkdir::WalkDir::new(project.join(CHATS)).max_depth(CHAT_DEPTH))
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            e.file_type().is_file() && (name.ends_with(".jsonl") || name.ends_with(".json"))
        })
        .map(walkdir::DirEntry::into_path)
        .collect()
}

impl Agent for Gemini {
    fn installed(&self, h: &Homes) -> bool {
        h.has_bin(BIN) || !log_files(h).is_empty()
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![UserRoot::own(h.gemini.join("skills")), UserRoot::shared(h)]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        let off = settings(h).skills.disabled;
        let on = |name: &str| !off.iter().any(|x| x == name);
        let mut out = user_skills(Provider::Gemini, &self.user_roots(h), |name, _| on(name));
        for (extension, dir) in extensions(h) {
            for (skill, dir) in skill_dirs(&dir.join("skills")) {
                out.push(Found {
                    provider: Provider::Gemini,
                    enabled: on(&skill),
                    id: format!("{extension}:{skill}"),
                    source: Source::Plugin,
                    origin: Some(extension.clone()),
                    dir,
                    removable: false,
                });
            }
        }
        out
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        let own = settings(h);
        let mut out: Vec<McpEntry> = own
            .mcp_servers
            .iter()
            .map(|(k, c)| c.entry(Provider::Gemini, k, Scope::User, None))
            .collect();
        for (extension, dir) in extensions(h) {
            let cfg: Settings = read_json(&dir.join(EXTENSION_FILE));
            out.extend(cfg.mcp_servers.iter().map(|(k, c)| {
                c.entry(Provider::Gemini, k, Scope::Plugin, Some(extension.clone()))
            }));
        }
        for e in &mut out {
            let key = e.display.as_deref().unwrap_or(&e.name);
            e.enabled &= !own.mcp.excluded.iter().any(|x| x == key);
        }
        out
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::gemini::parser,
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
