//! 에이전트마다 스킬 · MCP 설정 · 기록을 두는 곳. 폴더 규칙은 이 모듈(`providers/*`)에서만 정한다.

mod agy;
mod claude;
mod codex;
mod grok;
mod toml_config;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::usage::LogSource;

pub(crate) use claude::lifetime_counters;

/// 테스트 · 수동 확인이 실제 홈 대신 쓰는 폴더. 정해지면 PATH 의 실행 파일도 보지 않는다.
pub const AGENT_HOME_ENV: &str = "TTING_OS_AGENT_HOME";
const SHARED_ORIGIN: &str = ".agents";
const TARGET_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Agy,
    Codex,
    Grok,
}

pub const PROVIDERS: [Provider; 4] = [
    Provider::Claude,
    Provider::Agy,
    Provider::Codex,
    Provider::Grok,
];

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Agy => "agy",
            Provider::Codex => "codex",
            Provider::Grok => "grok",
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
        }
    }
}

/// 에이전트 폴더의 위치. 모든 OS 에서 사용자 홈 아래 점 폴더다.
#[derive(Debug, Clone)]
pub struct Homes {
    pub home: PathBuf,
    pub claude: PathBuf,
    pub claude_json: PathBuf,
    pub gemini: PathBuf,
    pub codex: PathBuf,
    pub grok: PathBuf,
    look_on_path: bool,
}

impl Homes {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        if let Some(home) = var(AGENT_HOME_ENV) {
            return Self::at(PathBuf::from(home));
        }
        let mut h = Self::at(dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")));
        h.look_on_path = true;
        if let Some(dir) = var("CLAUDE_CONFIG_DIR") {
            h.claude = PathBuf::from(dir);
        }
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
            home,
            look_on_path: false,
        }
    }

    /// Antigravity · Codex · Grok 이 함께 읽는 폴더.
    pub(crate) fn shared_skills(&self) -> PathBuf {
        self.home.join(".agents").join("skills")
    }

    pub(crate) fn has_bin(&self, name: &str) -> bool {
        self.look_on_path && tting_os_platform::resolve_bin(name).is_absolute()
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
}

/// 설정 파일의 MCP 서버 한 줄에서 읽는 칸. 인자 · 환경 변수 · 헤더는 이 구조체에 없어 메모리에도 올라오지 않는다.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct ServerCfg {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    url: Option<String>,
    #[serde(rename = "serverUrl")]
    server_url: Option<String>,
    disabled: Option<bool>,
    enabled: Option<bool>,
}

impl ServerCfg {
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
        }
    }
}

/// 실행 파일 이름만. `command` 에 인자까지 적은 설정이 있어 첫 낱말에서 자른다.
fn command_name(command: &str) -> Option<String> {
    let first = command.split_whitespace().next()?;
    let name = Path::new(first).file_name()?.to_string_lossy();
    Some(tting_os_base::text::clip(&name, TARGET_CHARS))
}

fn url_host(raw: &str) -> Option<String> {
    url::Url::parse(raw)
        .ok()?
        .host_str()
        .map(|h| tting_os_base::text::clip(h, TARGET_CHARS))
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

pub(crate) trait Agent: Sync {
    fn installed(&self, h: &Homes) -> bool;
    /// 「넣기 · 빼기」가 보는 사용자 스킬 폴더. 앞에서부터 찾고, 첫째에 쓴다.
    fn user_roots(&self, h: &Homes) -> Vec<UserRoot>;
    /// 읽는 스킬 모두. 같은 id 가 여럿이면 앞의 것이 남는다.
    fn skills(&self, h: &Homes) -> Vec<Found>;
    fn mcp(&self, h: &Homes) -> Vec<McpEntry>;
    fn logs(&self) -> Option<LogSource>;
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
        assert_eq!(Provider::parse("gemini"), None);
        assert_eq!(segment("claude.ai Linear"), "claude_ai_Linear");
        assert_eq!(segment("plugin:tting:tting"), "plugin_tting_tting");
    }
}
