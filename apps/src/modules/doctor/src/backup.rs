//! SQLite 원본 백업. 날마다 만드는 일은 쓰는 프로세스의 `VACUUM INTO` 루프가 하고, 여기서는 지금 만들기와 상태만 본다.

use std::path::PathBuf;

use chrono::{Days, NaiveDate};
use tting_task_manager_base::AppResult;
use tting_task_manager_config::Paths;
use tting_task_manager_db::{DbFile, Store};
use tting_task_manager_runtime::Ctx;

/// 이보다 오래된 백업이면 doctor 실패.
const STALE_DAYS: u64 = 2;

/// 원본 파일 백업이 든 날짜 폴더, 오래된 것부터.
pub(crate) fn list(paths: &Paths) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(paths.backup_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.join(DbFile::App.file_name()).is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| tting_task_manager_base::time::parse_day(n).is_ok())
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn day_of(dir: &std::path::Path) -> Option<NaiveDate> {
    tting_task_manager_base::time::parse_day(dir.file_name()?.to_str()?).ok()
}

/// (ok, detail)
pub(crate) fn age_check(paths: &Paths, today: NaiveDate) -> (bool, String) {
    match list(paths).pop() {
        None => (true, "none yet — made once a day".into()),
        Some(dir) => {
            let fresh = day_of(&dir).is_some_and(|d| d + Days::new(STALE_DAYS) >= today);
            (fresh, dir.display().to_string())
        }
    }
}

/// 오늘 날짜 폴더에 원본 파일마다 스냅샷을 만든다. 이미 있으면 그대로 둔다.
pub(crate) async fn backup_now(ctx: &Ctx) -> AppResult<PathBuf> {
    let root = ctx.paths.backup_dir();
    for file in [DbFile::App, DbFile::Memory] {
        let store = match (file, &ctx.stores.app, &ctx.stores.memory) {
            (DbFile::App, Some(s), _) | (DbFile::Memory, _, Some(s)) => s.clone(),
            _ if file.path(&ctx.paths).is_file() => {
                Store::open_read_only(file, file.path(&ctx.paths)).await?
            }
            _ => continue,
        };
        store.backup_daily(root.clone()).await?;
    }
    Ok(root.join(tting_task_manager_base::time::today_kst().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_days_with_app_file() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert!(age_check(&paths, today).0);
        for d in ["2026-12-01", "2026-12-03", "junk", "2026-12-09"] {
            let p = paths.backup_dir().join(d);
            std::fs::create_dir_all(&p).unwrap();
            if d != "2026-12-09" {
                std::fs::write(p.join("app.sqlite"), "").unwrap();
            }
        }
        assert_eq!(list(&paths).len(), 2);
        assert!(!age_check(&paths, today).0);
        assert!(age_check(&paths, NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()).0);
    }
}
