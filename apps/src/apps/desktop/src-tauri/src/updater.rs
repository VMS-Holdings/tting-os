//! 앱 자동 업데이트 (08 §3). 릴리스의 `latest.json` 을 보고 새 버전을 받아 설치해 두고, 다시 시작은 사용자가 고른다.

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

use crate::Shell;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// 설치를 마치고 다시 시작을 기다리는 버전.
#[derive(Default)]
pub struct Pending(Mutex<Option<String>>);

impl Pending {
    pub fn version(&self) -> Option<String> {
        self.0.lock().expect("pending").clone()
    }
}

pub fn spawn(app: AppHandle) {
    // 개발 빌드(버전 0.1.0)는 언제나 릴리스보다 낮아 업데이트로 덮이면 안 된다.
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            match install(&app).await {
                Ok(Some(ver)) => {
                    ready(&app, &ver);
                    return;
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "update check failed"),
            }
            tokio::time::sleep(INTERVAL).await;
        }
    });
}

async fn install(app: &AppHandle) -> tauri_plugin_updater::Result<Option<String>> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(None);
    };
    let ver = update.version.clone();
    tracing::info!(from = %update.current_version, to = %ver, "installing update");
    update.download_and_install(|_, _| {}, || {}).await?;
    Ok(Some(ver))
}

fn ready(app: &AppHandle, ver: &str) {
    *app.state::<Pending>().0.lock().expect("pending") = Some(ver.to_string());
    crate::refresh_tray(app);
    let lang = app.state::<crate::rpc::Api>().lang();
    let shell = app.state::<Shell>();
    let mut vars = tting_os_i18n::Vars::new();
    vars.insert("version".into(), ver.into());
    let _ = app
        .notification()
        .builder()
        .title(shell.catalog.t(&lang, "common.app.name", &vars))
        .body(shell.catalog.t(&lang, "shell.update_ready", &vars))
        .show();
}
