//! 옛 판이 남긴 내장 Postgres 폴더를 정리한다. 전환이 끝난 `pg.migrated*` 는 지우고,
//! 전환되지 않은 `pg` 는 데이터를 잃지 않게 그대로 두고 0.1.12 를 먼저 설치하라고 알린다.

use std::path::Path;
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

const OLD_DATA_DIR: &str = "pg";
const MOVED_PREFIX: &str = "pg.migrated";
const NOTICE_KEY: &str = "shell.legacy_data_found";

/// 화면이 아직 뜨기 전일 수 있어 문구 키를 한 번 꺼내 갈 때까지 둔다.
#[derive(Default)]
pub(crate) struct Notice(Mutex<Option<&'static str>>);

impl Notice {
    pub(crate) fn take(&self) -> Option<&'static str> {
        self.0.lock().expect("legacy notice").take()
    }
}

pub(crate) fn run(app: &AppHandle) {
    let data = tting_task_manager_config::Paths::from_env().data_dir();
    remove_moved(&data);
    if data.join(OLD_DATA_DIR).is_dir() {
        tracing::warn!(dir = %data.join(OLD_DATA_DIR).display(), "old postgres data was never moved; install 0.1.12 first to move it");
        *app.state::<Notice>().0.lock().expect("legacy notice") = Some(NOTICE_KEY);
        crate::events::notify_os(app, NOTICE_KEY);
    }
}

/// 전환기가 옮기고 남긴 `pg.migrated` · `pg.migrated.2` … 를 지운다.
fn remove_moved(data: &Path) {
    let Ok(entries) = std::fs::read_dir(data) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        if !name.to_string_lossy().starts_with(MOVED_PREFIX) {
            continue;
        }
        match std::fs::remove_dir_all(e.path()) {
            Ok(()) => tracing::info!(dir = %e.path().display(), "removed old postgres data"),
            Err(err) => {
                tracing::warn!(dir = %e.path().display(), error = %err, "could not remove old postgres data")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_moved_copies_and_keeps_the_rest() {
        let d = tempfile::tempdir().unwrap();
        for n in ["pg.migrated", "pg.migrated.2", "pg", "index"] {
            std::fs::create_dir_all(d.path().join(n).join("base")).unwrap();
        }
        std::fs::write(d.path().join("app.sqlite"), "x").unwrap();
        remove_moved(d.path());
        assert!(!d.path().join("pg.migrated").exists());
        assert!(!d.path().join("pg.migrated.2").exists());
        assert!(d.path().join("pg").is_dir());
        assert!(d.path().join("index").is_dir());
        assert!(d.path().join("app.sqlite").is_file());
    }
}
