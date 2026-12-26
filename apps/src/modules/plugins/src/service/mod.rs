//! PluginService — 레지스트리 · 설치/업데이트/롤백(직렬 큐) · 권한 동의 · 활성 인스턴스 · tick · 새 버전 알림.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, RwLock};
use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::EditOp;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::{SecretKey, SecretString};
use tting_task_manager_server_kit::NoticeLevel;

use crate::host::{Proc, Reverse, SpawnSpec, USER_ERROR};
use crate::locale::Messages;
use crate::manifest::Manifest;
use crate::registry::{self, Asset, RegPlugin, Registry, Remote};
use crate::state::{self, PluginState, States};

const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const ACTIVATE_TIMEOUT: Duration = Duration::from_secs(60);
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
const REGISTRY_TTL_H: i64 = 6;
const NOT_CONNECTED: i64 = -32001;
const NOTIFY_MAX_CHARS: usize = 300;
const TICK_TIMEOUT: Duration = Duration::from_secs(50);
/// `lang_changed` · `config_changed` 처럼 알리기만 하는 요청.
const NOTIFY_TIMEOUT: Duration = Duration::from_secs(10);

struct Instance {
    manifest: Manifest,
    dir: PathBuf,
    dev: bool,
    proc: Option<Arc<Proc>>,
    methods: Vec<String>,
    tick: bool,
    page: bool,
    events: bool,
    /// `activate` 가 선언한 도구 (MCP 모양 + `ask`)
    tools: Vec<Value>,
    /// 앱과 함께 묶여 나가는 `window`. 프로세스 · 데이터 폴더가 없고 문구는 앱 문구다.
    builtin: bool,
}

struct CachedRegistry {
    reg: Arc<Registry>,
    fetched_at: DateTime<Utc>,
}

struct Staged {
    dir: PathBuf,
    manifest: Manifest,
}

pub struct PluginService {
    ctx: Arc<Ctx>,
    remote: Remote,
    keys: Vec<String>,
    platform: String,
    app_version: Option<String>,
    instances: RwLock<HashMap<String, Arc<Instance>>>,
    ops: Mutex<()>,
    registry: RwLock<Option<CachedRegistry>>,
    registry_error: std::sync::RwLock<Option<String>>,
    staged: Mutex<HashMap<String, Staged>>,
    lang: std::sync::RwLock<String>,
    me: Weak<PluginService>,
    app_rpc: std::sync::OnceLock<Weak<tting_task_manager_server_kit::Rpc>>,
    grants_changed: tokio::sync::Notify,
    about_locks: std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>,
    country: tting_task_manager_tting::CountryCache,
    builtin: Arc<Instance>,
    tools: tools::ToolTable,
}

pub(crate) fn not_installed(id: &str) -> AppError {
    AppError::not_found(format!("plugin {id} is not installed"))
        .with_key("server.error.plugin_not_installed", vars(&[("id", id)]))
}

fn not_in_registry(id: &str) -> AppError {
    AppError::not_found(format!("plugin {id} is not in the registry"))
        .with_key("server.error.plugin_not_in_registry", vars(&[("id", id)]))
}

fn not_running(id: &str) -> AppError {
    AppError::not_found(format!("plugin {id} is not running"))
        .with_key("server.error.plugin_not_running", vars(&[("id", id)]))
}

fn delisted(id: &str) -> AppError {
    AppError::forbidden(format!("plugin {id} is delisted"))
        .with_key("server.error.plugin_delisted", vars(&[("id", id)]))
}

fn secret_key(id: &str, key: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&state::secret_ref(id, key))
}

impl PluginService {
    pub fn new(ctx: Arc<Ctx>, remote: Remote, keys: Vec<String>) -> Arc<Self> {
        let app =
            tting_task_manager_base::RELEASE.then(|| tting_task_manager_base::VERSION.to_string());
        Self::with_app_version(ctx, remote, keys, app)
    }

    /// `app_version` 이 None 이면 레지스트리의 최소 앱 버전을 보지 않는다 (개발 빌드).
    pub fn with_app_version(
        ctx: Arc<Ctx>,
        remote: Remote,
        keys: Vec<String>,
        app_version: Option<String>,
    ) -> Arc<Self> {
        let lang = ctx.lang();
        Arc::new_cyclic(|me| Self {
            ctx,
            remote,
            keys,
            platform: tting_task_manager_platform::platform_name().to_string(),
            app_version,
            instances: RwLock::default(),
            ops: Mutex::new(()),
            registry: RwLock::default(),
            registry_error: Default::default(),
            staged: Mutex::default(),
            lang: std::sync::RwLock::new(lang),
            me: me.clone(),
            app_rpc: std::sync::OnceLock::new(),
            grants_changed: tokio::sync::Notify::new(),
            about_locks: Default::default(),
            country: Default::default(),
            builtin: Arc::new(Instance {
                manifest: crate::builtin_manifest(),
                dir: PathBuf::new(),
                dev: false,
                proc: None,
                methods: vec![],
                tick: false,
                page: false,
                events: false,
                tools: vec![],
                builtin: true,
            }),
            tools: Default::default(),
        })
    }

    fn repo(&self) -> String {
        self.ctx.config().plugins.repo
    }

    fn read_state(&self) -> States {
        state::read(&self.ctx.paths)
    }

    fn update_state(&self, id: &str, f: impl FnOnce(&mut PluginState)) -> AppResult<PluginState> {
        let mut s = state::read_for_update(&self.ctx.paths)?;
        let e = s.entry(id.to_string()).or_default();
        f(e);
        let out = e.clone();
        state::write(&self.ctx.paths, &s)?;
        Ok(out)
    }

    fn installed_dir(&self, id: &str, ver: &str) -> PathBuf {
        state::installed_dir(&self.ctx.paths, id, ver)
    }

    fn user_skills_root(&self, id: &str) -> PathBuf {
        state::user_skills_dir(&self.ctx.paths, id)
    }

    fn lang(&self) -> String {
        self.lang.read().expect("lang").clone()
    }

    fn page_base(&self, id: &str) -> String {
        format!("{}/plugins/{id}", self.ctx.config().ports.app_url())
    }

    /// 플러그인 문구. 내장 `window` 는 매니페스트의 `$t:` 키를 앱 문구로 푼다.
    fn messages(&self, inst: &Instance) -> Messages {
        if !inst.builtin {
            return Messages::load(&inst.dir, &self.lang());
        }
        let m = &inst.manifest;
        let lang = self.lang();
        let labels = m.views.iter().map(|v| v.label.as_str());
        let out: Map<String, Value> = [m.name.as_str()]
            .into_iter()
            .chain(m.description.as_deref())
            .chain(labels)
            .map(|s| {
                let k = crate::locale::strip_t(s);
                (
                    k.to_string(),
                    json!(self.ctx.i18n.t(&lang, k, &Default::default())),
                )
            })
            .collect();
        Messages::from_value(Value::Object(out))
    }

    fn changed(&self) {
        self.ctx.events.changed("plugins");
    }

    /// 화면이 누르면 `screen` 의 그 플러그인으로 간다.
    fn notice(&self, level: NoticeLevel, key: &str, vars: Value, screen: &str, id: &str) {
        self.ctx
            .events
            .notice(level, key, vars, Some(json!({"screen": screen, "key": id})));
    }
}

mod about;
mod catalog;
mod drops;
mod grants;
mod install;
mod list;
mod run;
mod saves;
mod settings;
mod tools;
mod updates;
mod views;

use updates::update_subject;

/// 플러그인 프로세스 환경변수. 비밀 · `.env` 경로는 넘기지 않는다.
pub(crate) fn plugin_env(
    paths: &tting_task_manager_config::Paths,
    m: &Manifest,
    dir: &Path,
    lang: &str,
) -> Vec<(String, String)> {
    let s = |p: PathBuf| p.to_string_lossy().to_string();
    let tmp = s(paths.plugin_data_dir(&m.id).join(crate::storage::TMP_DIR));
    let mut env = vec![
        ("TTING_TASK_MANAGER_PLUGIN_ID".into(), m.id.clone()),
        (
            "TTING_TASK_MANAGER_PLUGIN_VERSION".into(),
            m.version.clone(),
        ),
        ("TTING_TASK_MANAGER_PLUGIN_DIR".into(), s(dir.to_path_buf())),
        (
            "TTING_TASK_MANAGER_PLUGIN_DATA".into(),
            s(paths.plugin_data_dir(&m.id)),
        ),
        (
            "TTING_TASK_MANAGER_SKILLS_DIR".into(),
            s(state::user_skills_dir(paths, &m.id)),
        ),
        (
            "TTING_TASK_MANAGER_PLUGIN_DB".into(),
            s(paths.plugin_db_file(&m.id)),
        ),
        ("TTING_TASK_MANAGER_LANG".into(), lang.to_string()),
        (
            "PATH".into(),
            tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref())
                .to_string_lossy()
                .to_string(),
        ),
    ];
    env.extend(["TMPDIR", "TMP", "TEMP"].map(|k| (k.to_string(), tmp.clone())));
    env
}

/// 클라이언트별 MCP 등록 명령. 플러그인이 업데이트돼도 명령은 그대로다.
pub fn mcp_command(client: &str, name: &str, id: &str) -> AppResult<String> {
    let server = format!("tting-task-manager-{name}");
    Ok(match client {
        "claude" => format!("claude mcp add --scope user {server} -- tting-task-manager plugin-mcp {id}"),
        "codex" => format!("codex mcp add {server} -- tting-task-manager plugin-mcp {id}"),
        "gemini" => format!("gemini mcp add --scope user {server} tting-task-manager plugin-mcp {id}"),
        "generic" => {
            json!({"mcpServers": {server: {"command": "tting-task-manager", "args": ["plugin-mcp", id]}}})
                .to_string()
        }
        other => {
            return Err(AppError::invalid(format!("unknown client {other}"))
                .with_key("server.error.plugin_mcp_client", vars(&[("client", other)])));
        }
    })
}
