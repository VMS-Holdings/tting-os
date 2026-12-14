//! 내장 PostgreSQL 을 데스크톱이 띄운다. 설정이 `db.mode: embedded` 일 때만.

use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use crate::watchdog::Watchdog;

#[derive(Default)]
pub(crate) struct EmbeddedDb(Mutex<Option<tting_os_pg::Embedded>>);

impl EmbeddedDb {
    pub(crate) fn stop(&self) {
        if let Some(pg) = self.0.lock().expect("db").take() {
            pg.stop();
        }
    }
}

pub(crate) fn start(app: &AppHandle) {
    let paths = tting_os_config::Paths::from_env();
    let config = tting_os_config::load(&paths).unwrap_or_default();
    if config.db.mode != tting_os_config::DbMode::Embedded {
        return;
    }
    let Some(bin) = tting_os_pg::find_bin(&paths.apps_home) else {
        tracing::warn!("embedded postgres not bundled; starting without DB");
        return;
    };
    let opts = tting_os_pg::Options {
        bin,
        data: paths.pg_data_dir(),
        socket_dir: tting_os_platform::runtime_dir().join("pg"),
        port: config.db.port,
        log: paths.logs_dir().join("postgres.log"),
    };
    match tting_os_pg::start(opts) {
        Ok(pg) => {
            app.state::<Watchdog>().set_env(vec![(
                "TTING_OS_EMBEDDED_PG_PASSWORD".into(),
                pg.password().to_string(),
            )]);
            tracing::info!(port = pg.port(), "embedded postgres started");
            *app.state::<EmbeddedDb>().0.lock().expect("db") = Some(pg);
        }
        Err(e) => tracing::error!(error = %e, "embedded postgres failed"),
    }
}
