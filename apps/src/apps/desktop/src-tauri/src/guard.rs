//! 명령을 돌리거나 셸 · 마이크를 여는 Tauri 명령은 앱 창의 화면만 부를 수 있다.
//! Tauri 는 등록한 scheme(`tting-os-plugin:`)의 칸도 앱과 같은 출처로 치므로 부른 곳을 여기서 다시 본다.
//! 로컬 파일을 여는 명령은 앱 창 · 빠른 대화 창의 화면이 부를 수 있고, 플러그인 칸은 부를 수 없다.

use tauri::Runtime;
use tauri::ipc::{Invoke, InvokeMessage};
use tting_os_base::AppError;

const MAIN: &str = "main";
const MAIN_ONLY: [&str; 12] = [
    "cli_run",
    "cli_cancel",
    "term_open",
    "term_write",
    "term_ack",
    "term_resize",
    "term_run",
    "term_close",
    "voice_status",
    "voice_model_download",
    "voice_start",
    "voice_stop",
];

/// 앱의 화면(앱 창 · 빠른 대화 창)만 부르는 명령
const APP_PAGES: [&str; 2] = [MAIN, crate::quick::LABEL];
const APP_PAGES_ONLY: [&str; 1] = ["open_local_path"];

pub(crate) fn main_only<R: Runtime>(
    next: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let m = &invoke.message;
        let allowed = if MAIN_ONLY.contains(&m.command()) {
            from_page(m, &[MAIN])
        } else if APP_PAGES_ONLY.contains(&m.command()) {
            from_page(m, &APP_PAGES)
        } else {
            true
        };
        if !allowed {
            tracing::warn!(
                command = m.command(),
                window = m.webview_ref().label(),
                "refused outside the main window"
            );
            invoke
                .resolver
                .reject(AppError::forbidden("only the main window can run commands"));
            return true;
        }
        next(invoke)
    }
}

/// `labels` 의 창이고, 요청을 보낸 문서의 출처가 그 창이 띄운 문서와 같다. 출처를 알 수 없으면 받지 않는다.
fn from_page<R: Runtime>(m: &InvokeMessage<R>, labels: &[&str]) -> bool {
    let webview = m.webview_ref();
    let sender = m
        .headers()
        .get("Origin")
        .and_then(|v| url::Url::parse(v.to_str().ok()?).ok());
    let (Some(sender), Ok(page)) = (sender, webview.url()) else {
        return false;
    };
    // `tauri://` 같은 scheme 은 `Url::origin` 이 늘 서로 다르다고 한다.
    let origin = |u: &url::Url| {
        (
            u.scheme().to_string(),
            u.host_str().map(str::to_string),
            u.port(),
        )
    };
    labels.contains(&webview.label()) && origin(&sender) == origin(&page)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse};
    use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;
    use tauri::{App, WebviewWindow, WebviewWindowBuilder};

    use super::*;
    use crate::{cli, quick, term};

    fn app() -> App<MockRuntime> {
        mock_builder()
            .manage(cli::Runs::default())
            .manage(term::Term::default())
            .invoke_handler(main_only(tauri::generate_handler![
                cli::cli_run,
                cli::cli_cancel,
                term::term_open,
                term::term_write,
                term::term_ack,
                term::term_resize,
                term::term_run,
                term::term_close,
                crate::open_local_path
            ]))
            .register_uri_scheme_protocol(crate::plugin_scheme::SCHEME, |_, _| {
                tauri::http::Response::new(Vec::new())
            })
            .build(mock_context(noop_assets()))
            .unwrap()
    }

    fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
        WebviewWindowBuilder::new(app, label, Default::default())
            .build()
            .unwrap()
    }

    /// 답. Tauri 가 열쇠를 보고 버린 요청은 답이 없다.
    fn send(
        w: &WebviewWindow<MockRuntime>,
        origin: Option<&str>,
        key: &str,
        cmd: &str,
        body: Value,
    ) -> Option<Result<(), Value>> {
        let (tx, rx) = mpsc::channel();
        let page = w.url().unwrap();
        let mut headers = tauri::http::HeaderMap::new();
        if let Some(o) = origin {
            headers.insert("Origin", o.parse().unwrap());
        }
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: origin.map_or(page, |o| o.parse().unwrap()),
            body: InvokeBody::Json(body),
            headers,
            invoke_key: key.into(),
        };
        w.as_ref().clone().on_message(
            request,
            Box::new(move |_, _, r, _, _| {
                let _ = tx.send(match r {
                    InvokeResponse::Ok(_) => Ok(()),
                    InvokeResponse::Err(e) => Err(e.0),
                });
            }),
        );
        rx.recv_timeout(Duration::from_secs(1)).ok()
    }

    fn page(w: &WebviewWindow<MockRuntime>) -> String {
        w.url().unwrap().as_str().trim_end_matches('/').to_string()
    }

    const PLUGIN: &str = "tting-os-plugin://hello";

    #[test]
    fn the_main_page_reaches_the_commands() {
        let app = app();
        let w = window(&app, MAIN);
        let cancel = json!({ "id": "none" });
        let r = send(&w, Some(&page(&w)), INVOKE_KEY, "cli_cancel", cancel);
        assert_eq!(r, Some(Ok(())));
    }

    #[test]
    fn plugin_frames_and_the_quick_window_are_refused() {
        let app = app();
        let main = window(&app, MAIN);
        let quick = window(&app, quick::LABEL);
        for cmd in MAIN_ONLY {
            for (w, origin) in [
                (&main, Some(PLUGIN.to_string())),
                (&main, Some("http://tting-os-plugin.localhost".into())),
                (&main, None),
                (&quick, Some(page(&quick))),
            ] {
                let r = send(w, origin.as_deref(), INVOKE_KEY, cmd, json!({}));
                let Some(Err(e)) = r else {
                    panic!("{cmd} from {} {origin:?}: {r:?}", w.label());
                };
                assert!(
                    e["code"] == "forbidden" || e.to_string().contains("not allowed"),
                    "{cmd}: {e}"
                );
            }
        }
    }

    /// 빠른 대화 창도 대화 속 파일을 연다. 플러그인 칸 · 출처 없는 요청은 막는다.
    /// (상대 경로는 열기 전에 거절되므로 opener 없이 판정만 본다)
    #[test]
    fn app_pages_open_local_paths_and_plugin_frames_do_not() {
        let app = app();
        let main = window(&app, MAIN);
        let quick = window(&app, quick::LABEL);
        let body = || json!({ "path": "relative/a.pdf" });
        for w in [&main, &quick] {
            let r = send(w, Some(&page(w)), INVOKE_KEY, "open_local_path", body());
            assert_eq!(r, Some(Ok(())), "{}", w.label());
        }
        for (w, origin) in [(&main, Some(PLUGIN)), (&quick, Some(PLUGIN)), (&main, None)] {
            let r = send(w, origin, INVOKE_KEY, "open_local_path", body());
            let Some(Err(e)) = r else {
                panic!("{} {origin:?}: {r:?}", w.label())
            };
            assert_eq!(e["code"], "forbidden", "{e}");
        }
    }

    /// 열쇠는 앱 문서에만 있다.
    #[test]
    fn a_frame_without_the_invoke_key_gets_no_answer() {
        let app = app();
        let w = window(&app, MAIN);
        let cancel = json!({ "id": "none" });
        assert_eq!(
            send(&w, Some(PLUGIN), "guessed", "cli_cancel", cancel),
            None
        );
    }

    #[test]
    fn a_command_that_cannot_be_undone_needs_a_yes() {
        let app = app();
        let w = window(&app, MAIN);
        for confirmed in [json!({ "confirmed": false }), json!({})] {
            let mut body = json!({ "id": "a", "line": "tting-os kg rebuild", "stdin": null });
            body.as_object_mut()
                .unwrap()
                .extend(confirmed.as_object().unwrap().clone());
            let r = send(&w, Some(&page(&w)), INVOKE_KEY, "cli_run", body);
            assert!(matches!(r, Some(Err(_))), "{r:?}");
        }
    }

    #[test]
    fn every_command_of_the_console_the_terminal_and_the_microphone_is_listed() {
        let sources = [
            include_str!("cli.rs"),
            include_str!("term.rs"),
            include_str!("voice.rs"),
        ];
        let listed: Vec<&str> = sources
            .iter()
            .flat_map(|src| src.split("#[tauri::command]").skip(1))
            .filter_map(|s| s.split("fn ").nth(1)?.split(['<', '(']).next())
            .collect();
        assert_eq!(listed, MAIN_ONLY);
    }
}
