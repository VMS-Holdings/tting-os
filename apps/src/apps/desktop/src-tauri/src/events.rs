//! `/agent/events` SSE → `tting-os://event`. 끊기면 다시 붙고 워치독을 깨운다.
//! `notice` 는 `{ key, vars, level, route? }` 만 싣는다 — OS 알림 글은 여기서 화면 언어로 만든다.

use std::time::Duration;

use futures::StreamExt;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::Shell;
use crate::rpc::Api;
use crate::watchdog::Watchdog;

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
        Some("changed") if ev["data"]["scope"] == "settings" => crate::sync_language(app),
        _ => {}
    }
    let _ = app.emit("tting-os://event", ev);
}

/// 창이 앞에 없을 때만 OS 알림. 설정에서 끈 종류와 방해 금지 시간에는 서버가 `os: false` 를 싣는다.
fn notify(app: &AppHandle, data: &Value) {
    if !wants_os(data) {
        return;
    }
    let Some(key) = data.get("key").and_then(Value::as_str) else {
        return;
    };
    let vars: tting_os_i18n::Vars = data
        .get("vars")
        .and_then(Value::as_object)
        .map(|m| m.clone().into_iter().collect())
        .unwrap_or_default();
    show(app, key, &vars);
}

fn wants_os(data: &Value) -> bool {
    data.get("os").and_then(Value::as_bool) != Some(false)
}

/// 서버 없이 데스크톱이 내는 알림 (데이터 옮기기 결과).
pub(crate) fn notify_os(app: &AppHandle, key: &str) {
    show(app, key, &tting_os_i18n::Vars::new());
}

fn show(app: &AppHandle, key: &str, vars: &tting_os_i18n::Vars) {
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
    let title = shell
        .catalog
        .t(&lang, "common.app.name", &tting_os_i18n::Vars::new());
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn os_notification_follows_the_flag_from_the_server() {
        assert!(wants_os(&json!({"key": "k"})));
        assert!(wants_os(&json!({"key": "k", "os": true})));
        assert!(!wants_os(&json!({"key": "k", "os": false})));
    }
}
