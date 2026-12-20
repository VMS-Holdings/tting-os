//! `/agent/events` SSE → `tting-task-manager://event`. 끊기면 다시 붙고 워치독을 깨운다.
//! `notice` 는 `{ key, vars, level, route? }` 만 싣는다 — OS 알림 글은 여기서 화면 언어로 만든다.

use std::time::Duration;

use futures::StreamExt;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};

use crate::Shell;
use crate::rpc::Api;
use crate::watchdog::Watchdog;

/// 알림에 실어 두었다가 누르면 셸로 보내는 칸.
const TARGET: &str = "target";
const TAP: &str = "tap";

pub(crate) fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // SSE 는 오래 열려 있으므로 전체 제한 시간이 없는 클라이언트
        let client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(3))
            .build()
            .expect("sse client");
        let mut backoff = Duration::from_secs(1);
        loop {
            let base = app.state::<Api>().base();
            match client.get(format!("{base}/agent/events")).send().await {
                Ok(res) if res.status().is_success() => {
                    backoff = Duration::from_secs(1);
                    let mut stream = res.bytes_stream();
                    let mut buf = String::new();
                    while let Some(chunk) = stream.next().await {
                        let Ok(chunk) = chunk else { break };
                        buf.push_str(&String::from_utf8_lossy(&chunk).replace("\r\n", "\n"));
                        while let Some(i) = buf.find("\n\n") {
                            let block: String = buf.drain(..i + 2).collect();
                            handle_block(&app, &block);
                        }
                    }
                }
                Ok(res) => tracing::warn!(status = %res.status(), "sse status"),
                Err(e) => tracing::debug!(error = %e, "sse connect failed"),
            }
            app.state::<Watchdog>().poke();
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(10));
        }
    });
}

fn handle_block(app: &AppHandle, block: &str) {
    let data: String = block
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .map(|l| l.strip_prefix(' ').unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n");
    if data.is_empty() {
        return;
    }
    let Ok(ev) = serde_json::from_str::<Value>(&data) else {
        return;
    };
    match ev.get("kind").and_then(Value::as_str) {
        Some("notice") => notify(app, &ev["data"]),
        Some("changed") if ev["data"]["scope"] == "settings" => {
            crate::sync_language(app);
            crate::quick::sync(app);
            crate::desk::sync(app);
        }
        // 바탕화면의 비서가 화면을 열면 숨어 있던 tting-task-manager 창을 앞으로 가져온다
        Some("open_screen") => crate::show_main(app),
        _ => {}
    }
    let _ = app.emit("tting-task-manager://event", ev);
}

/// 창이 앞에 없을 때만 OS 알림. 설정에서 끈 종류와 방해 금지 시간에는 서버가 `os: false` 를 싣는다.
fn notify(app: &AppHandle, data: &Value) {
    if !wants_os(data) {
        return;
    }
    let Some(key) = data.get("key").and_then(Value::as_str) else {
        return;
    };
    let vars: tting_task_manager_i18n::Vars = data
        .get("vars")
        .and_then(Value::as_object)
        .map(|m| m.clone().into_iter().collect())
        .unwrap_or_default();
    show(app, key, &vars, target(data));
}

/// 알림 종의 줄과 같은 `id` · `route`.
fn target(data: &Value) -> Value {
    json!({"id": data["id"], "route": data["route"]})
}

/// OS 알림을 누르면 창을 앞으로 가져오고 알림 종의 그 줄을 누른 것과 같은 화면으로 보낸다.
/// Windows 는 떠 있는 동안 누른 것만 알려 준다.
pub(crate) fn open_on_click(app: &AppHandle) {
    let handle = app.clone();
    let r = app.notification().on_action(move |a| {
        if a.action_id() != TAP {
            return;
        }
        crate::show_main(&handle);
        if let Some(to) = clicked(a) {
            let _ = handle.emit_to("main", "tting-task-manager://route", to);
        }
    });
    if let Err(e) = r {
        tracing::warn!(error = %e, "notification clicks not handled");
    }
}

fn clicked(a: &ActionPerformed) -> Option<Value> {
    let to = a.notification()?.extra().get(TARGET)?;
    (!to["route"].is_null() || !to["id"].is_null()).then(|| to.clone())
}

fn wants_os(data: &Value) -> bool {
    data.get("os").and_then(Value::as_bool) != Some(false)
}

/// 서버 없이 데스크톱이 내는 알림 (데이터 옮기기 결과).
pub(crate) fn notify_os(app: &AppHandle, key: &str) {
    show(app, key, &tting_task_manager_i18n::Vars::new(), Value::Null);
}

fn show(app: &AppHandle, key: &str, vars: &tting_task_manager_i18n::Vars, target: Value) {
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if focused {
        return;
    }
    let shell = app.state::<Shell>();
    let lang = app.state::<Api>().lang();
    let body = shell.catalog.t(&lang, key, vars);
    let title = shell.catalog.t(
        &lang,
        "common.app.name",
        &tting_task_manager_i18n::Vars::new(),
    );
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .extra(TARGET, target)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 플러그인이 누름을 알릴 때 보내는 모양 (`actionId` · `notification`).
    fn performed(action: &str, extra: Value) -> ActionPerformed {
        serde_json::from_value(json!({
            "actionId": action, "inputValue": null,
            "notification": {"id": 1, "title": "tting-task-manager", "body": "x", "extra": extra},
        }))
        .unwrap()
    }

    #[test]
    fn a_click_carries_the_notice_and_its_route() {
        let notice = json!({"key": "server.notice.run_result", "vars": {}, "id": "N2", "os": true,
            "route": {"screen": "rooms", "task": "#T1", "run": "R1"}});
        let to = clicked(&performed(TAP, json!({TARGET: target(&notice)}))).unwrap();
        assert_eq!(to, json!({"id": "N2", "route": notice["route"]}));
        // 갈 곳이 없는 알림은 창만 앞으로 가져온다
        let none = target(&json!({"key": "k"}));
        assert_eq!(clicked(&performed(TAP, json!({TARGET: none}))), None);
        assert_eq!(clicked(&performed(TAP, json!({}))), None);
    }

    #[test]
    fn os_notification_follows_the_flag_from_the_server() {
        assert!(wants_os(&json!({"key": "k"})));
        assert!(wants_os(&json!({"key": "k", "os": true})));
        assert!(!wants_os(&json!({"key": "k", "os": false})));
    }
}
