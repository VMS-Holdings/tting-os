//! Codex · Grok 의 `config.toml` 에서 읽는 칸. 칸 묶음마다 따로 읽어, 한쪽 모양이 달라도 다른 쪽은 읽힌다.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::ServerCfg;

#[derive(Default, Deserialize)]
pub(super) struct McpView {
    #[serde(default)]
    pub mcp_servers: BTreeMap<String, ServerCfg>,
}

#[derive(Default, Deserialize)]
pub(super) struct SkillsView {
    #[serde(default)]
    pub skills: Skills,
}

#[derive(Default, Deserialize)]
pub(super) struct Skills {
    /// Codex: `[[skills.config]]`
    #[serde(default)]
    pub config: Vec<SkillRule>,
    /// Grok: `[skills] disabled = [..]`
    #[serde(default)]
    pub disabled: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct SkillRule {
    pub name: Option<String>,
    pub path: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Default, Deserialize)]
pub(super) struct CompatView {
    #[serde(default)]
    pub compat: Compat,
}

#[derive(Default, Deserialize)]
pub(super) struct Compat {
    #[serde(default)]
    pub claude: ClaudeCompat,
}

#[derive(Default, Deserialize)]
pub(super) struct ClaudeCompat {
    pub skills: Option<bool>,
}

pub(super) fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        return T::default();
    };
    toml::from_str(&text).unwrap_or_else(|e| {
        tracing::debug!(path = %path.display(), error = %e.message(), "agent config not readable");
        T::default()
    })
}
