//! 앱 자동 업데이트. 릴리스의 `latest.json` 을 보고 새 버전을 받아 두고, 다시 시작은 사용자가 고른다.
//! 받는 중 · 다시 시작하면 적용 · 받지 못함은 `tting-task-manager://update` 로 창에, 메뉴로 트레이에 보인다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Error, Update, UpdaterExt};
use tokio::sync::Notify;
use tting_task_manager_platform::UPDATE_ENDS_THE_APP;

use crate::Shell;

const EVENT: &str = "tting-task-manager://update";
const FIRST_CHECK: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_secs(10 * 60);

/// 트레이 메뉴의 업데이트 줄을 누르면 할 일.
pub(crate) const MENU_CHECK: &str = "check_update";
pub(crate) const MENU_RESTART: &str = "restart_update";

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

    pub(crate) fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// 트레이 메뉴의 업데이트 줄: 누르면 할 일 · 문구 키 · 누를 수 있는지.
    pub(crate) fn menu_item(&self) -> (&'static str, &'static str, bool) {
        match self.phase {
            Phase::Ready => (MENU_RESTART, "shell.tray.restart_update", true),
            Phase::Downloading => (MENU_CHECK, "shell.tray.updating", false),
            Phase::Idle | Phase::Failed => (MENU_CHECK, "shell.tray.check_update", true),
        }
    }
}

#[derive(Default)]
pub(crate) struct Updates {
    status: Mutex<Status>,
    /// 다시 시작할 때 띄울 설치 파일 (`UPDATE_ENDS_THE_APP` 인 OS).
    installer: Mutex<Option<(Update, Vec<u8>)>>,
    restarting: AtomicBool,
    /// 사용자가 직접 확인을 눌렀다. 새 버전이 없어도 결과를 알린다.
    asked: AtomicBool,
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

    /// 설치하면 앱이 끝나는 OS 는 파일만 들고 있고, 나머지는 바로 설치해 둔다.
    fn keep(&self, update: Update, bytes: Vec<u8>) -> tauri_plugin_updater::Result<()> {
        if !UPDATE_ENDS_THE_APP {
            return update.install(bytes);
        }
        *self.installer.lock().expect("installer") = Some((update, bytes));
        Ok(())
    }

    fn version_in(&self, phase: Phase) -> Option<String> {
        let s = self.status();
        (s.phase == phase).then_some(s.version).flatten()
    }

    /// 바뀌었으면 이전 상태.
    fn replace(&self, next: Status) -> Option<Status> {
        let mut cur = self.status.lock().expect("update status");
        (*cur != next).then(|| std::mem::replace(&mut *cur, next))
    }

    fn set(&self, app: &AppHandle, next: Status) {
        let Some(old) = self.replace(next.clone()) else {
            return;
        };
        // 메뉴를 바꾸면 펼친 메뉴가 닫힌다. 받은 비율만 바뀔 때는 그대로 둔다.
        if (old.phase, &old.version) != (next.phase, &next.version) {
            crate::refresh_tray(app);
        }
        let _ = app.emit(EVENT, next);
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
pub(crate) fn update_restart(app: AppHandle) -> bool {
    restart(&app)
}

pub(crate) fn restart(app: &AppHandle) -> bool {
    let updates = app.state::<Updates>();
    if updates.ready_version().is_none() {
        return false;
    }
    updates.restarting.store(true, Ordering::SeqCst);
    crate::quit::keep_work();
    // 서버는 RunEvent::Exit 에서 내린다.
    app.request_restart();
    true
}

/// `RunEvent::Exit` 의 마지막. 설치 프로그램이 뜨면 이 프로세스는 여기서 끝나고, 설치를 마친 뒤 새 버전이 켜진다.
/// 뜨지 못하면 쓰던 버전이 다시 켜진다.
pub(crate) fn install_before_restart(app: &AppHandle) {
    let updates = app.state::<Updates>();
    if !updates.restarting.load(Ordering::SeqCst) {
        return;
    }
    let kept = updates.installer.lock().expect("installer").take();
    if let Some((update, bytes)) = kept
        && let Err(e) = update.install(bytes)
    {
        tracing::warn!(error = %e, version = %update.version, "update install failed");
    }
}

/// 트레이의 「업데이트 확인」.
pub(crate) fn check_now(app: &AppHandle) {
    let updates = app.state::<Updates>();
    updates.asked.store(true, Ordering::SeqCst);
    updates.wake.notify_one();
}

pub(crate) fn spawn(app: AppHandle) {
    // 개발 빌드(버전 0.1.0)는 언제나 릴리스보다 낮아 업데이트로 덮이면 안 된다.
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let updates = app.state::<Updates>();
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            round(&app).await;
            tokio::select! {
                () = tokio::time::sleep(INTERVAL) => {}
                () = updates.wake.notified() => {}
            }
        }
    });
}

/// 한 번 확인하고 새 버전이 있으면 받아 둔다.
async fn round(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let asked = updates.asked.swap(false, Ordering::SeqCst);
    let retrying = updates.version_in(Phase::Failed);
    if let Some(ver) = &retrying {
        updates.set(app, Status::downloading(ver, None));
    }
    let kept = updates.ready_version();
    let update = match check(app).await {
        Ok(Some(update)) => update,
        Ok(None) => {
            if kept.is_none() {
                updates.set(app, Status::default());
            }
            if asked {
                notify(app, "shell.update_latest", tting_task_manager_base::VERSION);
            }
            return;
        }
        Err(e) => {
            tracing::warn!(error = %e, "update check failed");
            if let Some(ver) = &retrying {
                updates.set(app, Status::failed(ver, &e.to_string()));
            }
            if asked {
                notify(app, "shell.update_check_failed", "");
            }
            return;
        }
    };
    let ver = update.version.clone();
    if kept.as_deref() == Some(ver.as_str()) {
        return;
    }
    tracing::info!(from = %update.current_version, to = %ver, "downloading update");
    // 받아 둔 것이 있으면 그것으로 다시 시작할 수 있게 두고, 더 새 버전은 조용히 받아 바꾼다.
    let show = |s: Status| {
        if kept.is_none() {
            updates.set(app, s);
        }
    };
    show(Status::downloading(&ver, None));
    let mut got = 0u64;
    let downloaded = update
        .download(
            |chunk, total| {
                got += chunk as u64;
                if let Some(p) = percent(got, total) {
                    show(Status::downloading(&ver, Some(p)));
                }
            },
            || {},
        )
        .await;
    match downloaded.and_then(|bytes| updates.keep(update, bytes)) {
        Ok(()) => {
            tracing::info!(version = %ver, "update ready");
            updates.set(app, Status::ready(&ver));
            if kept.is_none() {
                notify(app, "shell.update_ready", &ver);
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, version = %ver, "update download failed");
            show(Status::failed(&ver, &e.to_string()));
        }
    }
}

async fn check(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    match app.updater()?.check().await {
        // 새 릴리스에 이 OS 의 판이 아직 올라오지 않았다 (맥 판이 먼저 올라간다).
        Err(Error::TargetNotFound(_) | Error::TargetsNotFound(_)) => Ok(None),
        r => r,
    }
}

/// 전체 크기를 모르면 `None`.
fn percent(got: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    Some((got.min(total) * 100 / total) as u8)
}

fn notify(app: &AppHandle, key: &str, ver: &str) {
    let lang = app.state::<crate::rpc::Api>().lang();
    let shell = app.state::<Shell>();
    let mut vars = tting_task_manager_i18n::Vars::new();
    vars.insert("version".into(), ver.into());
    let _ = app
        .notification()
        .builder()
        .title(shell.catalog.t(&lang, "common.app.name", &vars))
        .body(shell.catalog.t(&lang, key, &vars))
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
        assert_eq!(u.replace(Status::default()), None);
        assert_eq!(
            u.replace(Status::downloading("0.1.51", Some(40))),
            Some(Status::default())
        );
        assert_eq!(u.replace(Status::downloading("0.1.51", Some(40))), None);
        assert_eq!(
            u.replace(Status::downloading("0.1.51", Some(41))),
            Some(Status::downloading("0.1.51", Some(40)))
        );
    }

    #[test]
    fn the_tray_always_has_an_update_line_with_its_text() {
        let catalog = tting_task_manager_i18n::Catalog::embedded();
        let mut vars = tting_task_manager_i18n::Vars::new();
        vars.insert("version".into(), "0.1.51".into());
        let line = |s: Status| {
            let (id, key, enabled) = s.menu_item();
            (id, catalog.t("en", key, &vars), enabled)
        };
        assert_eq!(
            line(Status::default()),
            (MENU_CHECK, "Check for updates".into(), true)
        );
        assert_eq!(
            line(Status::downloading("0.1.51", Some(3))),
            (MENU_CHECK, "Downloading update (0.1.51)".into(), false)
        );
        assert_eq!(
            line(Status::failed("0.1.51", "reset")),
            (MENU_CHECK, "Check for updates".into(), true)
        );
        assert_eq!(
            line(Status::ready("0.1.51")),
            (MENU_RESTART, "Restart to update (0.1.51)".into(), true)
        );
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
