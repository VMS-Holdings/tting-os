use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};
use tokio::sync::watch;
use tting_task_manager_base::{AppError, AppResult};

use super::{Alert, DbFile, STORAGE_FULL_KEY, STORAGE_READ_ONLY_KEY, migrate, ops};
use crate::db_err;

/// 백신 · 색인기 · 백업이 파일을 잠깐 잡아도 재시도한다.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_READERS: usize = 4;
/// 디스크가 가득 차 멈춘 뒤 이만큼 지나야 쓰기를 다시 해 본다.
const FULL_RETRY: Duration = Duration::from_secs(30);

/// SQLite 원본 파일 하나. 복제해도 같은 연결을 나눠 쓴다.
#[derive(Clone)]
pub struct Store(Arc<Inner>);

struct Inner {
    file: DbFile,
    path: PathBuf,
    /// `None` 이면 읽기 전용 (설계상 읽기만 하는 프로세스이거나, 파일이 깨졌거나 마이그레이션이 실패했다).
    writer: Option<Mutex<Connection>>,
    readers: Mutex<Vec<Connection>>,
    full_since: Mutex<Option<Instant>>,
    alerts: watch::Sender<Vec<Alert>>,
}

impl Store {
    /// 쓰는 쪽으로 연다: 무결성 검사 → 마이그레이션(직전 백업) 순. 파일이 깨졌거나 올리지 못하면
    /// 읽기 전용으로 열고 [`alerts`](Self::alerts) 에 남긴다.
    pub async fn open(file: DbFile, path: PathBuf, backup_root: PathBuf) -> AppResult<Store> {
        blocking(move || open_writer(file, path, &backup_root)).await
    }

    /// 읽기만 하는 쪽 (`mode=ro` + `query_only`). 파일이 아직 없으면 실패한다.
    pub async fn open_read_only(file: DbFile, path: PathBuf) -> AppResult<Store> {
        blocking(move || {
            let probe = open_reader(&path).map_err(db_err)?;
            Ok(Store::new(file, path, None, vec![probe], Vec::new()))
        })
        .await
    }

    fn new(
        file: DbFile,
        path: PathBuf,
        writer: Option<Connection>,
        readers: Vec<Connection>,
        alerts: Vec<Alert>,
    ) -> Store {
        Store(Arc::new(Inner {
            file,
            path,
            writer: writer.map(Mutex::new),
            readers: Mutex::new(readers),
            full_since: Mutex::new(None),
            alerts: watch::Sender::new(alerts),
        }))
    }

    pub fn file(&self) -> DbFile {
        self.0.file
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    pub fn is_writable(&self) -> bool {
        self.0.writer.is_some()
    }

    /// 지금 걸려 있는 알림. 바뀌면 [`watch_alerts`](Self::watch_alerts) 가 깨운다.
    pub fn alerts(&self) -> Vec<Alert> {
        self.0.alerts.borrow().clone()
    }

    pub fn watch_alerts(&self) -> watch::Receiver<Vec<Alert>> {
        self.0.alerts.subscribe()
    }

    /// 읽기 연결 하나로 `f` 를 돈다. 쓰기와 서로 막지 않는다 (WAL).
    pub async fn read<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&Connection) -> AppResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let inner = self.0.clone();
        blocking(move || inner.read(f)).await
    }

    /// `BEGIN IMMEDIATE` 트랜잭션 하나로 `f` 를 돈다. `Ok` 면 커밋, `Err` 면 되돌린다.
    /// 파일 쓰기 잠금을 잡은 뒤라 그 안에서 읽고 다음 순번을 매겨도 다른 쓰기와 엇갈리지 않는다.
    pub async fn write<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let inner = self.0.clone();
        blocking(move || inner.write(f)).await
    }

    /// 오늘 날짜 폴더에 `VACUUM INTO` 스냅샷을 만들고 오래된 날짜 폴더를 지운다. 오늘 것이 이미 있으면 `None`.
    pub async fn backup_daily(&self, backup_root: PathBuf) -> AppResult<Option<PathBuf>> {
        let inner = self.0.clone();
        blocking(move || {
            let dest = ops::day_dir(&backup_root).join(inner.file.file_name());
            if dest.exists() {
                return Ok(None);
            }
            inner.snapshot(&dest)?;
            ops::prune(&backup_root, super::BACKUP_KEEP)?;
            tracing::info!(db = inner.file.name(), path = %dest.display(), "sqlite backup");
            Ok(Some(dest))
        })
        .await
    }

    /// `dest` 에 지금 상태의 사본을 만든다.
    pub async fn backup_to(&self, dest: PathBuf) -> AppResult<()> {
        let inner = self.0.clone();
        blocking(move || inner.snapshot(&dest)).await
    }
}

impl Inner {
    fn snapshot(&self, dest: &Path) -> AppResult<()> {
        let conn = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(db_err)?;
        conn.busy_timeout(BUSY_TIMEOUT).map_err(db_err)?;
        ops::vacuum_into(&conn, dest)
    }

    fn read<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        let idle = self.readers.lock().expect("sqlite readers lock").pop();
        let conn = match idle {
            Some(c) => c,
            None => open_reader(&self.path).map_err(db_err)?,
        };
        let out = f(&conn);
        let mut idle = self.readers.lock().expect("sqlite readers lock");
        if idle.len() < IDLE_READERS {
            idle.push(conn);
        }
        out
    }

    fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> AppResult<T>) -> AppResult<T> {
        let Some(writer) = &self.writer else {
            return Err(read_only_error(self.file));
        };
        let retrying = {
            let since = self.full_since.lock().expect("sqlite full lock");
            match *since {
                Some(t) if t.elapsed() < FULL_RETRY => return Err(full_error()),
                Some(_) => true,
                None => false,
            }
        };
        let mut conn = writer.lock().expect("sqlite writer lock");
        let out = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_err)
            .and_then(|tx| {
                let v = f(&tx)?;
                tx.commit().map_err(db_err)?;
                Ok(v)
            });
        drop(conn);
        match &out {
            Err(e) if e.key() == Some(STORAGE_FULL_KEY) => self.set_full(true),
            Ok(_) if retrying => self.set_full(false),
            _ => {}
        }
        out
    }

    fn set_full(&self, full: bool) {
        *self.full_since.lock().expect("sqlite full lock") = full.then(Instant::now);
        self.alerts.send_if_modified(|a| {
            let had = a.contains(&Alert::DiskFull);
            match (full, had) {
                (true, false) => a.push(Alert::DiskFull),
                (false, true) => a.retain(|x| *x != Alert::DiskFull),
                _ => return false,
            }
            true
        });
        if full {
            tracing::error!(db = self.file.name(), "disk full: writes stopped");
        } else {
            tracing::info!(db = self.file.name(), "writes resumed");
        }
    }
}

fn open_writer(file: DbFile, path: PathBuf, backup_root: &Path) -> AppResult<Store> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    let mut alerts: Vec<Alert> = ops::sync_service(&path)
        .map(Alert::SyncFolder)
        .into_iter()
        .collect();
    let opened = Connection::open(&path).and_then(|c| {
        configure_writer(&c)?;
        let ok = ops::quick_check(&c)?;
        Ok((c, ok))
    });
    let writer = match opened {
        Ok((mut c, true)) => match migrate::apply(&mut c, file, migrate::list(file), backup_root) {
            Ok(()) => Some(c),
            Err(a) => {
                alerts.push(a);
                None
            }
        },
        Ok((_, false)) => {
            alerts.push(Alert::Corrupt);
            None
        }
        Err(e) if is_corrupt(&e) => {
            alerts.push(Alert::Corrupt);
            None
        }
        Err(e) => return Err(db_err(e)),
    };
    for a in &alerts {
        tracing::warn!(db = file.name(), alert = ?a, "sqlite opened with alert");
    }
    Ok(Store::new(file, path, writer, Vec::new(), alerts))
}

fn configure_writer(c: &Connection) -> rusqlite::Result<()> {
    c.busy_timeout(BUSY_TIMEOUT)?;
    let mode: String = c.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        tracing::warn!(mode, "sqlite journal mode is not WAL");
    }
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.pragma_update(None, "foreign_keys", true)
}

fn open_reader(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI,
    )?;
    c.busy_timeout(BUSY_TIMEOUT)?;
    c.pragma_update(None, "query_only", true)?;
    Ok(c)
}

fn is_corrupt(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

pub(crate) fn full_error() -> AppError {
    AppError::unavailable("disk is full; writes are stopped")
        .with_key(STORAGE_FULL_KEY, Default::default())
}

pub(crate) fn read_only_error(file: DbFile) -> AppError {
    AppError::unavailable(format!("{} is open read-only", file.file_name())).keyed(
        STORAGE_READ_ONLY_KEY,
        "file",
        file.file_name(),
    )
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(AppError::internal)?
}
