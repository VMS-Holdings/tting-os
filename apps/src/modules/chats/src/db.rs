//! 다른 앱의 SQLite 를 읽기만 한다. 그 앱의 폴더에 파일을 만들지 않는다.

use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, OpenFlags, Result};

/// 2001-01-01 (Apple 시각의 0) 의 유닉스 초.
pub const APPLE_EPOCH: i64 = 978_307_200;

/// Apple 시각(초) → UTC.
pub fn apple_time(secs: f64) -> Option<DateTime<Utc>> {
    let ms = (secs * 1000.0).round() as i64 + APPLE_EPOCH * 1000;
    DateTime::from_timestamp_millis(ms)
}

/// WAL 이 없으면 `immutable` 로 연다. 읽기만 해도 SQLite 는 `-shm` 을 새로 만들기 때문이다.
pub fn open(p: &Path) -> AppResult<Connection> {
    let mut wal = p.as_os_str().to_owned();
    wal.push("-wal");
    let live = std::fs::metadata(&wal).is_ok_and(|m| m.len() > 0);
    let mut url = url::Url::from_file_path(p)
        .map_err(|()| AppError::invalid(format!("not a full path: {}", p.display())))?;
    url.set_query(Some(if live { "mode=ro" } else { "immutable=1" }));
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = Connection::open_with_flags(url.as_str(), flags)
        .and_then(|c| {
            c.busy_timeout(Duration::from_secs(2))?;
            Ok(c)
        })
        .map_err(|e| AppError::unavailable(e.to_string()))?;
    Ok(c)
}

/// 모두 모아 돌려준다.
pub fn all<T>(
    c: &Connection,
    sql: &str,
    f: impl FnMut(&tting_task_manager_db::rusqlite::Row<'_>) -> Result<T>,
) -> Result<Vec<T>> {
    c.prepare(sql)?.query_map([], f)?.collect()
}
