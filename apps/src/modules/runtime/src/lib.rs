//! 서버 실행 맥락. 모든 도메인 크레이트는 `Arc<Ctx>` 를 받아
//! `rpc(ctx) -> Rpc`, `tools(ctx, &mut ToolRegistry)`, `spawn_loops(ctx)` 를 내놓는다.

mod plugin_tools;

use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_db::{DbFile, Store};
use tting_task_manager_i18n::{Catalog, Vars};
use tting_task_manager_secrets::{KeyringStore, SecretStore};
use tting_task_manager_server_kit::{EventBus, NoticeLevel, Rpc};
use tting_task_manager_skills::SharedSkills;

pub use plugin_tools::{
    Approved, Ask, Card, CardFuture, CardRow, PLUGIN_MCP_PATH, PluginServer, PluginTool,
    PluginTools, plugin_tool,
};

pub struct Ctx {
    pub paths: Paths,
    pub secrets: Arc<dyn SecretStore>,
    pub i18n: Arc<Catalog>,
    config: RwLock<Config>,
    pub stores: Stores,
    pub skills: SharedSkills,
    pub events: EventBus,
    /// 보내기 루프가 보내기 시작한 때. 스위치가 꺼져 있거나 루프가 아직 돌지 않았으면 `None`
    pub sending_since: Mutex<Option<SystemTime>>,
    plugin_namer: OnceLock<PluginNamer>,
    plugin_tools: OnceLock<Weak<dyn PluginTools>>,
    rpc: OnceLock<Weak<Rpc>>,
}

/// 플러그인 id → 지금 화면 언어의 표시 이름. plugins 크레이트가 단다.
pub type PluginNamer = fn(&Ctx, &str) -> Option<String>;

/// SQLite 원본. 앱 서버가 둘 다 쓰기로 연다. 파일마다 쓰는 연결은 하나다.
#[derive(Clone, Default)]
pub struct Stores {
    pub app: Option<Store>,
    pub memory: Option<Store>,
}

impl Ctx {
    /// 설정을 읽고 원본 파일 둘과 키 저장소를 연다. 열지 못해도 서버는 뜬다 (health · settings · doctor).
    /// 키 저장소는 앱 서버만 연다: 서명이 바뀔 때마다 여는 프로세스 수만큼 허락 창이 뜬다.
    pub async fn boot(paths: Paths, config: Config) -> Arc<Self> {
        let store = Arc::new(KeyringStore::new());
        let preload = store.clone();
        tokio::spawn(async move {
            if let Err(e) = preload.load().await {
                tracing::warn!(error = %e, "credential store not loaded at boot");
            }
        });
        let secrets: Arc<dyn SecretStore> = store;
        let stores = Stores {
            app: open(DbFile::App, &paths).await,
            memory: open(DbFile::Memory, &paths).await,
        };
        Self::build(paths, config, secrets, stores)
    }

    pub fn for_test(paths: Paths, config: Config, stores: Stores) -> Arc<Self> {
        let secrets: Arc<dyn SecretStore> =
            Arc::new(tting_task_manager_secrets::MemoryStore::default());
        Self::build(paths, config, secrets, stores)
    }

    pub fn build(
        paths: Paths,
        config: Config,
        secrets: Arc<dyn SecretStore>,
        stores: Stores,
    ) -> Arc<Self> {
        let skills = SharedSkills::new(paths.code_skills_dir(), paths.user_skills_dir());
        // 시험이 `parse` 로 만든 설정에도 로컬 vault 를 채운다 (`load` 는 이미 채웠다).
        let mut config = config;
        tting_task_manager_config::apply_local_vaults(&mut config, &paths);
        Arc::new(Self {
            paths,
            secrets,
            i18n: Arc::new(Catalog::embedded()),
            config: RwLock::new(config),
            stores,
            skills,
            events: EventBus::new(),
            sending_since: Mutex::new(None),
            plugin_namer: OnceLock::new(),
            plugin_tools: OnceLock::new(),
            rpc: OnceLock::new(),
        })
    }

    pub fn config(&self) -> Config {
        self.config.read().expect("config lock").clone()
    }

    /// 지금 화면 언어 (설정 → OS 언어 → en).
    pub fn lang(&self) -> String {
        let sys = tting_task_manager_platform::system_locale();
        tting_task_manager_i18n::resolve_language(self.config().language(), sys.as_deref())
    }

    /// 스킬의 `{{language}}` 자리에 넣는 이름.
    pub fn lang_label(&self) -> String {
        tting_task_manager_i18n::language_label(&self.lang())
    }

    pub fn t(&self, key: &str, vars: &Vars) -> String {
        self.i18n.t(&self.lang(), key, vars)
    }

    pub fn reload_config(&self) -> AppResult<()> {
        let c = tting_task_manager_config::load(&self.paths)?;
        *self.config.write().expect("config lock") = c;
        Ok(())
    }

    /// 계정 이름이 없을 때 그 소스(`slack` · `linear` …)의 첫 계정.
    pub fn account_for_source(&self, source: &str) -> Option<String> {
        self.config()
            .accounts
            .iter()
            .find(|(_, a)| a.source == source)
            .map(|(n, _)| n.clone())
    }

    /// 앱 서버가 만든 RPC 를 단다. 의존 방향이 거꾸로라 함수를 바로 부를 수 없는 모듈(app → memory 쪽)이 이름으로 부른다.
    pub fn set_rpc(&self, rpc: &Arc<Rpc>) {
        let _ = self.rpc.set(Arc::downgrade(rpc));
    }

    pub async fn call_rpc(&self, method: &str, args: Value) -> AppResult<Value> {
        let rpc = self
            .rpc
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| AppError::unavailable(format!("{method}: rpc is not ready")))?;
        rpc.call(method, args).await
    }

    /// 화면을 붙잡지 않게 `wait` 안에 답이 없거나 `memory.sqlite` 가 없으면 `None`.
    pub async fn call_rpc_within(
        &self,
        method: &str,
        args: Value,
        wait: Duration,
    ) -> AppResult<Option<Value>> {
        match tokio::time::timeout(wait, self.call_rpc(method, args)).await {
            Ok(Ok(v)) => Ok(Some(v)),
            Ok(Err(AppError::Unavailable(_))) => Ok(None),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                tracing::debug!(method, "rpc did not answer in time");
                Ok(None)
            }
        }
    }

    pub fn set_plugin_namer(&self, f: PluginNamer) {
        let _ = self.plugin_namer.set(f);
    }

    pub fn set_plugin_tools(&self, t: &Arc<dyn PluginTools>) {
        let _ = self.plugin_tools.set(Arc::downgrade(t));
    }

    pub fn plugin_tools(&self) -> Option<Arc<dyn PluginTools>> {
        self.plugin_tools.get().and_then(Weak::upgrade)
    }

    pub fn plugin_servers(&self) -> Vec<PluginServer> {
        self.plugin_tools().map(|t| t.servers()).unwrap_or_default()
    }

    /// 활동 기록 `actor` 가 `plugin:<id>` 면 그 플러그인의 표시 이름.
    pub fn actor_name(&self, actor: &str) -> Option<String> {
        if let Some(key) = actor.strip_prefix("connection:") {
            return self.config().connections.get(key).map(|c| c.name.clone());
        }
        let id = actor.strip_prefix("plugin:")?;
        self.plugin_namer.get().and_then(|f| f(self, id))
    }

    pub fn app_sqlite(&self) -> AppResult<&Store> {
        self.stores
            .app
            .as_ref()
            .ok_or_else(|| AppError::unavailable("app.sqlite is not open"))
    }
    pub fn memory_sqlite(&self) -> AppResult<&Store> {
        self.stores
            .memory
            .as_ref()
            .ok_or_else(|| AppError::unavailable("memory.sqlite is not open"))
    }
}

async fn open(file: DbFile, paths: &Paths) -> Option<Store> {
    match Store::open(file, file.path(paths), paths.backup_dir()).await {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!(db = file.name(), error = %e, "starting without sqlite");
            None
        }
    }
}

const BACKUP_CHECK_EVERY: Duration = Duration::from_secs(3600);

/// 이 프로세스가 쓰는 SQLite 파일의 하루 한 번 백업과, 저장소 알림(깨짐 · 디스크 부족 · 동기화 폴더)을 화면 알림으로 보내기.
pub fn spawn_store_loops(ctx: &Arc<Ctx>) {
    let writable: Vec<Store> = [&ctx.stores.app, &ctx.stores.memory]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    for store in writable {
        tokio::spawn(forward_alerts(ctx.events.clone(), store.clone()));
        let root = ctx.paths.backup_dir();
        every("db.backup", BACKUP_CHECK_EVERY, move || {
            let (store, root) = (store.clone(), root.clone());
            async move { store.backup_daily(root).await.map(drop) }
        });
    }
}

async fn forward_alerts(events: EventBus, store: Store) {
    let mut rx = store.watch_alerts();
    let mut sent = Vec::new();
    loop {
        let now = rx.borrow_and_update().clone();
        for a in now.iter().filter(|a| !sent.contains(*a)) {
            let level = if a.is_error() {
                NoticeLevel::Error
            } else {
                NoticeLevel::Warn
            };
            events.notice(level, a.key(), a.vars(store.file()), None);
        }
        sent = now;
        if rx.changed().await.is_err() {
            return;
        }
    }
}

/// `Unavailable` 은 계정 · DB 가 없는 "할 일 없음"과 바깥 장애를 함께 뜻한다. 바뀔 때만 info, 되풀이는 debug.
#[derive(Default)]
struct TickLog {
    last_unavailable: Option<String>,
}

impl TickLog {
    fn level(&mut self, r: &AppResult<()>) -> Option<tracing::Level> {
        let (next, level) = match r {
            Ok(()) => (None, None),
            Err(e @ AppError::Unavailable(_)) => {
                let msg = e.to_string();
                let level = if self.last_unavailable.as_ref() == Some(&msg) {
                    tracing::Level::DEBUG
                } else {
                    tracing::Level::INFO
                };
                (Some(msg), Some(level))
            }
            Err(_) => (None, Some(tracing::Level::WARN)),
        };
        self.last_unavailable = next;
        level
    }

    fn record(&mut self, loop_name: &str, r: AppResult<()>) {
        let (level, Err(e)) = (self.level(&r), &r) else {
            return;
        };
        match level {
            Some(tracing::Level::WARN) => tracing::warn!(loop_name, error = %e, "loop tick failed"),
            Some(tracing::Level::INFO) => {
                tracing::info!(loop_name, error = %e, "loop tick skipped: unavailable")
            }
            _ => tracing::debug!(loop_name, error = %e, "loop tick skipped: unavailable"),
        }
    }
}

const NO_LOOPS_ENV: &str = "TTING_TASK_MANAGER_NO_LOOPS";

pub fn loops_disabled() -> bool {
    std::env::var_os(NO_LOOPS_ENV).is_some()
}

/// 설정 `loops.<setting>` 을 회차마다 읽는 주기 루프: 꺼져 있으면 쉬고, 간격을 바꾸면 다음 회차부터 따른다.
pub fn every_setting<F, Fut>(
    ctx: Arc<Ctx>,
    setting: &'static str,
    f: F,
) -> tokio::task::JoinHandle<()>
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    tokio::spawn(async move {
        if loops_disabled() {
            return;
        }
        let mut log = TickLog::default();
        loop {
            let plan = ctx.config().loop_plan(setting);
            if plan.enabled {
                log.record(setting, f().await);
            }
            tokio::time::sleep(plan.every).await;
        }
    })
}

/// 주기 루프. 실패해도 루프는 계속 돈다.
pub fn every<F, Fut>(name: &'static str, period: Duration, f: F) -> tokio::task::JoinHandle<()>
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    tokio::spawn(async move {
        if loops_disabled() {
            return;
        }
        let mut t = tokio::time::interval(period);
        t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut log = TickLog::default();
        loop {
            t.tick().await;
            log.record(name, f().await);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::Level;

    #[tokio::test]
    async fn store_alerts_become_notices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.sqlite");
        std::fs::write(&path, vec![7u8; 4096]).unwrap();
        let store = Store::open(DbFile::App, path, dir.path().join("backup"))
            .await
            .unwrap();
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        tokio::spawn(forward_alerts(bus.clone(), store));
        let ev = rx.recv().await.unwrap();
        assert_eq!(ev.kind, "notice");
        assert_eq!(ev.data["key"], "server.notice.storage_corrupt");
        assert_eq!(ev.data["vars"]["file"], "app.sqlite");
        assert_eq!(ev.data["level"], "error");
    }

    #[test]
    fn unavailable_logged_once_per_run() {
        let mut log = TickLog::default();
        let down = || Err(AppError::unavailable("token refresh failed"));
        assert_eq!(log.level(&down()), Some(Level::INFO));
        assert_eq!(log.level(&down()), Some(Level::DEBUG));
        assert_eq!(
            log.level(&Err(AppError::unavailable("no account"))),
            Some(Level::INFO)
        );
        assert_eq!(log.level(&Ok(())), None);
        assert_eq!(log.level(&down()), Some(Level::INFO));
        assert_eq!(
            log.level(&Err(AppError::internal("boom"))),
            Some(Level::WARN)
        );
    }
}
