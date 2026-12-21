//! 끝내기. 답을 쓰는 일이 있으면 바로 끄지 않고 창에서 묻는다: 트레이에 두면 일이 계속된다.

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::menu::{MenuItem, MenuItemKind, Submenu};
use tauri::{AppHandle, Emitter, Manager};

use crate::rpc::Api;

pub(crate) const MENU_ID: &str = "quit";
const EVENT: &str = "tting-task-manager://quit";
/// 서버가 답하지 않으면 묻지 않고 끝낸다
const ANSWER_WITHIN: Duration = Duration::from_secs(2);
/// 묻는 창이 뜨지 않는 때를 위해, 이 안에 다시 누르면 끝낸다
const TWICE_WITHIN: Duration = Duration::from_secs(10);

static ASKED: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(|| Mutex::new(None));

fn working(env: &Value) -> usize {
    env["value"]["items"]
        .as_array()
        .map_or(0, |a| a.iter().filter(|p| p["busy"] == true).count())
}

pub(crate) fn ask(app: &AppHandle) {
    let asked = ASKED.lock().expect("quit").replace(Instant::now());
    if asked.is_some_and(|t| t.elapsed() < TWICE_WITHIN) {
        return app.exit(0);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let api = app.state::<Api>().inner().clone();
        let env = tokio::time::timeout(ANSWER_WITHIN, api.call("chat.processes", json!({})))
            .await
            .unwrap_or_default();
        let n = working(&env);
        if n == 0 {
            return app.exit(0);
        }
        crate::show_main(&app);
        if let Err(e) = app.emit_to("main", EVENT, n) {
            tracing::warn!(error = %e, "quit question not shown");
            app.exit(0);
        }
    });
}

/// 끝낼지 묻는 창의 답. `quit` 이 거짓이면 창만 닫고 트레이에 남는다.
#[tauri::command]
pub(crate) fn quit_answer(app: AppHandle, quit: bool) {
    *ASKED.lock().expect("quit") = None;
    if quit {
        app.exit(0);
    } else if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

/// 앱 메뉴(macOS)의 끝내기 ⌘Q 도 같은 길로 보낸다. 앱 메뉴가 없는 OS 에서는 할 일이 없다.
pub(crate) fn sync_menu(app: &AppHandle, label: &str) -> tauri::Result<()> {
    let Some(MenuItemKind::Submenu(first)) = app
        .menu()
        .and_then(|m| m.items().ok())
        .and_then(|i| i.into_iter().next())
    else {
        return Ok(());
    };
    replace_quit(app, &first, label)
}

fn replace_quit<R: tauri::Runtime>(
    app: &AppHandle<R>,
    menu: &Submenu<R>,
    label: &str,
) -> tauri::Result<()> {
    if let Some(MenuItemKind::MenuItem(ours)) = menu.get(MENU_ID) {
        return ours.set_text(label);
    }
    // 기본 메뉴의 마지막 항목이 끝내기다
    if let Some(theirs) = menu.items()?.last() {
        match theirs {
            MenuItemKind::Predefined(p) => menu.remove(p)?,
            _ => return Ok(()),
        }
    }
    menu.append(&MenuItem::with_id(
        app,
        MENU_ID,
        label,
        true,
        Some("CmdOrCtrl+Q"),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_answering_conversations_hold_the_quit() {
        let env = json!({"ok": true, "value": {"items": [{"busy": true}, {"busy": false}, {"busy": true}]}});
        assert_eq!(working(&env), 2);
        assert_eq!(
            working(&json!({"ok": false, "error": {"code": "unavailable"}})),
            0
        );
        assert_eq!(working(&Value::Null), 0);
    }
}
