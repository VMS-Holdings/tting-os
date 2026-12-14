//! 옛 판이 남긴 내장 Postgres 를 서버를 띄우기 전에 SQLite 로 옮긴다. 화면은 그동안 "옮기는 중" 띠를 보인다.

use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use tting_os_pg::migrate::{self, Outcome, Plan};

use crate::watchdog::Watchdog;

/// 화면이 아직 뜨기 전에 끝났을 수도 있어 결과 문구 키를 한 번 꺼내 갈 때까지 둔다.
#[derive(Default)]
pub(crate) struct Notice(Mutex<Option<&'static str>>);

impl Notice {
    pub(crate) fn take(&self) -> Option<&'static str> {
        self.0.lock().expect("migration notice").take()
    }
}

pub(crate) fn run(app: &AppHandle) {
    let paths = tting_os_config::Paths::from_env();
    if !migrate::needed(&paths) {
        return;
    }
    let Some(bin) = tting_os_pg::find_bin(&paths.apps_home) else {
        tracing::warn!("old postgres data found but the postgres binary is not bundled");
        return;
    };
    let wd = app.state::<Watchdog>();
    wd.set_migrating(app, true);
    let plan = Plan {
        paths,
        bin,
        socket_dir: tting_os_platform::runtime_dir().join("pg"),
    };
    let key = match migrate::run(&plan) {
        Ok(Outcome::Moved(counts)) => {
            let rows: u64 = counts.iter().map(|c| c.rows).sum();
            tracing::info!(tables = counts.len(), rows, "postgres data moved to sqlite");
            Some("shell.migrated")
        }
        Ok(o) => {
            tracing::info!(outcome = ?o, "postgres migration");
            None
        }
        Err(e) => {
            tracing::error!(error = %e, "postgres migration failed; will retry at next start");
            Some("shell.migrate_failed")
        }
    };
    if let Some(key) = key {
        *app.state::<Notice>().0.lock().expect("migration notice") = Some(key);
        crate::events::notify_os(app, key);
    }
    wd.set_migrating(app, false);
}
