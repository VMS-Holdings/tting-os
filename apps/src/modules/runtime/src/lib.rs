//! 서버 실행 맥락. 모든 도메인 크레이트는 `Arc<Ctx>` 를 받아
//! `rpc(ctx) -> Rpc`, `tools(ctx, &mut ToolRegistry)`, `spawn_loops(ctx)` 를 내놓는다.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use tting_os_base::{AppError, AppResult};
use tting_os_config::{Config, DbMode, DbSettings, Paths};
use tting_os_db::Db;
use tting_os_db::sqlx::PgPool;
use tting_os_i18n::{Catalog, Vars};
use tting_os_secrets::{AppServerOnly, KeyringStore, SecretKey, SecretStore};
use tting_os_server_kit::{AgentClient, EventBus, INTERNAL_PATH};
use tting_os_skills::SharedSkills;

pub struct Ctx {
    pub paths: Paths,
    pub secrets: Arc<dyn SecretStore>,
    pub i18n: Arc<Catalog>,
    config: RwLock<Config>,
    pub app_db: Option<PgPool>,
    pub memory_db: Option<PgPool>,
    pub kg_db: Option<PgPool>,
    pub skills: SharedSkills,
    pub events: EventBus,
}

#[derive(Debug, Clone, Copy)]
pub struct Needs {
    pub app: bool,
    pub memory: bool,
    pub kg: bool,
    /// OS 키 저장소를 여는가. 앱 서버만 연다: 서명이 바뀔 때마다 여는 프로세스 수만큼 허락 창이 뜬다.
    pub keyring: bool,
}

pub const DB_PASSWORD_KEY: &str = "db/password";
/// 앱 서버 내부 RPC. 키 저장소를 열지 않는 프로세스가 외부 Postgres 비밀번호를 받아 간다.
pub const DB_PASSWORD_METHOD: &str = "settings.db_password";
/// 앱 서버가 키체인 허락 창을 기다리는 동안(30초)보다 넉넉히.
const APP_SERVER_WAIT: Duration = Duration::from_secs(90);
const APP_SERVER_POLL: Duration = Duration::from_secs(2);

impl Ctx {
    /// 설정을 읽고 필요한 DB 에 붙는다. DB 가 없어도 서버는 뜬다 (health · settings · doctor).
    pub async fn boot(needs: Needs) -> AppResult<Arc<Self>> {
        let paths = Paths::from_env();
        paths.ensure().map_err(AppError::internal)?;
        let config = tting_os_config::load(&paths)?;
        let (secrets, db): (Arc<dyn SecretStore>, _) = if needs.keyring {
            let store = Arc::new(KeyringStore::new());
            let preload = store.clone();
            tokio::spawn(async move {
                if let Err(e) = preload.load().await {
                    tracing::warn!(error = %e, "credential store not loaded at boot");
                }
            });
            let db = db_settings(&config, store.as_ref()).await;
            (store, db)
        } else {
            let db = db_settings_from_app(&config).await;
            (Arc::new(AppServerOnly), db)
        };
        let app_db = connect_if(needs.app, db.as_ref(), Db::App).await;
        let memory_db = connect_if(needs.memory, db.as_ref(), Db::Memory).await;
        let kg_db = connect_if(needs.kg, db.as_ref(), Db::Kg).await;
        Ok(Self::build(
            paths, config, secrets, app_db, memory_db, kg_db,
        ))
    }

    pub fn for_test(
        paths: Paths,
        config: Config,
        app_db: Option<PgPool>,
        memory_db: Option<PgPool>,
        kg_db: Option<PgPool>,
    ) -> Arc<Self> {
        let secrets: Arc<dyn SecretStore> = Arc::new(tting_os_secrets::MemoryStore::default());
        Self::build(paths, config, secrets, app_db, memory_db, kg_db)
    }

    pub fn build(
        paths: Paths,
        config: Config,
        secrets: Arc<dyn SecretStore>,
        app_db: Option<PgPool>,
        memory_db: Option<PgPool>,
        kg_db: Option<PgPool>,
    ) -> Arc<Self> {
        let skills = SharedSkills::new(paths.code_skills_dir(), paths.user_skills_dir());
        // 시험이 `parse` 로 만든 설정에도 로컬 vault 를 채운다 (`load` 는 이미 채웠다).
        let mut config = config;
        tting_os_config::apply_local_vaults(&mut config, &paths);
        Arc::new(Self {
            paths,
            secrets,
            i18n: Arc::new(Catalog::embedded()),
            config: RwLock::new(config),
            app_db,
            memory_db,
            kg_db,
            skills,
            events: EventBus::new(),
        })
    }

    pub fn config(&self) -> Config {
        self.config.read().expect("config lock").clone()
    }

    /// 지금 화면 언어 (설정 → OS 언어 → en).
    pub fn lang(&self) -> String {
        let sys = tting_os_platform::system_locale();
        tting_os_i18n::resolve_language(self.config().language(), sys.as_deref())
    }

    pub fn t(&self, key: &str, vars: &Vars) -> String {
        self.i18n.t(&self.lang(), key, vars)
    }

    pub fn reload_config(&self) -> AppResult<()> {
        let c = tting_os_config::load(&self.paths)?;
        *self.config.write().expect("config lock") = c;
        Ok(())
    }

    /// 지금 DB 접속 정보 (비밀번호 포함). DB 를 쓰지 않는 모드면 None. 백업 · 진단이 쓴다.
    pub async fn db_settings(&self) -> Option<DbSettings> {
        db_settings(&self.config(), self.secrets.as_ref()).await
    }

    /// 계정 이름이 없을 때 그 소스(`slack` · `linear` …)의 첫 계정.
    pub fn account_for_source(&self, source: &str) -> Option<String> {
        self.config()
            .accounts
            .iter()
            .find(|(_, a)| a.source == source)
            .map(|(n, _)| n.clone())
    }

    pub fn app(&self) -> AppResult<&PgPool> {
        self.app_db
            .as_ref()
            .ok_or_else(|| AppError::unavailable("app DB is not connected"))
    }
    pub fn memory(&self) -> AppResult<&PgPool> {
        self.memory_db
            .as_ref()
            .ok_or_else(|| AppError::unavailable("memory DB is not connected"))
    }
    pub fn kg(&self) -> AppResult<&PgPool> {
        self.kg_db
            .as_ref()
            .ok_or_else(|| AppError::unavailable("kg DB is not connected"))
    }
}

/// DB 접속 정보. embedded 는 사이드카가 아직 없으면 접속하지 않는다 (DB 없이 뜬다).
/// external 비밀번호는 키 저장소 `db/password` 에서만 읽는다.
async fn db_settings(config: &Config, secrets: &dyn SecretStore) -> Option<DbSettings> {
    let mut db = embedded_or_external(config)?;
    if db.mode == DbMode::External {
        let key = SecretKey::parse(DB_PASSWORD_KEY).ok()?;
        db.password = match secrets.get(&key).await {
            Ok(Some(p)) => p.expose().to_string(),
            _ => String::new(),
        };
    }
    Some(db)
}

/// 키 저장소를 열지 않는 프로세스. external 비밀번호는 앱 서버가 뜰 때까지 기다려 받는다.
async fn db_settings_from_app(config: &Config) -> Option<DbSettings> {
    let mut db = embedded_or_external(config)?;
    if db.mode == DbMode::External {
        db.password = password_from_app(&config.ports.app_url())
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "db password not received from the app server");
                String::new()
            });
    }
    Some(db)
}

async fn password_from_app(app: &str) -> AppResult<String> {
    let client = AgentClient::new(app, APP_SERVER_WAIT).path(INTERNAL_PATH);
    let started = std::time::Instant::now();
    loop {
        if let Some(v) = client
            .call_if_up(DB_PASSWORD_METHOD, serde_json::json!({}))
            .await?
        {
            return Ok(v["password"].as_str().unwrap_or_default().to_string());
        }
        if started.elapsed() > APP_SERVER_WAIT {
            return Err(AppError::unavailable("app server is not running"));
        }
        tokio::time::sleep(APP_SERVER_POLL).await;
    }
}

fn embedded_or_external(config: &Config) -> Option<DbSettings> {
    let mut db = config.db.clone();
    if db.mode == DbMode::Embedded {
        // 내장 Postgres 는 데스크톱이 띄우고 비밀번호를 환경으로 넘긴다.
        db.password = std::env::var("TTING_OS_EMBEDDED_PG_PASSWORD").ok()?;
    }
    Some(db)
}

async fn connect_if(need: bool, settings: Option<&DbSettings>, db: Db) -> Option<PgPool> {
    match (need, settings) {
        (true, Some(s)) => tting_os_db::try_connect_migrated(s, db).await,
        _ => None,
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

const NO_LOOPS_ENV: &str = "TTING_OS_NO_LOOPS";

fn loops_disabled() -> bool {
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
    async fn db_password_comes_from_the_app_server() {
        let mut rpc = tting_os_server_kit::Rpc::new();
        rpc.typed(DB_PASSWORD_METHOD, |_: serde_json::Value| async move {
            Ok::<_, AppError>(serde_json::json!({"password": "pw"}))
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = tting_os_server_kit::internal_route(Arc::new(rpc));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        assert_eq!(password_from_app(&base).await.unwrap(), "pw");

        let none = AppServerOnly;
        let key = SecretKey::parse(DB_PASSWORD_KEY).unwrap();
        assert_eq!(none.get(&key).await.unwrap_err().code(), "unavailable");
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
