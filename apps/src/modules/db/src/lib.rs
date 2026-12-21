//! 저장 계층: SQLite 원본 파일. 표 SQL 은 표마다 주인 크레이트만 쓴다.

mod sqlite;

use tting_task_manager_base::AppError;

pub use rusqlite;
pub use sqlite::*;

/// `.map_err(db_err)`: 행 없음 → not_found, 유일 제약 → conflict, 디스크 부족 · 읽기 전용 → 문구 키가 붙은 unavailable.
pub fn db_err(e: rusqlite::Error) -> AppError {
    use rusqlite::ErrorCode;
    if let rusqlite::Error::QueryReturnedNoRows = e {
        return AppError::not_found("row");
    }
    match e.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => AppError::unavailable(format!("disk is full: {e}"))
            .with_key(STORAGE_FULL_KEY, Default::default()),
        Some(ErrorCode::ConstraintViolation)
            if matches!(&e, rusqlite::Error::SqliteFailure(f, _)
                if f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                    || f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY) =>
        {
            AppError::conflict(e.to_string())
        }
        _ => AppError::internal(e),
    }
}
