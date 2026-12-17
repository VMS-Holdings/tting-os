use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{
    Agent, Found, Homes, McpCli, McpEntry, Provider, Scope, ServerCfg, Source, UserRoot,
    child_dirs, read_json, skill_dirs,
};
use crate::usage::{self, LogSource};

/// 프로젝트 폴더에 같이 두는 MCP 설정. `~/.claude.json` 의 프로젝트 칸과 모양이 같다.
const PROJECT_MCP_FILE: &str = ".mcp.json";
const PLUGIN_FILE: &str = ".claude-plugin/plugin.json";
/// 로그인을 받아야 붙는 서버의 이름. Claude 가 붙어 보고 적는다.
const NEEDS_LOGIN_FILE: &str = "mcp-needs-auth-cache.json";
const SYNCED_DIR: &str = "synced";
const SYNCED_SKILL_PREFIX: &str = "anthropic-skills";
const IN_USE_MARK: &str = ".in_use";
const LOG_SUFFIX: &str = ".jsonl";
const SUBAGENT_DEPTH: usize = 4;

pub(super) struct Claude;

type NeedsLogin = BTreeMap<String, IgnoredAny>;

#[derive(Default, Deserialize)]
struct ClaudeJson {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, ServerCfg>,
    #[serde(default)]
    projects: BTreeMap<String, Project>,
    #[serde(default, rename = "skillUsage")]
    skill_usage: BTreeMap<String, Counter>,
    /// claude.ai 에서 연결한 커넥터의 이름(`claude.ai Linear`).
    #[serde(default, rename = "claudeAiMcpEverConnected")]
    connectors: Vec<String>,
}

#[derive(Default, Deserialize)]
struct Project {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, ServerCfg>,
}

#[derive(Default, Deserialize)]
struct Counter {
    #[serde(default, rename = "usageCount")]
    usage_count: f64,
    #[serde(default, rename = "lastUsedAt")]
    last_used_at: Option<f64>,
}

#[derive(Default, Deserialize)]
struct InstalledPlugins {
    #[serde(default)]
    plugins: BTreeMap<String, Installs>,
}

/// 플러그인마다 설치 목록(지금 형식)이거나 설치 하나(예전 형식)다.
#[derive(Deserialize)]
#[serde(untagged)]
enum Installs {
    Many(Vec<Install>),
    One(Install),
}

#[derive(Deserialize)]
struct Install {
    #[serde(rename = "installPath")]
    install_path: Option<String>,
}

#[derive(Default, Deserialize)]
struct Settings {
    #[serde(default, rename = "enabledPlugins")]
    enabled_plugins: BTreeMap<String, serde_json::Value>,
}

#[derive(Default, Deserialize)]
struct PluginJson {
    name: Option<String>,
    #[serde(rename = "mcpServers")]
    mcp_servers: Option<PluginMcp>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PluginMcp {
    File(String),
    Inline(BTreeMap<String, ServerCfg>),
    Other(IgnoredAny),
}

/// Claude 가 스스로 센 스킬별 누적 호출 수와 마지막 사용 시각 (`skillUsage`).
pub(crate) fn lifetime_counters(h: &Homes) -> BTreeMap<String, (i64, Option<DateTime<Utc>>)> {
    read_json::<ClaudeJson>(&h.claude_json)
        .skill_usage
        .into_iter()
        .map(|(id, c)| {
            let last = c
                .last_used_at
                .and_then(|ms| DateTime::from_timestamp_millis(ms as i64));
            (id, (c.usage_count as i64, last))
        })
        .collect()
}

fn folder_name(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

fn found(id: String, source: Source, origin: Option<String>, dir: PathBuf) -> Found {
    Found {
        provider: Provider::Claude,
        removable: source == Source::User && origin.is_none(),
        id,
        source,
        origin,
        dir,
        enabled: true,
    }
}

fn own_skills(h: &Homes, out: &mut Vec<Found>) {
    let root = h.claude.join("skills");
    for (name, dir) in child_dirs(&root) {
        if name == SYNCED_DIR {
            for (_, account) in child_dirs(&dir) {
                for (skill, dir) in skill_dirs(&account) {
                    let id = format!("{SYNCED_SKILL_PREFIX}:{skill}");
                    out.push(found(id, Source::Synced, None, dir));
                }
            }
        } else if dir.join(crate::folder::SKILL_FILE).is_file() {
            out.push(found(name, Source::User, None, dir));
        } else {
            for (skill, dir) in skill_dirs(&dir.join("skills")) {
                let id = format!("{name}:{skill}");
                out.push(found(id, Source::User, Some(name.clone()), dir));
            }
        }
    }
}

fn project_skills(json: &ClaudeJson, out: &mut Vec<Found>) {
    for path in json.projects.keys() {
        let root = Path::new(path).join(".claude").join("skills");
        for (name, dir) in skill_dirs(&root) {
            out.push(found(name, Source::Project, folder_name(path), dir));
        }
    }
}

struct Plugin {
    name: String,
    dir: PathBuf,
    source: Source,
    enabled: bool,
}

fn plugins(h: &Homes) -> Vec<Plugin> {
    let mut out = installed_plugins(h);
    out.extend(synced_plugins(h));
    out
}

fn installed_plugins(h: &Homes) -> Vec<Plugin> {
    let file = h.claude.join("plugins").join("installed_plugins.json");
    let installed: InstalledPlugins = read_json(&file);
    let settings: Settings = read_json(&h.claude.join("settings.json"));
    let mut out = Vec::new();
    for (key, installs) in installed.plugins {
        let name = key.split('@').next().unwrap_or(&key);
        let enabled = settings.enabled_plugins.get(&key) == Some(&serde_json::Value::Bool(true));
        let installs = match installs {
            Installs::Many(all) => all,
            Installs::One(one) => vec![one],
        };
        for path in installs.into_iter().filter_map(|i| i.install_path) {
            out.push(Plugin {
                name: name.to_string(),
                dir: PathBuf::from(path),
                source: Source::Plugin,
                enabled,
            });
        }
    }
    out
}

/// 계정 동기화 플러그인은 한 플러그인의 세대가 여러 폴더로 남는다. 쓰는 중 표식이 있는 것, 없으면 가장 새것 하나만 고른다.
fn synced_plugins(h: &Homes) -> Vec<Plugin> {
    let mut chosen: BTreeMap<String, (bool, SystemTime, PathBuf)> = BTreeMap::new();
    for (_, account) in child_dirs(&h.claude.join("plugins").join(SYNCED_DIR)) {
        for (dir_name, dir) in child_dirs(&account) {
            let manifest: PluginJson = read_json(&dir.join(PLUGIN_FILE));
            let plugin = manifest
                .name
                .unwrap_or_else(|| dir_name.split('~').next().unwrap_or(&dir_name).to_string());
            let in_use = dir.join(IN_USE_MARK).exists();
            let modified = std::fs::metadata(&dir)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let better = chosen
                .get(&plugin)
                .is_none_or(|(u, t, _)| (in_use, modified) > (*u, *t));
            if better {
                chosen.insert(plugin, (in_use, modified, dir));
            }
        }
    }
    let plugin = |(name, (_, _, dir))| Plugin {
        name,
        dir,
        source: Source::Synced,
        enabled: true,
    };
    chosen.into_iter().map(plugin).collect()
}

fn plugin_skills(h: &Homes, out: &mut Vec<Found>) {
    for p in plugins(h) {
        for (skill, dir) in skill_dirs(&p.dir.join("skills")) {
            let id = format!("{}:{skill}", p.name);
            let mut f = found(id, p.source, Some(p.name.clone()), dir);
            f.enabled = p.enabled;
            out.push(f);
        }
    }
}

/// `.mcp.json` 은 서버를 `mcpServers` 안에 두기도, 바로 두기도 한다.
fn servers_in(file: &Path) -> BTreeMap<String, ServerCfg> {
    let wrapped = read_json::<Project>(file).mcp_servers;
    if !wrapped.is_empty() {
        return wrapped;
    }
    let mut bare: BTreeMap<String, ServerCfg> = read_json(file);
    bare.retain(|_, c| c.is_server());
    bare
}

fn plugin_servers(dir: &Path) -> BTreeMap<String, ServerCfg> {
    let mut out = servers_in(&dir.join(PROJECT_MCP_FILE));
    match read_json::<PluginJson>(&dir.join(PLUGIN_FILE)).mcp_servers {
        Some(PluginMcp::Inline(servers)) => out.extend(servers),
        Some(PluginMcp::File(path)) => {
            let path = Path::new(&path);
            let inside = |c| matches!(c, Component::Normal(_) | Component::CurDir);
            if path.components().all(inside) {
                out.extend(servers_in(&dir.join(path)));
            }
        }
        Some(PluginMcp::Other(_)) | None => {}
    }
    out
}

/// Claude 는 플러그인의 서버를 `plugin:<플러그인>:<서버>` 로 부른다.
fn plugin_mcp(h: &Homes, needs_login: &NeedsLogin, out: &mut Vec<McpEntry>) {
    let own = child_dirs(&h.claude.join("skills"))
        .into_iter()
        .filter(|(_, dir)| dir.join(PLUGIN_FILE).is_file())
        .map(|(name, dir)| Plugin {
            name,
            dir,
            source: Source::User,
            enabled: true,
        });
    for p in plugins(h).into_iter().chain(own) {
        for (server, cfg) in plugin_servers(&p.dir) {
            let full = format!("plugin:{}:{server}", p.name);
            let origin = Some(p.name.clone());
            let mut e = cfg.entry(Provider::Claude, &full, Scope::Plugin, origin);
            e.display = Some(server);
            e.enabled &= p.enabled;
            e.needs_login = needs_login.contains_key(&full);
            out.push(e);
        }
    }
}

/// 세션 기록은 프로젝트 폴더 바로 아래에, 서브에이전트 기록은 `<세션>/subagents/` 아래(더 깊은 폴더 포함)에 있다.
fn log_files(h: &Homes) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (_, project) in child_dirs(&h.claude.join("projects")) {
        out.extend(usage::files_in(&project, LOG_SUFFIX));
        for (_, session) in child_dirs(&project) {
            let nested = walkdir::WalkDir::new(session.join("subagents"))
                .max_depth(SUBAGENT_DEPTH)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file())
                .map(walkdir::DirEntry::into_path)
                .filter(|p| p.to_string_lossy().ends_with(LOG_SUFFIX));
            out.extend(nested);
        }
    }
    out
}

impl Agent for Claude {
    fn installed(&self, h: &Homes) -> bool {
        h.claude.is_dir()
    }

    fn user_roots(&self, h: &Homes) -> Vec<UserRoot> {
        vec![UserRoot::own(h.claude.join("skills"))]
    }

    fn skills(&self, h: &Homes) -> Vec<Found> {
        let json: ClaudeJson = read_json(&h.claude_json);
        let mut out = Vec::new();
        own_skills(h, &mut out);
        project_skills(&json, &mut out);
        plugin_skills(h, &mut out);
        out
    }

    fn mcp(&self, h: &Homes) -> Vec<McpEntry> {
        let json: ClaudeJson = read_json(&h.claude_json);
        let needs_login: NeedsLogin = read_json(&h.claude.join(NEEDS_LOGIN_FILE));
        let entry = |key: &str, cfg: &ServerCfg, scope, origin| {
            let mut e = cfg.entry(Provider::Claude, key, scope, origin);
            e.needs_login = needs_login.contains_key(key);
            e
        };
        let mut out: Vec<McpEntry> = json
            .mcp_servers
            .iter()
            .map(|(k, c)| entry(k, c, Scope::User, None))
            .collect();
        for (path, project) in &json.projects {
            let shared: Project = read_json(&Path::new(path).join(PROJECT_MCP_FILE));
            for (k, c) in project.mcp_servers.iter().chain(&shared.mcp_servers) {
                out.push(entry(k, c, Scope::Project, folder_name(path)));
            }
        }
        for name in &json.connectors {
            out.push(entry(name, &ServerCfg::default(), Scope::Connector, None));
        }
        plugin_mcp(h, &needs_login, &mut out);
        out
    }

    fn logs(&self) -> LogSource {
        LogSource {
            files: log_files,
            parser: usage::claude::parser,
        }
    }

    fn mcp_cli(&self) -> Option<McpCli> {
        Some(McpCli {
            bin: "claude",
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

    fn token_usage(&self) -> bool {
        true
    }
}
