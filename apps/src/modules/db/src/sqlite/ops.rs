//! 운영: 무결성 검사 · `VACUUM INTO` 백업과 보관 · 동기화 폴더 경고.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use tting_task_manager_base::{AppError, AppResult};

use crate::db_err;

/// 보관하는 날짜 폴더 수.
pub const BACKUP_KEEP: usize = 7;

pub(crate) fn quick_check(conn: &Connection) -> rusqlite::Result<bool> {
    let first: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    Ok(first == "ok")
}

pub fn day_dir(backup_root: &Path) -> PathBuf {
    backup_root.join(tting_task_manager_base::time::today_kst().to_string())
}

/// 일관된 스냅샷을 임시 이름에 만든 뒤 바꿔 단다 (반쯤 쓴 백업이 남지 않게).
pub(crate) fn vacuum_into(conn: &Connection, dest: &Path) -> AppResult<()> {
    let dir = dest
        .parent()
        .ok_or_else(|| AppError::internal("backup path has no parent"))?;
    std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    let tmp = dest.with_extension("sqlite.part");
    if tmp.exists() {
        std::fs::remove_file(&tmp).map_err(AppError::internal)?;
    }
    let target = tmp
        .to_str()
        .ok_or_else(|| AppError::internal("backup path is not UTF-8"))?;
    conn.execute("VACUUM INTO ?1", [target]).map_err(db_err)?;
    std::fs::rename(&tmp, dest).map_err(AppError::internal)
}

/// 날짜 폴더(`YYYY-MM-DD`)를 최근 `keep` 개만 남긴다.
pub(crate) fn prune(backup_root: &Path, keep: usize) -> AppResult<()> {
    let Ok(rd) = std::fs::read_dir(backup_root) else {
        return Ok(());
    };
    let mut days: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| tting_task_manager_base::time::parse_day(n).is_ok())
        })
        .collect();
    days.sort();
    let drop = days.len().saturating_sub(keep);
    for d in &days[..drop] {
        std::fs::remove_dir_all(d).map_err(AppError::internal)?;
    }
    Ok(())
}

/// 경로가 파일 동기화 서비스 폴더 안이면 그 이름. WAL 파일이 본 파일과 따로 동기화되면 DB 가 깨질 수 있다.
pub fn sync_service(path: &Path) -> Option<&'static str> {
    path.to_string_lossy().split(['/', '\\']).find_map(|c| {
        let n = c.to_lowercase();
        if n.starts_with("onedrive") {
            Some("OneDrive")
        } else if n.starts_with("dropbox") {
            Some("Dropbox")
        } else if n.starts_with("icloud") || n == "mobile documents" {
            Some("iCloud")
        } else if n.starts_with("googledrive") || n == "google drive" {
            Some("Google Drive")
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_sync_folders() {
        for (p, want) in [
            (
                "/Users/a/Library/CloudStorage/OneDrive-Acme/.tting/data",
                Some("OneDrive"),
            ),
            ("/Users/a/Dropbox/.tting/data", Some("Dropbox")),
            (
                "/Users/a/Library/Mobile Documents/com~apple~CloudDocs/x",
                Some("iCloud"),
            ),
            ("C:\\Users\\a\\OneDrive\\tting", Some("OneDrive")),
            ("/Users/a/.tting/data", None),
        ] {
            assert_eq!(sync_service(Path::new(p)), want, "{p}");
        }
    }

    #[test]
    fn keeps_latest_days() {
        let d = tempfile::tempdir().unwrap();
        for day in 1..=9 {
            std::fs::create_dir_all(d.path().join(format!("2026-12-0{day}"))).unwrap();
        }
        std::fs::create_dir_all(d.path().join("keep-me")).unwrap();
        prune(d.path(), BACKUP_KEEP).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), BACKUP_KEEP + 1);
        assert_eq!(left[0], "2026-12-03");
        assert_eq!(left.last().unwrap(), "keep-me");
    }
}
