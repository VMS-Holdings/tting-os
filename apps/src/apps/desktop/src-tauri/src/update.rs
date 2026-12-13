//! 자동 업데이트 (설계서 08 §3). 기동할 때와 6시간마다 GitHub 릴리스의 `latest.json` 을 본다.
//! 새 버전이 있으면 받아 두고(서명 확인), OS 알림으로 알린 뒤 앱을 끝낼 때 설치한다 — 쓰는 중에 끊지 않는다.

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::Shell;
use crate::rpc::Api;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// 받아 둔 업데이트 (끝낼 때 설치).
#[derive(Default)]
pub struct Pending(Mutex<Option<(Update, Vec<u8>)>>);

pub fn spawn(app: AppHandle) {
    // 개발 빌드는 확인하지 않는다.
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            if let Err(e) = check(&app).await {
                tracing::warn!(error = %e, "update check failed");
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

async fn check(app: &AppHandle) -> Result<(), String> {
    if app.state::<Pending>().0.lock().expect("pending").is_some() {
        return Ok(());
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let version = update.version.clone();
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    *app.state::<Pending>().0.lock().expect("pending") = Some((update, bytes));
    tracing::info!(%version, "update downloaded");
    let shell = app.state::<Shell>();
    let lang = app.state::<Api>().lang();
    let mut vars = tting_os_i18n::Vars::new();
    vars.insert("version".into(), serde_json::Value::from(version));
    let _ = app
        .notification()
        .builder()
        .title(
            shell
                .catalog
                .t(&lang, "common.app.name", &tting_os_i18n::Vars::new()),
        )
        .body(shell.catalog.t(&lang, "shell.update.ready", &vars))
        .show();
    Ok(())
}

/// 앱을 끝낼 때 받아 둔 업데이트를 설치한다.
pub fn install_pending(app: &AppHandle) {
    let pending = app.state::<Pending>().0.lock().expect("pending").take();
    if let Some((update, bytes)) = pending
        && let Err(e) = update.install(bytes)
    {
        tracing::error!(error = %e, "update install failed");
    }
}
