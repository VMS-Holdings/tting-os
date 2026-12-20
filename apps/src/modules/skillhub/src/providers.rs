//! 에이전트마다 스킬 · MCP 설정 · 기록을 두는 곳. 폴더 규칙은 이 모듈(`providers/*`)에서만 정한다.

mod agy;
mod claude;
mod codex;
mod cursor;
mod gemini;
mod grok;
mod toml_config;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::usage::LogSource;

pub(crate) use claude::lifetime_counters;
pub(crate) use cursor::{HOOKS_FILE, MCP_FILE};

/// 테스트 · 수동 확인이 실제 홈 대신 쓰는 폴더. 정해지면 실행 파일도 PATH 가 아니라 그 홈의 `.local/bin` 에서만 찾는다.
pub use tting_task_manager_platform::AGENT_HOME_ENV;
const HOME_OVERRIDES: [&str; 4] = [
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "GROK_HOME",
    "GEMINI_CLI_HOME",
];
const SHARED_ORIGIN: &str = ".agents";
const TARGET_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Agy,
    Codex,
    Grok,
    Gemini,
    Cursor,
}

pub const PROVIDERS: [Provider; 6] = [
    Provider::Claude,
    Provider::Agy,
    Provider::Codex,
    Provider::Grok,
    Provider::Gemini,
    Provider::Cursor,
];

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Agy => "agy",
            Provider::Codex => "codex",
            Provider::Grok => "grok",
            Provider::Gemini => "gemini",
            Provider::Cursor => "cursor",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        PROVIDERS.into_iter().find(|p| p.id() == s)
    }

    pub(crate) fn agent(self) -> &'static dyn Agent {
        match self {
            Provider::Claude => &claude::Claude,
            Provider::Agy => &agy::Antigravity,
            Provider::Codex => &codex::Codex,
            Provider::Grok => &grok::Grok,
            Provider::Gemini => &gemini::Gemini,
            Provider::Cursor => &cursor::Cursor,
        }
    }

    /// MCP 로 붙을 때 밝히는 이름(`clientInfo.name`)에서. Claude 데스크톱(`claude-ai`)은 기록 파일이 없어 여기 들지 않는다.
    pub(crate) fn of_client(name: &str) -> Option<Self> {
        CLIENTS
            .into_iter()
            .find(|(prefix, _)| name.to_lowercase().starts_with(prefix))
            .map(|(_, p)| p)
    }
}

const CLIENTS: [(&str, Provider); 6] = [
    ("claude-code", Provider::Claude),
    ("antigravity", Provider::Agy),
    ("codex", Provider::Codex),
    ("grok", Provider::Grok),
    ("gemini-cli", Provider::Gemini),
    ("cursor", Provider::Cursor),
];

/// 에이전트 폴더의 위치. 모든 OS 에서 사용자 홈 아래 점 폴더다.
#[derive(Debug, Clone)]
pub struct Homes {
    pub home: PathBuf,
    pub claude: PathBuf,
    pub claude_json: PathBuf,
    pub gemini: PathBuf,
    pub codex: PathBuf,
    pub grok: PathBuf,
    pub cursor: PathBuf,
    /// hook 이 사용을 적어 두는 폴더 (`~/.tting/usage`).
    pub inbox: PathBuf,
    look_on_path: bool,
}

impl Homes {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        if let Some(home) = var(AGENT_HOME_ENV) {
            return Self::at(PathBuf::from(home));
        }
        let mut h = Self::at(tting_task_manager_platform::user_home());
        h.look_on_path = true;
        let claude = tting_task_manager_platform::ClaudeHome::from_env();
        (h.claude, h.claude_json) = (claude.dir, claude.json);
        if let Some(dir) = var("CODEX_HOME") {
            h.codex = PathBuf::from(dir);
        }
        h
    }

    pub fn at(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            claude: home.join(".claude"),
            claude_json: home.join(".claude.json"),
            gemini: home.join(".gemini"),
            codex: home.join(".codex"),
            grok: home.join(".grok"),
            cursor: home.join(".cursor"),
            inbox: home.join(".tting").join("usage"),
            home,
            look_on_path: false,
        }
    }

    pub fn with_inbox(self, inbox: PathBuf) -> Self {
        Self { inbox, ..self }
    }

    /// Claude 를 뺀 에이전트가 함께 읽는 폴더.
    pub(crate) fn shared_skills(&self) -> PathBuf {
        self.home.join(".agents").join("skills")
    }

    pub(crate) fn bin(&self, name: &str) -> Option<PathBuf> {
        if self.look_on_path {
            return Some(tting_task_manager_platform::resolve_bin(name))
                .filter(|p| p.is_absolute());
        }
        Some(self.home.join(".local").join("bin").join(name)).filter(|p| p.is_file())
    }

    pub(crate) fn has_bin(&self, name: &str) -> bool {
        self.bin(name).is_some()
    }

    /// 실제 홈이 아니면 에이전트의 실행 파일도 이 홈만 보게 한다.
    pub(crate) fn confine(&self, cmd: &mut tokio::process::Command) {
        if !self.look_on_path {
            for key in HOME_OVERRIDES {
                cmd.env_remove(key);
            }
            cmd.env("HOME", &self.home).env("USERPROFILE", &self.home);
        }
    }

    /// `confine` 과 같은 것을 PTY 처럼 환경 변수로만 넘길 수 있는 곳에. PATH 는 사용자 셸의 것으로 채운다.
    pub(crate) fn child_env(&self) -> Vec<(&'static str, std::ffi::OsString)> {
        let path = std::env::var_os("PATH");
        let mut env = vec![(
            "PATH",
            tting_task_manager_platform::user_path(path.as_deref()),
        )];
        if !self.look_on_path {
            env.extend(HOME_OVERRIDES.map(|k| (k, std::ffi::OsString::new())));
            env.push(("HOME", self.home.clone().into()));
            env.push(("USERPROFILE", self.home.clone().into()));
        }
        env
    }

    /// 화면에 보일 경로: 홈 아래면 `~` 로 줄이고, 어느 OS 에서나 `/` 로 잇는다.
    pub(crate) fn display(&self, p: &Path) -> String {
        let slashed = |p: &Path| p.to_string_lossy().replace('\\', "/");
        match p.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", slashed(rest)),
            Err(_) => slashed(p),
        }
    }

    pub(crate) fn expand(&self, p: &str) -> PathBuf {
        match p.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => PathBuf::from(p),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    User,
    Project,
    Plugin,
    Synced,
    Builtin,
    Unknown,
}

/// 에이전트가 읽는 스킬 폴더 하나.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub provider: Provider,
    pub id: String,
    pub source: Source,
    pub origin: Option<String>,
    pub dir: PathBuf,
    pub enabled: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Stdio,
    Http,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    Project,
    Plugin,
    Connector,
    Unknown,
}

#[derive(Debug, Clone)]
pub(crate) struct McpEntry {
    pub provider: Provider,
    pub name: String,
    pub display: Option<String>,
    pub transport: Transport,
    pub target: Option<String>,
    pub scope: Scope,
    pub origin: Option<String>,
    pub enabled: bool,
    pub needs_login: bool,
    /// 그 CLI 의 명령에 넘기는 서버 이름(`plugin:design:figma` · `claude.ai Linear`).
    pub cli_name: Option<String>,
    /// 그 폴더에서 돌려야 CLI 가 아는 서버(프로젝트 설정).
    pub cwd: Option<PathBuf>,
}

/// 설정 파일의 MCP 서버 한 줄에서 읽는 칸. 인자 · 환경 변수 · 헤더는 이 구조체에 없어 메모리에도 올라오지 않는다.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct ServerCfg {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    url: Option<String>,
    #[serde(rename = "serverUrl", alias = "httpUrl")]
    server_url: Option<String>,
    disabled: Option<bool>,
    enabled: Option<bool>,
}

impl ServerCfg {
    fn is_server(&self) -> bool {
        self.command.is_some() || self.url.is_some() || self.server_url.is_some()
    }

    pub(crate) fn entry(
        &self,
        provider: Provider,
        key: &str,
        scope: Scope,
        origin: Option<String>,
    ) -> McpEntry {
        let url = self.url.as_deref().or(self.server_url.as_deref());
        let transport = match self.kind.as_deref() {
            Some("http" | "sse" | "streamable-http") => Transport::Http,
            Some("stdio") => Transport::Stdio,
            Some(_) => Transport::Unknown,
            None if self.command.is_some() => Transport::Stdio,
            None if url.is_some() => Transport::Http,
            None => Transport::Unknown,
        };
        let target = match transport {
            Transport::Stdio => self.command.as_deref().and_then(command_name),
            _ => url.and_then(url_host),
        };
        let name = segment(key);
        McpEntry {
            provider,
            display: (name != key).then(|| key.to_string()),
            name,
            transport,
            target,
            scope,
            origin,
            enabled: self.disabled != Some(true) && self.enabled != Some(false),
            needs_login: false,
            cli_name: Some(key.to_string()),
            cwd: None,
        }
    }
}

/// 실행 파일 이름만. `command` 에 인자까지 적은 설정이 있어 첫 낱말에서 자른다.
pub(crate) fn command_name(command: &str) -> Option<String> {
    let first = command.split_whitespace().next()?;
    let name = Path::new(first).file_name()?.to_string_lossy();
    Some(tting_task_manager_base::text::clip(&name, TARGET_CHARS))
}

pub(crate) fn url_host(raw: &str) -> Option<String> {
    url::Url::parse(raw)
        .ok()?
        .host_str()
        .map(|h| tting_task_manager_base::text::clip(h, TARGET_CHARS))
}

/// 서버 이름이 도구 이름(`mcp__<서버>__<도구>`)에 들어갈 때의 모양.
pub(crate) fn segment(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 사용자 스킬 폴더 하나. `origin` 은 함께 쓰는 폴더일 때만 붙는다.
#[derive(Debug, Clone)]
pub(crate) struct UserRoot {
    pub dir: PathBuf,
    pub origin: Option<&'static str>,
}

impl UserRoot {
    fn own(dir: PathBuf) -> Self {
        Self { dir, origin: None }
    }

    fn shared(h: &Homes) -> Self {
        Self {
            dir: h.shared_skills(),
            origin: Some(SHARED_ORIGIN),
        }
    }
}

/// 쓴 것을 어떻게 남기는가.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Recording {
    Logs,
    Hook,
    None,
}

/// 에이전트의 명령으로 MCP 서버를 사용자 설정에 넣고 빼는 인자. `{name}` · `{url}` 을 바꿔 넣는다.
pub(crate) struct McpCli {
    pub bin: &'static str,
    pub add: &'static [&'static str],
    pub remove: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McpStatus {
    Connected,
    NeedsLogin,
    Failed,
    NotConfigured,
    Pending,
    Unchecked,
    /// 설정에는 있지만 CLI 가 불러오지 않는다(같은 주소의 서버가 이미 있을 때 등).
    Unused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checked {
    pub status: McpStatus,
    /// 붙지 못한 까닭. CLI 가 적은 한 줄이다.
    pub issue: Option<String>,
    pub transport: Transport,
    pub target: Option<String>,
}

/// 에이전트의 명령으로 MCP 서버의 상태를 보고 로그인하는 인자. `{name}` 을 서버 이름으로 바꾼다.
pub(crate) struct McpAuthCli {
    pub bin: &'static str,
    pub list: &'static [&'static str],
    pub get: &'static [&'static str],
    /// 브라우저를 열고 돌아오기를 기다린다. 터미널이 아니면 거절하는 CLI 가 있어 PTY 에서 돌린다.
    pub login: &'static [&'static str],
    pub parse_list: fn(&str) -> Vec<(String, Checked)>,
    /// (출력, 서버 이름). 서버 하나만 묻는 명령이 없는 CLI 는 `get` 도 목록을 받는다.
    pub parse_get: fn(&str, &str) -> Option<Checked>,
}

pub(crate) trait Agent: Sync {
    fn installed(&self, h: &Homes) -> bool;
    /// 「넣기 · 빼기」가 보는 사용자 스킬 폴더. 앞에서부터 찾고, 첫째에 쓴다.
    fn user_roots(&self, h: &Homes) -> Vec<UserRoot>;
    /// 읽는 스킬 모두. 같은 id 가 여럿이면 앞의 것이 남는다.
    fn skills(&self, h: &Homes) -> Vec<Found>;
    fn mcp(&self, h: &Homes) -> Vec<McpEntry>;
    fn logs(&self) -> LogSource;
    /// MCP 를 넣는 명령. 없으면 설정 파일에 직접 적는다.
    fn mcp_cli(&self) -> Option<McpCli>;
    /// MCP 서버의 상태를 보고 로그인하는 명령. 없으면 설정 파일에서 읽은 것만 보인다.
    fn mcp_auth(&self) -> Option<McpAuthCli> {
        None
    }
    fn recording(&self, _: &Homes) -> Recording {
        Recording::Logs
    }
    /// hook 이 있어야 기록이 남는가.
    fn needs_hook(&self) -> bool {
        false
    }
    /// 기록이 스킬 · 서버 몫의 토큰을 알려 주는가.
    fn token_usage(&self) -> bool {
        false
    }
}

/// `root` 바로 아래에서 `SKILL.md` 가 든 폴더(링크 포함)를 이름순으로. 이름이 `.` 으로 시작하면 뺀다.
pub(crate) fn skill_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = child_dirs(root)
        .into_iter()
        .filter(|(_, dir)| dir.join(crate::folder::SKILL_FILE).is_file())
        .collect();
    out.sort();
    out
}

pub(crate) fn child_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = e.path();
            (!name.starts_with('.') && dir.is_dir()).then_some((name, dir))
        })
        .collect();
    out.sort();
    out
}

fn user_skills(
    provider: Provider,
    roots: &[UserRoot],
    enabled: impl Fn(&str, &Path) -> bool,
) -> Vec<Found> {
    let mut out = Vec::new();
    for root in roots {
        for (name, dir) in skill_dirs(&root.dir) {
            out.push(Found {
                provider,
                enabled: enabled(&name, &dir),
                id: name,
                source: Source::User,
                origin: root.origin.map(str::to_string),
                dir,
                removable: true,
            });
        }
    }
    out
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        return T::default();
    };
    if text.trim().is_empty() {
        return T::default();
    }
    serde_json::from_str(&text).unwrap_or_else(|e| {
        tracing::debug!(path = %path.display(), error = %e, "agent config not readable");
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_entry_keeps_only_name_transport_and_target() {
        let cfg: ServerCfg = serde_json::from_str(
            r#"{"command": "/opt/tools/bin/server --token=abc", "args": ["--key", "s3cret"], "env": {"TOKEN": "s3cret"}}"#,
        )
        .unwrap();
        let e = cfg.entry(Provider::Claude, "my server", Scope::User, None);
        assert_eq!(e.name, "my_server");
        assert_eq!(e.display.as_deref(), Some("my server"));
        assert_eq!(e.transport, Transport::Stdio);
        assert_eq!(e.target.as_deref(), Some("server"));
        assert!(e.enabled);

        let cfg: ServerCfg = serde_json::from_str(
            r#"{"type": "sse", "url": "https://user:pw@mcp.example.com:8443/v1/s3cret?key=s3cret", "headers": {"Authorization": "Bearer s3cret"}}"#,
        )
        .unwrap();
        let e = cfg.entry(
            Provider::Claude,
            "linear",
            Scope::Project,
            Some("web".into()),
        );
        assert_eq!(e.transport, Transport::Http);
        assert_eq!(e.target.as_deref(), Some("mcp.example.com"));
        assert_eq!(e.display, None);

        let off: ServerCfg =
            serde_json::from_str(r#"{"serverUrl": "not a url", "disabled": true}"#).unwrap();
        let e = off.entry(Provider::Agy, "x", Scope::User, None);
        assert_eq!(
            (e.transport, e.target, e.enabled),
            (Transport::Http, None, false)
        );
    }

    #[test]
    fn homes_follow_one_root_and_shorten_paths() {
        let h = Homes::at("/u/jin");
        assert_eq!(h.claude, PathBuf::from("/u/jin/.claude"));
        assert_eq!(h.claude_json, PathBuf::from("/u/jin/.claude.json"));
        assert_eq!(h.shared_skills(), PathBuf::from("/u/jin/.agents/skills"));
        assert_eq!(
            h.display(Path::new("/u/jin/.codex/skills/x")),
            "~/.codex/skills/x"
        );
        assert_eq!(h.display(Path::new("/opt/x")), "/opt/x");
        assert_eq!(h.expand("~/a/b"), PathBuf::from("/u/jin/a/b"));
        assert!(!h.has_bin("sh"), "a chosen home never looks at PATH");
    }

    #[test]
    fn provider_ids_round_trip() {
        for p in PROVIDERS {
            assert_eq!(Provider::parse(p.id()), Some(p));
            assert_eq!(serde_json::to_value(p).unwrap(), p.id());
        }
        assert_eq!(Provider::parse("other"), None);
        for (client, agent) in [
            ("claude-code", Some(Provider::Claude)),
            ("antigravity-client", Some(Provider::Agy)),
            ("codex-mcp-client", Some(Provider::Codex)),
            (
                "grok-shell-tting-task-manager-connect",
                Some(Provider::Grok),
            ),
            ("gemini-cli-mcp-client", Some(Provider::Gemini)),
            ("Cursor", Some(Provider::Cursor)),
            ("claude-ai", None),
            ("goose", None),
        ] {
            assert_eq!(Provider::of_client(client), agent, "{client}");
        }
        assert_eq!(segment("claude.ai Linear"), "claude_ai_Linear");
        assert_eq!(segment("plugin:tting:tting"), "plugin_tting_tting");
    }
}
