//! Cursor. 폴더 · 설정은 공식 문서를 따른다. <https://cursor.com/docs/skills> · <https://cursor.com/docs/hooks>

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Recording, Scope, ServerCfg, UserRoot,
    read_json, user_skills,
};
use crate::usage::{self, LogSource};

const BINS: [&str; 2] = ["cursor", "cursor-agent"];
/// 앱을 한 번이라도 연 컴퓨터에만 생긴다. `~/.cursor` 자체는 다른 앱이 설정만 넣어 두기도 한다.
const APP_DIRS: [&str; 2] = ["extensions", "projects"];
pub(crate) const MCP_FILE: &str = "mcp.json";
pub(crate) const HOOKS_FILE: &str = "hooks.json";

pub(super) struct Cursor;

#[derive(Default, Deserialize)]
struct McpConfig {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, ServerCfg>,
}

fn log_files(h: &Homes) -> Vec<PathBuf> {
    let mine = format!("{}-", Provider::Cursor.id());
    usage::files_in(&h.inbox, ".jsonl")
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&mine))
        })
        .collect()
}

impl Agent for Cursor {
    fn installed(&self, h: &Homes) -> bool {
        BINS.iter().any(|b| h.has_bin(b)) || APP_DIRS.iter().any(|d| h.cursor.join(d).is_dir())
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![UserRoot::own(h.cursor.join("skills")), UserRoot::shared(h)]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        user_skills(Provider::Cursor, &self.user_roots(h), |_, _| true)
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        read_json::<McpConfig>(&h.cursor.join(MCP_FILE))
            .mcp_servers
            .iter()
            .map(|(k, c)| c.entry(Provider::Cursor, k, Scope::User, None))
            .collect()
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::cursor::parser,
        }
    }

    fn mcp_cli(&self) -> Option<McpCli> {
        None
    }

    fn recording(&self, h: &Homes) -> Recording {
        if crate::setup::hook_is_on(h) {
            Recording::Hook
        } else {
            Recording::None
        }
    }

    fn needs_hook(&self) -> bool {
        true
    }
}
