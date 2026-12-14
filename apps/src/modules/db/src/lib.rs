//! 저장 계층. 표 SQL 은 표마다 주인 크레이트만 쓴다. SQLite 원본(`sqlite`)으로 옮기는 동안 Postgres 3-DB 코드가 함께 있다.

mod sqlite;

use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{Postgres, Transaction};
use tting_os_base::{AppError, AppResult};
use tting_os_config::DbSettings;

pub use rusqlite;
pub use sqlite::*;
pub use sqlx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Db {
    App,
    Memory,
    Kg,
}

impl Db {
    pub fn name(self) -> &'static str {
        match self {
            Db::App => "app",
            Db::Memory => "memory",
            Db::Kg => "kg",
        }
    }
}

static APP_MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("../../../db/migrations/app");
static MEMORY_MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("../../../db/migrations/memory");
static KG_MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("../../../db/migrations/kg");

pub async fn connect(settings: &DbSettings, db: Db) -> AppResult<PgPool> {
    let opts: PgConnectOptions = settings
        .url(db.name())
        .parse()
        .map_err(|e| AppError::internal(format!("db url: {e}")))?;
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(opts)
        .await
        .map_err(|e| {
            AppError::unavailable(format!("Postgres `{}` connection failed: {e}", db.name()))
        })
}

async fn migrate(pool: &PgPool, db: Db) -> AppResult<()> {
    let m = match db {
        Db::App => &APP_MIGRATIONS,
        Db::Memory => &MEMORY_MIGRATIONS,
        Db::Kg => &KG_MIGRATIONS,
    };
    m.run(pool)
        .await
        .map_err(|e| AppError::internal(format!("{} migration failed: {e}", db.name())))?;
    tracing::info!(db = db.name(), "migrated");
    Ok(())
}

/// 트랜잭션 안에서 키별 직렬화 (`pg_advisory_xact_lock(hashtext(key))`).
/// `chat_messages.seq` 경합 방지처럼 같은 키의 쓰기를 한 줄로 세운다.
pub async fn advisory_xact_lock(tx: &mut Transaction<'_, Postgres>, key: &str) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(key)
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// `.map_err(db_err)`: 행 없음 → not_found, 유일 제약 → conflict, 디스크 부족 · 읽기 전용 → 문구 키가 붙은 unavailable.
pub fn db_err<E: DbError>(e: E) -> AppError {
    e.into_app_error()
}

pub trait DbError {
    fn into_app_error(self) -> AppError;
}

impl DbError for sqlx::Error {
    fn into_app_error(self) -> AppError {
        match &self {
            sqlx::Error::RowNotFound => AppError::not_found("row"),
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                AppError::conflict(d.message().to_string())
            }
            _ => AppError::internal(self),
        }
    }
}

impl DbError for rusqlite::Error {
    fn into_app_error(self) -> AppError {
        use rusqlite::ErrorCode;
        if let rusqlite::Error::QueryReturnedNoRows = self {
            return AppError::not_found("row");
        }
        match self.sqlite_error_code() {
            Some(ErrorCode::DiskFull) => AppError::unavailable(format!("disk is full: {self}"))
                .with_key(STORAGE_FULL_KEY, Default::default()),
            Some(ErrorCode::ConstraintViolation)
                if matches!(&self, rusqlite::Error::SqliteFailure(f, _)
                    if f.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                        || f.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY) =>
            {
                AppError::conflict(self.to_string())
            }
            _ => AppError::internal(self),
        }
    }
}

/// 서버가 DB 없이도 뜰 수 있게 한다 (Settings·Doctor 화면은 DB 없이도 열려야 한다).
pub async fn try_connect_migrated(settings: &DbSettings, db: Db) -> Option<PgPool> {
    let pool = async {
        let pool = connect(settings, db).await?;
        migrate(&pool, db).await?;
        AppResult::Ok(pool)
    };
    match pool.await {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!(db = db.name(), error = %e, "starting without db");
            None
        }
    }
}

/// 시험용: 새 DB 를 만들어 마이그레이션까지 한 풀. `TTING_OS_TEST_PG_URL`(예: `postgres://u:p@127.0.0.1:55432`)
/// 이 없으면 `None` (시험은 건너뛴다).
#[cfg(feature = "testing")]
pub async fn testing_db(db: Db) -> Option<PgPool> {
    let base = std::env::var("TTING_OS_TEST_PG_URL").ok()?;
    let base = base.trim_end_matches('/').to_string();
    let admin_opts: PgConnectOptions = format!("{base}/postgres").parse().expect("test url");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(admin_opts)
        .await
        .expect("test admin connect");
    drop_stale_test_dbs(&admin).await;
    let name = format!(
        "test_{}_{}",
        db.name(),
        tting_os_base::ids::new_id().to_lowercase()
    );
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .expect("create test db");
    let opts: PgConnectOptions = format!("{base}/{name}").parse().expect("url");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .expect("test connect");
    for ext in ["pg_trgm", "vector"] {
        let _ = sqlx::query(&format!("CREATE EXTENSION IF NOT EXISTS {ext}"))
            .execute(&pool)
            .await;
    }
    migrate(&pool, db).await.expect("test migrate");
    Some(pool)
}

/// 오래된 시험 DB 정리. 이름의 ULID 시각이 30분 넘었고 접속이 없는 것만 지운다
/// (다른 프로세스가 돌리는 시험 DB 는 건드리지 않는다).
#[cfg(feature = "testing")]
async fn drop_stale_test_dbs(admin: &PgPool) {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT d.datname FROM pg_database d
         WHERE d.datname LIKE 'test\\_%'
           AND NOT EXISTS (SELECT 1 FROM pg_stat_activity a WHERE a.datname = d.datname)",
    )
    .fetch_all(admin)
    .await
    .unwrap_or_default();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    for (name,) in rows {
        let Some(ulid) = name
            .rsplit('_')
            .next()
            .and_then(|s| ulid::Ulid::from_string(&s.to_uppercase()).ok())
        else {
            continue;
        };
        if now_ms.saturating_sub(ulid.timestamp_ms()) < 30 * 60 * 1000 {
            continue;
        }
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS \"{name}\""))
            .execute(admin)
            .await;
    }
}
