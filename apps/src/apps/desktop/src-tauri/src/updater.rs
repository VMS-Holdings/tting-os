//! 앱 자동 업데이트. 릴리스의 `latest.json` 을 보고 새 버전을 받아 설치해 두고, 다시 시작은 사용자가 고른다.
//! 받는 중 · 다시 시작하면 적용 · 받지 못함은 `tting-task-manager://update` 로 창에 알린다 (heading 의 업데이트 표시).

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Notify;

use crate::Shell;

const EVENT: &str = "tting-task-manager://update";
const FIRST_CHECK: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    #[default]
    Idle,
    Downloading,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Status {
    phase: Phase,
    current: &'static str,
    version: Option<String>,
    percent: Option<u8>,
    error: Option<String>,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            current: tting_task_manager_base::VERSION,
            version: None,
            percent: None,
            error: None,
        }
    }
}

impl Status {
    fn downloading(version: &str, percent: Option<u8>) -> Self {
        Self {
            phase: Phase::Downloading,
            version: Some(version.into()),
            percent,
            ..Self::default()
        }
    }

    fn ready(version: &str) -> Self {
        Self {
            phase: Phase::Ready,
            version: Some(version.into()),
            ..Self::default()
        }
    }

    fn failed(version: &str, error: &str) -> Self {
        Self {
            phase: Phase::Failed,
            version: Some(version.into()),
            error: Some(error.into()),
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct Updates {
    status: Mutex<Status>,
    wake: Notify,
}

impl Updates {
    pub(crate) fn status(&self) -> Status {
        self.status.lock().expect("update status").clone()
    }

    /// 받아 두어 다시 시작하면 적용되는 버전.
    pub(crate) fn ready_version(&self) -> Option<String> {
        self.version_in(Phase::Ready)
    }

    fn version_in(&self, phase: Phase) -> Option<String> {
        let s = self.status();
        (s.phase == phase).then_some(s.version).flatten()
    }

    /// 바뀌었으면 참.
    fn replace(&self, next: Status) -> bool {
        let mut cur = self.status.lock().expect("update status");
        if *cur == next {
            return false;
        }
        *cur = next;
        true
    }

    fn set(&self, app: &AppHandle, next: Status) {
        if self.replace(next.clone()) {
            let _ = app.emit(EVENT, next);
        }
    }
}

#[tauri::command]
pub(crate) fn update_state(updates: State<'_, Updates>) -> Status {
    updates.status()
}

/// 받지 못한 업데이트를 기다리지 않고 지금 다시 받는다.
#[tauri::command]
pub(crate) fn update_check(updates: State<'_, Updates>) {
    updates.wake.notify_one();
}

/// 받아 둔 새 버전으로 다시 켠다. 받아 둔 것이 없으면 아무것도 하지 않는다.
#[tauri::command]
pub(crate) fn update_restart(app: AppHandle, updates: State<'_, Updates>) -> bool {
    if updates.ready_version().is_none() {
        return false;
    }
    // 서버는 RunEvent::Exit 에서 내린다.
    app.request_restart();
    true
}

pub(crate) fn spawn(app: AppHandle) {
    // 개발 빌드(버전 0.1.0)는 언제나 릴리스보다 낮아 업데이트로 덮이면 안 된다.
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let updates = app.state::<Updates>();
        tokio::time::sleep(FIRST_CHECK).await;
        while let Some(wait) = round(&app).await {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = updates.wake.notified() => {}
            }
        }
    });
}

/// 한 번 확인하고 새 버전이 있으면 받아 설치한다. 다음 확인까지 기다릴 시간을 돌려주고, 설치를 끝냈으면 `None`.
async fn round(app: &AppHandle) -> Option<Duration> {
    let updates = app.state::<Updates>();
    let retrying = updates.version_in(Phase::Failed);
    if let Some(ver) = &retrying {
        updates.set(app, Status::downloading(ver, None));
    }
    let update = match check(app).await {
        Ok(Some(update)) => update,
        Ok(None) => {
            updates.set(app, Status::default());
            return Some(INTERVAL);
        }
        Err(e) => {
            tracing::warn!(error = %e, "update check failed");
            if let Some(ver) = &retrying {
                updates.set(app, Status::failed(ver, &e.to_string()));
            }
            return Some(RETRY);
        }
    };
    let ver = update.version.clone();
    tracing::info!(from = %update.current_version, to = %ver, "installing update");
    updates.set(app, Status::downloading(&ver, None));
    let mut got = 0u64;
    let installed = update
        .download_and_install(
            |chunk, total| {
                got += chunk as u64;
                if let Some(p) = percent(got, total) {
                    updates.set(app, Status::downloading(&ver, Some(p)));
                }
            },
            || {},
        )
        .await;
    match installed {
        Ok(()) => {
            ready(app, &ver);
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, version = %ver, "update install failed");
            updates.set(app, Status::failed(&ver, &e.to_string()));
            Some(RETRY)
        }
    }
}

async fn check(
    app: &AppHandle,
) -> tauri_plugin_updater::Result<Option<tauri_plugin_updater::Update>> {
    app.updater()?.check().await
}

/// 전체 크기를 모르면 `None`.
fn percent(got: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    Some((got.min(total) * 100 / total) as u8)
}

fn ready(app: &AppHandle, ver: &str) {
    app.state::<Updates>().set(app, Status::ready(ver));
    crate::refresh_tray(app);
    let lang = app.state::<crate::rpc::Api>().lang();
    let shell = app.state::<Shell>();
    let mut vars = tting_task_manager_i18n::Vars::new();
    vars.insert("version".into(), ver.into());
    let _ = app
        .notification()
        .builder()
        .title(shell.catalog.t(&lang, "common.app.name", &vars))
        .body(shell.catalog.t(&lang, "shell.update_ready", &vars))
        .show();
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn percent_needs_a_known_size_and_never_passes_100() {
        assert_eq!(percent(10, None), None);
        assert_eq!(percent(10, Some(0)), None);
        assert_eq!(percent(0, Some(200)), Some(0));
        assert_eq!(percent(50, Some(200)), Some(25));
        assert_eq!(percent(199, Some(200)), Some(99));
        assert_eq!(percent(500, Some(200)), Some(100));
    }

    #[test]
    fn only_a_ready_update_can_be_restarted_into() {
        let u = Updates::default();
        assert_eq!(u.ready_version(), None);
        u.replace(Status::downloading("0.1.51", Some(40)));
        assert_eq!(u.ready_version(), None);
        u.replace(Status::failed("0.1.51", "connection reset"));
        assert_eq!(u.ready_version(), None);
        assert_eq!(u.version_in(Phase::Failed).as_deref(), Some("0.1.51"));
        u.replace(Status::ready("0.1.51"));
        assert_eq!(u.ready_version().as_deref(), Some("0.1.51"));
    }

    #[test]
    fn the_same_status_is_not_announced_twice() {
        let u = Updates::default();
        assert!(!u.replace(Status::default()));
        assert!(u.replace(Status::downloading("0.1.51", Some(40))));
        assert!(!u.replace(Status::downloading("0.1.51", Some(40))));
        assert!(u.replace(Status::downloading("0.1.51", Some(41))));
    }

    #[test]
    fn the_window_gets_the_fields_it_draws() {
        let s = serde_json::to_value(Status::failed("0.1.51", "connection reset")).unwrap();
        assert_eq!(
            s,
            json!({
                "phase": "failed",
                "current": tting_task_manager_base::VERSION,
                "version": "0.1.51",
                "percent": null,
                "error": "connection reset"
            })
        );
        let idle = serde_json::to_value(Status::default()).unwrap();
        assert_eq!(idle["phase"], "idle");
        assert_eq!(idle["version"], json!(null));
    }
}
