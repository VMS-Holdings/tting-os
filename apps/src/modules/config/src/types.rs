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
    /// Explorer 가 보여 줘도 된다고 사용자가 고른 이 컴퓨터의 폴더.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<DiskFolder>,
    /// 0.1.69(TNG-5521)가 쓴 `projects[]`. 읽을 때 `default` workspace 에 넣고, 앱 서버가 켜질 때 파일에서 지운다 (TNG-5526).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectConfig>,
    pub plugins: PluginSettings,
    pub ports: PortSettings,
    pub autostart: Option<bool>,
    pub telemetry: TelemetrySettings,
    pub vaults: BTreeMap<String, VaultConfig>,
    /// 연결(로그인 하나). 키는 바뀌지 않고, 이름은 사용자가 정한다.
    pub connections: BTreeMap<String, ConnectionConfig>,
    pub accounts: BTreeMap<String, AccountConfig>,
    pub people: Vec<Person>,
    pub models: Models,
    pub batches: BTreeMap<String, BatchLimit>,
    pub embeddings: EmbeddingSettings,
    pub outputs: OutputSettings,
    /// 영역별(일반 대화 · 할 일 대화방 · Run) 강도 · 도구 · 할 일 대화방 모델
    pub work: crate::Work,
    /// Run 역할: 기본 역할 덮기 + 내 역할
    pub roles: BTreeMap<String, crate::RoleConfig>,
    /// 시스템 배치 주기 (`collect` · `enrich` · `knowledge` · `knowledge_layers` · `watch`)
    pub loops: BTreeMap<String, crate::LoopSetting>,
    pub knowledge: KnowledgeSettings,
    pub skills: SkillSettings,
    pub watch: WatchSettings,
    /// 알림 종류마다 앱 알림 · OS 알림, 방해 금지 시간
    pub notifications: NotificationSettings,
    pub shortcuts: ShortcutSettings,
    pub assistant: AssistantSettings,
    pub runs: RunSettings,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Config {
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

    /// 빠른 대화를 여는 전역 단축키. 빈 글이면 끈 것이다.
    pub fn quick_chat_shortcut(&self) -> &str {
        self.shortcuts
            .quick_chat
            .as_deref()
            .map_or(tting_os_platform::QUICK_CHAT_SHORTCUT, str::trim)
    }

    pub fn me(&self) -> Option<&Person> {
        self.people.iter().find(|p| p.me)
    }

    /// 계정이 속한 연결의 `(키, 설정)`.
    pub fn connection_of(&self, account: &str) -> Option<(&String, &ConnectionConfig)> {
        let key = self.accounts.get(account)?.extra.get("connection")?;
        self.connections.get_key_value(key.as_str()?)
    }

    /// 연결의 계정 이름들.
    pub fn accounts_of(&self, connection: &str) -> Vec<&String> {
        self.accounts
            .iter()
            .filter(|(_, a)| a.extra.get("connection").and_then(Value::as_str) == Some(connection))
            .map(|(n, _)| n)
            .collect()
    }

    /// 연결에 한 번만 적은 값을 계정에서도 읽게 한다. 계정에 적힌 값이 앞선다.
    pub(crate) fn fill_accounts(&mut self) {
        for a in self.accounts.values_mut() {
            let key = a.extra.get("connection").and_then(Value::as_str);
            let Some(c) = key.and_then(|k| self.connections.get(k)) else {
                continue;
            };
            let mut inherit = vec![("provider", Value::from(c.provider.as_str()))];
            for (k, v) in [
                ("setup", &c.setup),
                ("method", &c.method),
                ("username", &c.username),
            ] {
                inherit.extend(v.as_deref().map(|v| (k, Value::from(v))));
            }
            inherit.extend(c.identity.clone().map(|v| ("identity", v)));
            for (k, v) in inherit {
                a.extra.entry(k.to_string()).or_insert(v);
            }
        }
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

/// 로그인 하나. 비밀은 키 저장소 `connections/<키>/*` 에 하나만 둔다.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionConfig {
    /// 화면과 AI 가 부르는 이름
    pub name: String,
    /// 언제 이 연결을 쓰나
    pub note: Option<String>,
    pub provider: String,
    pub setup: Option<String>,
    pub method: Option<String>,
    pub username: Option<String>,
    pub identity: Option<Value>,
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
    /// Atlassian 계정 id (Jira · Confluence 공통)
    pub atlassian: Option<String>,
    /// Notion 사용자 id
    pub notion: Option<String>,
    pub group: Option<String>,
}

/// 수집한 원문을 사람에 잇는 계정 id 칸. 이름이 곧 `identities.source` 다.
pub const PERSON_ID_FIELDS: [&str; 6] =
    ["email", "github", "linear", "slack", "atlassian", "notion"];

impl Person {
    pub fn id(&self, field: &str) -> Option<&str> {
        match field {
            "email" => self.email.as_deref(),
            "github" => self.github.as_deref(),
            "linear" => self.linear.as_deref(),
            "slack" => self.slack.as_deref(),
            "atlassian" => self.atlassian.as_deref(),
            "notion" => self.notion.as_deref(),
            _ => None,
        }
    }

    pub fn id_mut(&mut self, field: &str) -> Option<&mut Option<String>> {
        Some(match field {
            "email" => &mut self.email,
            "github" => &mut self.github,
            "linear" => &mut self.linear,
            "slack" => &mut self.slack,
            "atlassian" => &mut self.atlassian,
            "notion" => &mut self.notion,
            _ => return None,
        })
    }

    /// config.yml `people` 한 줄. 빈 칸은 쓰지 않는다 (명부를 통째로 다시 쓸 때).
    pub fn to_yaml(&self) -> serde_yaml::Mapping {
        let mut m = serde_yaml::Mapping::new();
        m.insert("handle".into(), self.handle.as_str().into());
        for (k, v) in [
            ("name", &self.name),
            ("email", &self.email),
            ("github", &self.github),
            ("linear", &self.linear),
            ("slack", &self.slack),
            ("atlassian", &self.atlassian),
            ("notion", &self.notion),
            ("group", &self.group),
        ] {
            if let Some(v) = v {
                m.insert(k.into(), v.as_str().into());
            }
        }
        if self.me {
            m.insert("me".into(), true.into());
        }
        m
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Models {
    pub conversation: String,
    /// 비우면 conversation.
    pub run: Option<String>,
    pub judge: String,
    pub batch: String,
    /// CLI 에서 모델 목록을 아직 읽지 못했을 때만 쓰는 목록.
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

/// 시스템 모델 역할. `models.<role>` 키와 같다.
pub const MODEL_ROLES: [&str; 4] = ["conversation", "run", "judge", "batch"];

/// 역할별 실제 모델(`run` 은 비었으면 conversation). 화면 · 플러그인 · MCP 가 같은 모양으로 받는다.
#[derive(Debug, Clone, Serialize)]
pub struct SystemModels {
    pub conversation: String,
    pub run: String,
    pub judge: String,
    pub batch: String,
}

impl Models {
    pub fn run_model(&self) -> &str {
        self.run
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.conversation)
    }

    pub fn system(&self) -> SystemModels {
        SystemModels {
            conversation: self.conversation.clone(),
            run: self.run_model().to_string(),
            judge: self.judge.clone(),
            batch: self.batch.clone(),
        }
    }
}

/// `skills:` 섹션.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillSettings {
    /// 사용자가 스킬을 모아 둔 폴더들 (폴더마다 `<이름>/SKILL.md`)
    pub dirs: Vec<String>,
}

/// `knowledge:` 섹션: 검색 재정렬 · 벡터 · 기간 요약 · 커뮤니티 · 지식을 뽑지 않을 이슈.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeSettings {
    pub rerank: RerankSettings,
    pub vector: VectorSettings,
    pub rollup: RollupSettings,
    pub community: CommunitySettings,
    /// 제목 · 프로젝트 · 저장소 이름에 이 말이 든 이슈에서는 지식을 뽑지 않는다
    pub skip_issues: Vec<String>,
}

impl KnowledgeSettings {
    /// `names` 가운데 하나라도 빼기로 한 말을 담고 있는가. 대소문자는 가리지 않는다.
    pub fn skips_issue<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        let words: Vec<String> = self
            .skip_issues
            .iter()
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();
        names.into_iter().any(|n| {
            let n = n.to_lowercase();
            words.iter().any(|w| n.contains(w))
        })
    }
}

/// 판정 모델 listwise 재정렬.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RerankSettings {
    pub enabled: bool,
    pub timeout_ms: u64,
    pub top_k: usize,
    /// 비우면 models.judge.
    pub model: Option<String>,
}

impl Default for RerankSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            timeout_ms: 3000,
            top_k: 12,
            model: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VectorSettings {
    /// 이진 양자화 전처리 기준(hot 벡터 수). 비우면 검색 크레이트 기본값.
    pub bq_threshold: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RollupSettings {
    /// 기간 요약에 모델을 쓸지.
    pub llm: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunitySettings {
    pub max_summaries: usize,
    pub min_size: usize,
}

impl Default for CommunitySettings {
    fn default() -> Self {
        Self {
            max_summaries: 5,
            min_size: 3,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    pub quick_chat: Option<String>,
}

/// AI 비서: ⌘ · Ctrl 을 누르고 있으면 나오는 비서.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantSettings {
    pub name: Option<String>,
    /// 성격과 말투. 비서 대화의 규칙에 그대로 들어간다.
    pub persona: Option<String>,
    /// 생김새. 캐릭터를 만들 때 본다.
    pub look: Option<String>,
    pub hold: HoldSettings,
    pub voice: VoiceSettings,
    pub desktop: DesktopAssistantSettings,
}

/// 바탕화면의 AI 비서: tting-os 창 밖, 화면 오른쪽 아래에 늘 떠 있는 비서.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopAssistantSettings {
    pub enabled: bool,
}

impl Default for DesktopAssistantSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    /// 끄면 더 눌러도 보이스 모드로 가지 않는다
    pub enabled: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HoldSettings {
    /// 누르기 시작해 비서가 나오기까지
    pub show_ms: u64,
    /// 비서가 나온 뒤 보이스 모드까지 더 누르는 시간
    pub voice_ms: u64,
}

impl Default for HoldSettings {
    fn default() -> Self {
        Self {
            show_ms: 3000,
            voice_ms: 3000,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RunSettings {
    /// 활동 피드로 할 일에 Run 을 자동으로 건다.
    pub auto_triggers: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchSettings {
    /// 하루 판정 모델 호출 상한. 비우면 watch 크레이트 기본값.
    pub daily_model_cap: Option<i64>,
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
}

impl Default for TtingSettings {
    fn default() -> Self {
        Self {
            api_url: "https://api.tting.ai".into(),
            mcp_url: "https://mcp.tting.ai/mcp".into(),
            region: "auto".into(),
            cloud_runs: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceConfig {
    pub name: String,
    pub projects: Vec<ProjectConfig>,
}

/// 사용자가 Explorer 에 내준 폴더 하나. `path` 는 실제 경로(링크를 푼 것)다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskFolder {
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git: Option<GitSource>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tting: bool,
    /// 사본을 두지 않고 제자리에서 일하는 폴더 (`folders` 로 내준 폴더나 그 아래).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GitSource {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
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

/// 알림 종류 하나: 앱 알림(종 목록 · 토스트)과 OS 알림, tting 알림함으로 보내기.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoticePref {
    pub app: bool,
    pub os: bool,
    pub tting: bool,
}

impl Default for NoticePref {
    fn default() -> Self {
        Self::BOTH
    }
}

impl NoticePref {
    pub const BOTH: Self = Self {
        app: true,
        os: true,
        tting: false,
    };
    pub const APP_ONLY: Self = Self {
        app: true,
        os: false,
        tting: false,
    };
    pub const EVERYWHERE: Self = Self {
        app: true,
        os: true,
        tting: true,
    };
}

/// `result` 만 `tting` 의 기본값이 켬이다. 그 칸이 없던 설정도 켠 것으로 읽는다.
fn result_pref<'de, D: serde::Deserializer<'de>>(d: D) -> Result<NoticePref, D::Error> {
    #[derive(Deserialize)]
    struct Written {
        app: Option<bool>,
        os: Option<bool>,
        tting: Option<bool>,
    }
    let w = Written::deserialize(d)?;
    let preset = NoticePref::EVERYWHERE;
    Ok(NoticePref {
        app: w.app.unwrap_or(preset.app),
        os: w.os.unwrap_or(preset.os),
        tting: w.tting.unwrap_or(preset.tting),
    })
}

/// 방해 금지 시간 (`HH:MM`, 이 컴퓨터 시각). `from` 이 `to` 보다 늦으면 자정을 넘긴다. OS 알림만 막는다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuietHours {
    pub enabled: bool,
    pub from: String,
    pub to: String,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self {
            enabled: false,
            from: "21:00".into(),
            to: "08:00".into(),
        }
    }
}

impl QuietHours {
    /// `minute` = 자정부터 지난 분.
    pub fn covers(&self, minute: u32) -> bool {
        let (Some(from), Some(to)) = (minute_of(&self.from), minute_of(&self.to)) else {
            return false;
        };
        self.enabled
            && if from <= to {
                (from..to).contains(&minute)
            } else {
                minute >= from || minute < to
            }
    }
}

/// `HH:MM` → 자정부터 지난 분.
pub fn minute_of(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && hhmm.len() == 5).then_some(h * 60 + m)
}

pub const NOTICE_KINDS: [&str; 8] = [
    "approval", "question", "result", "mail", "account", "work", "tting", "system",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub approval: NoticePref,
    pub question: NoticePref,
    #[serde(deserialize_with = "result_pref")]
    pub result: NoticePref,
    pub mail: NoticePref,
    pub account: NoticePref,
    pub work: NoticePref,
    /// tting 에서 받은 알림
    pub tting: NoticePref,
    pub system: NoticePref,
    pub quiet: QuietHours,
    /// 켜면 tting 으로 보낼 때 알림 내용도 싣는다. 끄면 종류만 보낸다.
    pub tting_text: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            approval: NoticePref::BOTH,
            question: NoticePref::BOTH,
            result: NoticePref::EVERYWHERE,
            mail: NoticePref::APP_ONLY,
            account: NoticePref::BOTH,
            work: NoticePref::APP_ONLY,
            tting: NoticePref::BOTH,
            system: NoticePref::BOTH,
            quiet: QuietHours::default(),
            tting_text: false,
        }
    }
}

impl NotificationSettings {
    /// 모르는 종류는 `system`.
    pub fn of(&self, kind: &str) -> NoticePref {
        match kind {
            "approval" => self.approval,
            "question" => self.question,
            "result" => self.result,
            "mail" => self.mail,
            "account" => self.account,
            "work" => self.work,
            "tting" => self.tting,
            _ => self.system,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetrySettings {
    pub crash_reports: bool,
    pub usage: bool,
}
