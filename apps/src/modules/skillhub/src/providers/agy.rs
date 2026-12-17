use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Scope, ServerCfg, Source, UserRoot,
    child_dirs, read_json, skill_dirs, user_skills,
};
use crate::usage::{self, LogSource};

const BUILTIN_ROOTS: [&str; 2] = ["builtin/skills", "builtin/contrib/skills"];
/// 대화마다 기록이 쌓이는 곳. 앱과 CLI 가 폴더만 다르고 모양은 같다.
const BRAIN_ROOTS: [&str; 2] = ["antigravity-cli/brain", "antigravity/brain"];
const LOGS: &str = ".system_generated/logs";
/// `transcript.jsonl` 은 긴 값을 자르고 문자열 값을 따옴표째 담는다. 온전한 쪽이 있으면 그것만 읽는다.
const TRANSCRIPTS: [&str; 2] = ["transcript_full.jsonl", "transcript.jsonl"];

pub(super) struct Antigravity;

#[derive(Default, Deserialize)]
struct McpConfig {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, ServerCfg>,
}

#[derive(Default, Deserialize)]
struct SkillsJson {
    #[serde(default)]
    exclude: Vec<String>,
}

#[derive(Default, Deserialize)]
struct ConfigJson {
    #[serde(default)]
    plugins: Value,
}

fn config(h: &Homes) -> PathBuf {
    h.gemini.join("config")
}

fn cli(h: &Homes) -> PathBuf {
    h.gemini.join("antigravity-cli")
}

/// `plugins` 는 이름 배열로도, `{이름: 켬}` 표로도 적힌다.
fn listed_plugins(h: &Homes) -> Vec<String> {
    match read_json::<ConfigJson>(&config(h).join("config.json")).plugins {
        Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str().or_else(|| v["name"].as_str()))
            .map(str::to_string)
            .collect(),
        Value::Object(map) => map
            .into_iter()
            .filter(|(_, on)| on != &Value::Bool(false))
            .map(|(name, _)| name)
            .collect(),
        _ => Vec::new(),
    }
}

fn log_files(h: &Homes) -> Vec<PathBuf> {
    BRAIN_ROOTS
        .iter()
        .flat_map(|root| child_dirs(&h.gemini.join(root)))
        .filter_map(|(_, conversation)| {
            let logs = conversation.join(LOGS);
            TRANSCRIPTS
                .iter()
                .map(|n| logs.join(n))
                .find(|p| p.is_file())
        })
        .collect()
}

impl Agent for Antigravity {
    fn installed(&self, h: &Homes) -> bool {
        cli(h).is_dir() || config(h).is_dir()
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![
            UserRoot::own(config(h).join("skills")),
            UserRoot::own(cli(h).join("skills")),
            UserRoot::own(h.gemini.join("skills")),
            UserRoot::shared(h),
        ]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        let excluded = read_json::<SkillsJson>(&config(h).join("skills.json")).exclude;
        let on = |name: &str| !excluded.iter().any(|x| x == name);
        let mut out = user_skills(Provider::Agy, &self.user_roots(h), |name, _: &Path| {
            on(name)
        });
        let plugins = listed_plugins(h);
        for (plugin, dir) in child_dirs(&config(h).join("plugins")) {
            for (skill, dir) in skill_dirs(&dir.join("skills")) {
                out.push(Found {
                    provider: Provider::Agy,
                    enabled: plugins.contains(&plugin) && on(&skill),
                    id: format!("{plugin}:{skill}"),
                    source: Source::Plugin,
                    origin: Some(plugin.clone()),
                    dir,
                    removable: false,
                });
            }
        }
        for root in BUILTIN_ROOTS {
            for (skill, dir) in skill_dirs(&cli(h).join(root)) {
                out.push(Found {
                    provider: Provider::Agy,
                    enabled: on(&skill),
                    id: skill,
                    source: Source::Builtin,
                    origin: None,
                    dir,
                    removable: false,
                });
            }
        }
        out
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        read_json::<McpConfig>(&config(h).join("mcp_config.json"))
            .mcp_servers
            .iter()
            .map(|(k, c)| c.entry(Provider::Agy, k, Scope::User, None))
            .collect()
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::agy::parser,
        }
    }

    fn mcp_cli(&self) -> Option<McpCli> {
        Some(McpCli {
            bin: "agy",
            add: &["mcp", "add", "--type", "http", "{name}", "{url}"],
            remove: &["mcp", "remove", "{name}"],
        })
    }
}
