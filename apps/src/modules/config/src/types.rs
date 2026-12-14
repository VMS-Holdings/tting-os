use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_yaml::Value;

/// `~/.tting/config.yml`. 모르는 섹션(플러그인 섹션 등)은 `extra` 에 그대로 둔다.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `en` | `ja` | `zh-Hans` | `ko` | `es` | `fr` | `pt-BR`. 없으면 OS 언어.
    pub language: Option<String>,
    pub theme: Theme,
    pub tting: TtingSettings,
    pub workspaces: Vec<WorkspaceConfig>,
    pub plugins: PluginSettings,
    pub providers: BTreeMap<String, ProviderConfig>,
    pub ports: PortSettings,
    /// 없으면 켠다.
    pub autostart: Option<bool>,
    pub telemetry: TelemetrySettings,
    pub vaults: BTreeMap<String, VaultConfig>,
    pub accounts: BTreeMap<String, AccountConfig>,
    pub people: Vec<Person>,
    pub models: Models,
    pub kg: KgSettings,
    pub db: DbSettings,
    pub batches: BTreeMap<String, BatchLimit>,
    pub embeddings: EmbeddingSettings,
    pub outputs: OutputSettings,
    /// 영역별(일반 대화 · 할 일 대화방 · Run) 강도 · 도구 · 할 일 대화방 모델
    pub work: crate::Work,
    /// Run 역할: 기본 역할 덮기 + 내 역할
    pub roles: BTreeMap<String, crate::RoleConfig>,
    /// 시스템 배치 주기 (`collect` · `enrich` · `knowledge` · `knowledge_layers` · `watch` · `db_backup`)
    pub loops: BTreeMap<String, crate::LoopSetting>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Config {
    /// 비었으면 없음 (i18n 이 OS 언어로 정한다).
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref().filter(|s| !s.trim().is_empty())
    }

    pub fn default_vault(&self) -> Option<&str> {
        self.vaults
            .iter()
            .find(|(_, v)| v.default)
            .or_else(|| self.vaults.iter().next())
            .map(|(k, _)| k.as_str())
    }

    pub fn autostart(&self) -> bool {
        self.autostart.unwrap_or(true)
    }

    pub fn me(&self) -> Option<&Person> {
        self.people.iter().find(|p| p.me)
    }

    pub fn section(&self, name: &str) -> Option<&Value> {
        self.extra.get(name)
    }

    pub fn batch(&self, stage: &str) -> BatchLimit {
        self.batches
            .get(stage)
            .copied()
            .unwrap_or_else(|| BatchLimit::default_for(stage))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultConfig {
    pub title: Option<String>,
    pub default: bool,
    /// 경로에 날짜가 든 파일만 이 일수 뒤 정리. 없으면 영구.
    pub retention_days: Option<u32>,
    /// 개인 vault 는 team/external audience 에서 차단된다.
    pub personal: bool,
}

/// 소스 계정 (`<vault>_<source>`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountConfig {
    pub source: String,
    pub vault: Option<String>,
    pub collect_from: Option<String>,
    pub channels: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub handle: String,
    pub name: Option<String>,
    pub me: bool,
    pub email: Option<String>,
    pub github: Option<String>,
    pub linear: Option<String>,
    pub slack: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Models {
    pub conversation: String,
    /// 비우면 conversation.
    pub run: Option<String>,
    pub judge: String,
    pub batch: String,
    pub chat: Vec<String>,
}

impl Default for Models {
    fn default() -> Self {
        Self {
            conversation: "claude-opus-5-5".into(),
            run: None,
            judge: "claude-sonnet-5-5".into(),
            batch: "claude-haiku-5-5".into(),
            chat: vec![
                "claude-opus-5-5".into(),
                "claude-sonnet-5-5".into(),
                "claude-haiku-5-5".into(),
            ],
        }
    }
}

impl Models {
    pub fn run_model(&self) -> &str {
        self.run
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.conversation)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KgSettings {
    pub backend: String,
    pub neo4j: Option<Neo4jSettings>,
}

impl Default for KgSettings {
    fn default() -> Self {
        Self {
            backend: "postgres".into(),
            neo4j: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Neo4jSettings {
    pub uri: String,
    pub user: String,
    /// 비밀번호는 키 저장소 `kg/neo4j_password` 에만 있다.
    pub database: Option<String>,
}

/// `embedded`(앱이 띄우는 Postgres) | `external`(사용자 Postgres).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DbMode {
    #[default]
    Embedded,
    External,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DbSettings {
    pub mode: DbMode,
    pub port: u16,
    pub external: ExternalDb,
    /// 기동 때 채운다: embedded 는 무작위, external 은 키 저장소 `db/password`. 파일에 쓰지 않는다.
    #[serde(skip)]
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExternalDb {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database_prefix: String,
}

impl Default for ExternalDb {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 5432,
            user: "tting_os".into(),
            database_prefix: "tting_os".into(),
        }
    }
}

impl Default for DbSettings {
    fn default() -> Self {
        Self {
            mode: DbMode::Embedded,
            port: 7992,
            external: ExternalDb::default(),
            password: String::new(),
        }
    }
}

impl DbSettings {
    pub fn host(&self) -> &str {
        match self.mode {
            DbMode::Embedded => "127.0.0.1",
            DbMode::External => &self.external.host,
        }
    }
    pub fn effective_port(&self) -> u16 {
        match self.mode {
            DbMode::Embedded => self.port,
            DbMode::External => self.external.port,
        }
    }
    pub fn user(&self) -> &str {
        match self.mode {
            DbMode::Embedded => "tting_os",
            DbMode::External => &self.external.user,
        }
    }
    pub fn database(&self, db: &str) -> String {
        match self.mode {
            DbMode::Embedded => db.to_string(),
            DbMode::External => format!("{}_{db}", self.external.database_prefix),
        }
    }
    pub fn url(&self, db: &str) -> String {
        format!(
            "postgres://{}:{}@{}:{}/{}",
            self.user(),
            self.password,
            self.host(),
            self.effective_port(),
            self.database(db)
        )
    }
}

/// 배치 한 번에 넣는 항목 수·글자 수 한도.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatchLimit {
    pub items: usize,
    pub chars: usize,
}

impl BatchLimit {
    pub fn default_for(stage: &str) -> Self {
        let (items, chars) = match stage {
            "enrich" => (50, 60_000),
            "digest" => (10, 120_000),
            "grounding" => (5, 60_000),
            "knowledge" => (20, 60_000),
            "promises" => (10, 120_000),
            "watch" => (5, 120_000),
            "notices" => (20, 60_000),
            _ => (20, 60_000),
        };
        Self { items, chars }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingSettings {
    /// 임베딩 라우터 (OpenAI 호환 `/v1/embeddings`). 없으면 임베딩 없이 어휘·구조 채널만 쓴다.
    pub router_url: Option<String>,
    pub router_model: String,
    pub router_headers: BTreeMap<String, String>,
}

impl Default for EmbeddingSettings {
    fn default() -> Self {
        Self {
            router_url: None,
            router_model: "google/gemini-embedding-2".into(),
            router_headers: BTreeMap::new(),
        }
    }
}

/// `@tting-os/outputs` 허용목록. 기본은 아무것도 보내지 않는다.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    pub enabled: bool,
    pub slack_dm_user: Option<String>,
    pub linear_team: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TtingSettings {
    pub api_url: String,
    /// 공개 MCP. 로그인 · 클라우드 실행이 이 주소의 OAuth 를 쓴다.
    pub mcp_url: String,
    pub region: String,
    /// 1회 사용 · 바로 사용 상품을 tting 에서 실행해도 되는가.
    pub cloud_runs: bool,
    /// 끄면 계정 연결이 tting 공용 OAuth 단계를 건너뛴다.
    pub shared_oauth: bool,
}

impl Default for TtingSettings {
    fn default() -> Self {
        Self {
            api_url: "https://api.tting.ai".into(),
            mcp_url: "https://mcp.tting.ai/mcp".into(),
            region: "auto".into(),
            cloud_runs: true,
            shared_oauth: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceConfig {
    pub name: String,
    pub projects: Vec<ProjectConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub name: String,
    pub git: Option<GitSource>,
    pub tting: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GitSource {
    pub url: String,
    pub branch: Option<String>,
}

/// 플러그인별 섹션은 `plugins.<id>` 아래 `sections` 로 남는다.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginSettings {
    pub repo: String,
    pub channel: String,
    pub auto_update: bool,
    pub github_token_secret_ref: Option<String>,
    #[serde(flatten)]
    pub sections: BTreeMap<String, Value>,
}

impl Default for PluginSettings {
    fn default() -> Self {
        Self {
            repo: "VMS-Holdings/tting-os-plugin".into(),
            channel: "stable".into(),
            auto_update: true,
            github_token_secret_ref: None,
            sections: BTreeMap::new(),
        }
    }
}

/// 모델 제공자. API 키는 키 저장소 `providers/<id>/api_key`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    /// `api_key` | `cli_login` | `tting_gateway` | `off`
    pub mode: String,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self { mode: "off".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PortSettings {
    pub app: u16,
    pub memory: u16,
}

impl Default for PortSettings {
    fn default() -> Self {
        Self {
            app: tting_os_base::ports::APP_PORT,
            memory: tting_os_base::ports::MEMORY_PORT,
        }
    }
}

/// 서버 주소는 여기서만 만든다. 개발 · 워치독이 넘긴 `TTING_OS_APP_PORT` · `TTING_OS_MEMORY_PORT` 가 설정보다 앞선다.
impl PortSettings {
    pub fn app_port(&self) -> u16 {
        tting_os_base::ports::env_port("TTING_OS_APP_PORT", self.app)
    }
    pub fn memory_port(&self) -> u16 {
        tting_os_base::ports::env_port("TTING_OS_MEMORY_PORT", self.memory)
    }
    pub fn app_url(&self) -> String {
        loopback_url(self.app_port())
    }
    pub fn memory_url(&self) -> String {
        loopback_url(self.memory_port())
    }
}

fn loopback_url(port: u16) -> String {
    format!("http://{}:{port}", tting_os_base::ports::HOST)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetrySettings {
    pub crash_reports: bool,
    pub usage: bool,
}
