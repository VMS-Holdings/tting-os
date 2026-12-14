//! SQLite 원본 파일(`app.sqlite` · `memory.sqlite`). 파일마다 쓰기 연결 하나와 읽기 연결 묶음을 둔다.

mod migrate;
mod ops;
mod outbox;
mod query;
mod store;
mod types;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Paths;

pub use ops::{BACKUP_KEEP, day_dir, sync_service};
pub use outbox::{Op, OutboxRow, outbox};
pub use query::{RowExt, all, exec, first, like_pattern, scalar};
pub use store::Store;
pub use types::{Json, Ms, from_ms, to_ms};

pub const STORAGE_FULL_KEY: &str = "server.error.storage_full";
pub const STORAGE_READ_ONLY_KEY: &str = "server.error.storage_read_only";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbFile {
    App,
    Memory,
}

impl DbFile {
    pub fn name(self) -> &'static str {
        match self {
            DbFile::App => "app",
            DbFile::Memory => "memory",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            DbFile::App => "app.sqlite",
            DbFile::Memory => "memory.sqlite",
        }
    }

    pub fn path(self, paths: &Paths) -> PathBuf {
        match self {
            DbFile::App => paths.app_db_file(),
            DbFile::Memory => paths.memory_db_file(),
        }
    }

    /// 이 빌드가 아는 마지막 `user_version`.
    pub fn schema_version(self) -> u32 {
        migrate::list(self).len() as u32
    }

    /// 빈 파일에 이 빌드의 스키마를 만든다. 서버가 아닌 쪽(옛 Postgres 전환)이 파일을 채울 때 쓴다.
    pub fn init_schema(self, conn: &mut rusqlite::Connection) -> AppResult<()> {
        migrate::apply(conn, self, migrate::list(self), Path::new(""))
            .map_err(|a| AppError::internal(format!("{} schema: {a:?}", self.name())))
    }
}

/// 사용자에게 알릴 저장소 상태. `Corrupt` · `MigrationFailed` · `TooNew` 이면 그 파일은 읽기 전용으로 열려 있다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alert {
    Corrupt,
    MigrationFailed(String),
    TooNew { found: u32, known: u32 },
    SyncFolder(&'static str),
    DiskFull,
}

impl Alert {
    pub fn key(&self) -> &'static str {
        match self {
            Alert::Corrupt => "server.notice.storage_corrupt",
            Alert::MigrationFailed(_) => "server.notice.storage_migration_failed",
            Alert::TooNew { .. } => "server.notice.storage_too_new",
            Alert::SyncFolder(_) => "server.notice.storage_sync_folder",
            Alert::DiskFull => "server.notice.storage_full",
        }
    }

    pub fn vars(&self, file: DbFile) -> Value {
        match self {
            Alert::SyncFolder(service) => json!({ "service": service }),
            _ => json!({ "file": file.file_name() }),
        }
    }

    pub fn is_error(&self) -> bool {
        !matches!(self, Alert::SyncFolder(_))
    }
}
