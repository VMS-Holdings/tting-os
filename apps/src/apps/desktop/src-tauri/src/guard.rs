//! Tauri 명령은 앱의 화면만 부를 수 있고, 명령을 돌리거나 셸 · 마이크를 여는 것은 앱 창만 부른다. 마이크는 바탕화면의 AI 비서 창도 연다.
//! Tauri 는 등록한 scheme(플러그인 · 만든 HTML)의 칸도 앱과 같은 출처로 치고, Windows 는 그 칸에도 열쇠를 넣으므로 부른 곳을 여기서 다시 본다.

use tauri::Runtime;
use tauri::ipc::{Invoke, InvokeMessage};
use tting_task_manager_base::AppError;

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

/// 화면이 준 경로를 그대로 쓰는 명령: 어느 창이든 되지만 출처를 알 수 없으면 받지 않는다
const KNOWN_PAGE_ONLY: [&str; 1] = ["open_local_path"];

pub(crate) fn main_only<R: Runtime>(
    next: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let m = &invoke.message;
        let command = m.command();
        let label = m.webview_ref().label();
        let refused = match (sender(m), MAIN_ONLY.contains(&command)) {
            (Sender::Frame, _) => Some("only the app's own pages can call the app"),
            (Sender::Unknown, true) => Some("only the main window can run commands"),
            (Sender::Unknown, false) if KNOWN_PAGE_ONLY.contains(&command) => {
                Some("only the app's own pages can open files")
            }
            (Sender::AppPage, true) if !window_may(label, command) => {
                Some("only the main window can run commands")
            }
            _ => None,
        };
        if let Some(why) = refused {
            tracing::warn!(command, window = label, "refused: {why}");
            invoke.resolver.reject(AppError::forbidden(why));
            return true;
        }
        next(invoke)
    }
}

/// 보이스 모드(`voice_*`)는 바탕화면의 AI 비서 창에서도 쓴다
fn window_may(label: &str, command: &str) -> bool {
    label == MAIN || (label == crate::desk::LABEL && command.starts_with("voice_"))
}

enum Sender {
    /// 그 창이 띄운 문서
    AppPage,
    /// 다른 출처: 창 안의 칸(iframe)
    Frame,
    /// 요청이 `ipc:` 로 가지 못해 출처 없이 온 것
    Unknown,
}

fn sender<R: Runtime>(m: &InvokeMessage<R>) -> Sender {
    let Some(origin) = m.headers().get("Origin") else {
        return Sender::Unknown;
    };
    // sandbox 한 칸의 출처는 `null` 이라 주소로 읽히지 않는다
    let from = origin.to_str().ok().and_then(|o| url::Url::parse(o).ok());
    let (Some(from), Ok(page)) = (from, m.webview_ref().url()) else {
        return Sender::Frame;
    };
    // `tauri://` 같은 scheme 은 `Url::origin` 이 늘 서로 다르다고 한다.
    let origin = |u: &url::Url| {
        (
            u.scheme().to_string(),
            u.host_str().map(str::to_string),
            u.port(),
        )
    };
    match origin(&from) == origin(&page) {
        true => Sender::AppPage,
        false => Sender::Frame,
    }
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
    use crate::{cli, desk, quick, term};

    fn app() -> App<MockRuntime> {
        mock_builder()
            .manage(cli::Runs::default())
            .manage(term::Term::default())
            .invoke_handler(main_only(tauri::generate_handler![
                desk::desk_log,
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
            url: origin.and_then(|o| o.parse().ok()).unwrap_or(page),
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

    const PLUGIN: &str = "tting-task-manager-plugin://hello";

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
                (
                    &main,
                    Some("http://tting-task-manager-plugin.hello.localhost".into()),
                ),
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

    /// 대화가 있는 창은 모두 대화 속 파일을 연다. 플러그인 칸 · 출처 없는 요청은 막는다.
    /// (상대 경로는 열기 전에 거절되므로 opener 없이 판정만 본다)
    #[test]
    fn app_pages_open_local_paths_and_plugin_frames_do_not() {
        let app = app();
        let main = window(&app, MAIN);
        let quick = window(&app, quick::LABEL);
        let desk = window(&app, desk::LABEL);
        let body = || json!({ "path": "relative/a.pdf" });
        for w in [&main, &quick, &desk] {
            let r = send(w, Some(&page(w)), INVOKE_KEY, "open_local_path", body());
            assert_eq!(r, Some(Ok(())), "{}", w.label());
        }
        let refused = |w: &WebviewWindow<MockRuntime>, origin: Option<&str>| {
            let r = send(w, origin, INVOKE_KEY, "open_local_path", body());
            let Some(Err(e)) = r else {
                panic!("{} {origin:?}: {r:?}", w.label())
            };
            e
        };
        for w in [&main, &quick, &desk] {
            for origin in [Some("null"), None] {
                let e = refused(w, origin);
                assert_eq!(e["code"], "forbidden", "{} {origin:?}: {e}", w.label());
            }
            // Tauri 가 앱과 같은 출처로 치는 꼴은 OS 마다 다르다: `scheme://…`, Windows 는 `http://<scheme>.localhost`.
            // 그 꼴은 여기서 막고, 나머지는 Tauri 가 먼저 막는다.
            let from_plugin = [
                PLUGIN,
                "http://tting-task-manager-plugin.localhost",
                "http://tting-task-manager-plugin.hello.localhost",
            ]
            .map(|o| refused(w, Some(o)));
            for e in &from_plugin {
                assert!(
                    e["code"] == "forbidden" || e.to_string().contains("not allowed"),
                    "{}: {e}",
                    w.label()
                );
            }
            assert!(
                from_plugin.iter().any(|e| e["code"] == "forbidden"),
                "{}: {from_plugin:?}",
                w.label()
            );
        }
    }

    #[test]
    fn the_desktop_assistant_opens_the_microphone_but_runs_no_commands() {
        let app = app();
        let w = window(&app, desk::LABEL);
        for cmd in MAIN_ONLY {
            let r = send(&w, Some(&page(&w)), INVOKE_KEY, cmd, json!({}));
            let forbidden = matches!(&r, Some(Err(e)) if e["code"] == "forbidden");
            assert_eq!(forbidden, !cmd.starts_with("voice_"), "{cmd}: {r:?}");
        }
    }

    /// 명령을 가리지 않고, 창 안의 칸에서 온 것은 열쇠가 맞아도 받지 않는다.
    #[test]
    fn frames_cannot_call_anything_even_with_the_key() {
        let app = app();
        let line = || json!({ "line": "x" });
        for label in [MAIN, quick::LABEL, desk::LABEL] {
            let w = window(&app, label);
            for frame in [
                PLUGIN,
                "http://tting-task-manager-plugin.hello.localhost",
                "http://tting-task-manager-plugin.customer_service.localhost",
                "tting-task-manager-page://file",
                "http://tting-task-manager-page.localhost",
                "null",
            ] {
                let r = send(&w, Some(frame), INVOKE_KEY, "desk_log", line());
                let e = r.unwrap().unwrap_err();
                assert!(
                    e["code"] == "forbidden" || e.to_string().contains("not allowed"),
                    "{label} {frame}: {e}"
                );
            }
            for own in [Some(page(&w)), None] {
                let r = send(&w, own.as_deref(), INVOKE_KEY, "desk_log", line());
                assert_eq!(r, Some(Ok(())), "{label} {own:?}");
            }
        }
    }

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
            let mut body =
                json!({ "id": "a", "line": "tting-task-manager kg rebuild", "stdin": null });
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
