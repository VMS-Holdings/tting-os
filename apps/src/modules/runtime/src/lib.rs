//! 서버 실행 맥락. 모든 도메인 크레이트는 `Arc<Ctx>` 를 받아
//! `rpc(ctx) -> Rpc`, `tools(ctx, &mut ToolRegistry)`, `spawn_loops(ctx)` 를 내놓는다.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use tting_os_base::{AppError, AppResult};
use tting_os_config::{Config, DbMode, DbSettings, Paths};
use tting_os_db::Db;
use tting_os_db::sqlx::PgPool;
use tting_os_i18n::{Catalog, Vars};
use tting_os_secrets::{KeyringStore, SecretKey, SecretStore};
use tting_os_server_kit::EventBus;
use tting_os_skills::SharedSkills;

pub struct Ctx {
    pub paths: Paths,
    /// OS 키 저장소 (02 §3). 비밀은 여기서만 읽고 쓴다.
    pub secrets: Arc<dyn SecretStore>,
    /// 서버 쪽 문구 (06 §3).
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
}

impl Ctx {
    /// 설정을 읽고 필요한 DB 에 붙는다. DB 가 없어도 서버는 뜬다 (health · settings · doctor).
    pub async fn boot(needs: Needs) -> AppResult<Arc<Self>> {
        let paths = Paths::from_env();
        paths.ensure().map_err(AppError::internal)?;
        let config = tting_os_config::load(&paths)?;
        let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore::new());
        let db = db_settings(&config, secrets.as_ref()).await;
        let app_db = connect_if(needs.app, db.as_ref(), Db::App).await;
        let memory_db = connect_if(needs.memory, db.as_ref(), Db::Memory).await;
        let kg_db = connect_if(needs.kg, db.as_ref(), Db::Kg).await;
        Ok(Self::build(
            paths, config, secrets, app_db, memory_db, kg_db,
        ))
    }

    /// 시험용: 메모리 키 저장소 · DB 없음.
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

    /// 주어진 경로 · 키 저장소 · 풀로 만든다.
    pub fn build(
        paths: Paths,
        config: Config,
        secrets: Arc<dyn SecretStore>,
        app_db: Option<PgPool>,
        memory_db: Option<PgPool>,
        kg_db: Option<PgPool>,
    ) -> Arc<Self> {
        let skills = SharedSkills::new(paths.code_skills_dir(), paths.user_skills_dir());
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

    /// 현재 설정 사본 (`reload_config` 뒤에는 새 값).
    pub fn config(&self) -> Config {
        self.config.read().expect("config lock").clone()
    }

    /// 지금 화면 언어 (설정 → OS 언어 → en).
    pub fn lang(&self) -> String {
        let sys = tting_os_platform::system_locale();
        tting_os_i18n::resolve_language(self.config().language(), sys.as_deref())
    }

    /// 서버 쪽 문구를 지금 언어로.
    pub fn t(&self, key: &str, vars: &Vars) -> String {
        self.i18n.t(&self.lang(), key, vars)
    }

    pub fn reload_config(&self) -> AppResult<()> {
        let mut c = tting_os_config::load(&self.paths)?;
        tting_os_config::apply_local_vaults(&mut c, &self.paths);
        *self.config.write().expect("config lock") = c;
        Ok(())
    }

    /// 지금 DB 접속 정보 (비밀번호 포함). DB 를 쓰지 않는 모드면 None. 백업 · 진단이 쓴다.
    pub async fn db_settings(&self) -> Option<DbSettings> {
        db_settings(&self.config(), self.secrets.as_ref()).await
    }

    /// 계정 토큰 (05 §1): 키 저장소 `accounts/<계정>/oauth` 의 `access_token` → `accounts/<계정>/token`.
    /// 토큰 갱신은 계정 연결 단계(S3)의 단일 갱신자가 맡는다. 여기서는 읽기만 한다.
    pub async fn account_token(&self, account: &str) -> Option<String> {
        let name = account.trim().to_ascii_lowercase();
        if let Ok(k) = SecretKey::parse(&format!("accounts/{name}/oauth"))
            && let Ok(Some(v)) = self.secrets.get(&k).await
        {
            let tok = serde_json::from_str::<serde_json::Value>(v.expose())
                .ok()
                .and_then(|j| j["access_token"].as_str().map(str::to_string));
            if let Some(t) = tok.filter(|t| !t.is_empty()) {
                return Some(t);
            }
        }
        let k = SecretKey::parse(&format!("accounts/{name}/token")).ok()?;
        match self.secrets.get(&k).await {
            Ok(Some(v)) if !v.is_empty() => Some(v.expose().to_string()),
            _ => None,
        }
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
    let mut db = config.db.clone();
    match db.mode {
        DbMode::Embedded => {
            // 내장 Postgres 는 데스크톱이 띄우고 비밀번호를 환경으로 넘긴다 (사이드카 단계에서 채운다).
            db.password = std::env::var("TTING_OS_EMBEDDED_PG_PASSWORD").ok()?;
        }
        DbMode::External => {
            let key = SecretKey::parse("db/password").ok()?;
            db.password = match secrets.get(&key).await {
                Ok(Some(p)) => p.expose().to_string(),
                _ => String::new(),
            };
        }
    }
    Some(db)
}

async fn connect_if(need: bool, settings: Option<&DbSettings>, db: Db) -> Option<PgPool> {
    match (need, settings) {
        (true, Some(s)) => tting_os_db::try_connect_migrated(s, db).await,
        _ => None,
    }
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
        loop {
            let plan = ctx.config().loop_plan(setting);
            if plan.enabled
                && let Err(e) = f().await
                && !matches!(e, AppError::Unavailable(_))
            {
                tracing::warn!(loop_name = setting, error = %e, "loop tick failed");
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
        let mut t = tokio::time::interval(period);
        t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            t.tick().await;
            if let Err(e) = f().await
                && !matches!(e, AppError::Unavailable(_))
            {
                tracing::warn!(loop_name = name, error = %e, "loop tick failed");
            }
        }
    })
}
