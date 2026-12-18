use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{
    Agent, Checked, Found, Homes, McpAuthCli, McpCli, McpEntry, McpStatus, Provider, Scope,
    ServerCfg, Source, Transport, UserRoot, child_dirs, command_name, read_json, skill_dirs,
    url_host,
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
/// `claude mcp list` 가 주소 뒤에 붙이는 방식 표시.
const REMOTE_KINDS: [&str; 3] = ["HTTP", "SSE", "WS"];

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
                let mut e = entry(k, c, Scope::Project, folder_name(path));
                e.cwd = Some(PathBuf::from(path));
                out.push(e);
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

    fn mcp_auth(&self) -> Option<McpAuthCli> {
        Some(McpAuthCli {
            bin: "claude",
            list: &["mcp", "list"],
            get: &["mcp", "get", "{name}"],
            login: &["mcp", "login", "{name}"],
            parse_list,
            parse_get,
        })
    }

    fn token_usage(&self) -> bool {
        true
    }
}

/// `상태 표시 낱말 — 까닭`. 앞의 ✔ · ! · ✘ 같은 표시는 버전마다 달라 글로 가른다.
fn status_of(text: &str) -> Option<(McpStatus, Option<String>)> {
    let text = text
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim();
    let (head, issue) = match text.split_once(" — ") {
        Some((head, issue)) => (head, Some(issue.trim().to_string())),
        None => (text, None),
    };
    let head = head.to_lowercase();
    let status = [
        ("connected", McpStatus::Connected),
        ("needs auth", McpStatus::NeedsLogin),
        ("failed", McpStatus::Failed),
        ("not configured", McpStatus::NotConfigured),
        ("pending", McpStatus::Pending),
        ("not checked", McpStatus::Unchecked),
    ]
    .into_iter()
    .find(|(word, _)| head.starts_with(word))?
    .1;
    Some((status, issue.filter(|i| !i.is_empty())))
}

fn checked(target: &str, status: McpStatus, issue: Option<String>) -> Checked {
    let target = target.trim();
    let remote = target
        .strip_suffix(')')
        .and_then(|t| t.rsplit_once('('))
        .filter(|(_, kind)| REMOTE_KINDS.contains(&kind.to_ascii_uppercase().as_str()));
    let target = remote.map_or(target, |(t, _)| t.trim());
    let http = remote.is_some() || target.starts_with("http://") || target.starts_with("https://");
    let (transport, target) = if target.is_empty() {
        (
            if http {
                Transport::Http
            } else {
                Transport::Unknown
            },
            None,
        )
    } else if http {
        (Transport::Http, url_host(target))
    } else {
        (Transport::Stdio, command_name(target))
    };
    Checked {
        status,
        issue,
        transport,
        target,
    }
}

/// `claude mcp list` 한 줄: `<이름>: <주소나 명령> - <상태>`. 명령 · 까닭에도 ` - ` 가 들 수 있어 상태로 읽히는 첫 자리에서 가른다.
fn parse_list(text: &str) -> Vec<(String, Checked)> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
            let (at, (status, issue)) = rest
                .match_indices(" - ")
                .find_map(|(at, sep)| Some((at, status_of(&rest[at + sep.len()..])?)))?;
            Some((name.trim().to_string(), checked(&rest[..at], status, issue)))
        })
        .collect()
}

/// `claude mcp get <이름>`: `Status:` · `Issue:` · `URL:` 이나 `Command:` 줄.
fn parse_get(text: &str, _: &str) -> Option<Checked> {
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(str::trim))
            .filter(|v| !v.is_empty())
    };
    let (status, mut issue) = status_of(field("Status:")?)?;
    issue = field("Issue:").map(str::to_string).or(issue);
    let target = field("URL:").or(field("Command:")).unwrap_or("");
    Some(checked(target, status, issue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_health_check_of_every_server() {
        let text = "Checking MCP server health…\n\n\
claude.ai Notion: https://mcp.notion.com/mcp - ✔ Connected\n\
claude.ai Supabase: https://mcp.supabase.com/mcp - ! Needs authentication\n\
plugin:tting:tting: https://mcp.tting.ai/mcp (HTTP) - ✔ Connected\n\
plugin:marketing:google calendar:  (HTTP) - - Not configured\n\
plugin:pdf-viewer:pdf: npx -y @modelcontextprotocol/server-pdf --stdio - ✔ Connected\n\
plugin:data:definite: https://api.definite.app/v3/mcp/http (HTTP) - ✘ Failed to connect — MCP endpoint not found at https://api.definite.app. Check the URL.\n\
odd - name: /opt/bin/run --mode a - b - ⏸ Pending approval\n\
codebase-memory: /Users/me/.local/bin/codebase-memory-mcp - ✔ Connected\n";
        let got = parse_list(text);
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "claude.ai Notion",
                "claude.ai Supabase",
                "plugin:tting:tting",
                "plugin:marketing:google calendar",
                "plugin:pdf-viewer:pdf",
                "plugin:data:definite",
                "odd - name",
                "codebase-memory"
            ]
        );
        let at = |i: usize| &got[i].1;
        assert_eq!(at(0).status, McpStatus::Connected);
        assert_eq!(at(0).target.as_deref(), Some("mcp.notion.com"));
        assert_eq!(at(1).status, McpStatus::NeedsLogin);
        assert_eq!(
            (at(2).transport, at(2).target.as_deref()),
            (Transport::Http, Some("mcp.tting.ai"))
        );
        assert_eq!(
            (at(3).status, at(3).transport, at(3).target.as_deref()),
            (McpStatus::NotConfigured, Transport::Http, None)
        );
        assert_eq!(
            (at(4).transport, at(4).target.as_deref()),
            (Transport::Stdio, Some("npx"))
        );
        assert_eq!(at(5).status, McpStatus::Failed);
        assert_eq!(
            at(5).issue.as_deref(),
            Some("MCP endpoint not found at https://api.definite.app. Check the URL.")
        );
        assert_eq!(
            (at(6).status, at(6).target.as_deref()),
            (McpStatus::Pending, Some("run"))
        );
        assert_eq!(at(7).target.as_deref(), Some("codebase-memory-mcp"));
    }

    #[test]
    fn reads_the_health_check_of_one_server() {
        let failed = "plugin:data:definite:\n  Scope: Dynamic config (from command line)\n  Status: ✘ Failed to connect\n  Issue: MCP endpoint not found.\n  Type: http\n  URL: https://api.definite.app/v3/mcp/http\n";
        let c = parse_get(failed, "").unwrap();
        assert_eq!(c.status, McpStatus::Failed);
        assert_eq!(c.issue.as_deref(), Some("MCP endpoint not found."));
        assert_eq!(
            (c.transport, c.target.as_deref()),
            (Transport::Http, Some("api.definite.app"))
        );

        let connector =
            "claude.ai Supabase:\n  Scope: claude.ai config\n  Status: ! Needs authentication\n";
        let c = parse_get(connector, "").unwrap();
        assert_eq!(
            (c.status, c.issue, c.transport),
            (McpStatus::NeedsLogin, None, Transport::Unknown)
        );

        let stdio = "rea:\n  Status: ✔ Connected\n  Type: stdio\n  Command: /usr/local/bin/rea\n  Args: mcp\n";
        assert_eq!(parse_get(stdio, "").unwrap().target.as_deref(), Some("rea"));
        assert_eq!(parse_get("No MCP server found with name: x", ""), None);
    }
}
