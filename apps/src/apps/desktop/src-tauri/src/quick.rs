//! 빠른 대화 창 `quick`: 전역 단축키(설정 `shortcuts.quick_chat`)와 트레이 메뉴가 연다.

use std::fmt::Display;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub(crate) const LABEL: &str = "quick";

/// 지금 걸어 둔 단축키. `registered` 가 거짓이고 `shortcut` 이 있으면 OS 가 받아 주지 않은 것이다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Hotkey {
    shortcut: String,
    registered: bool,
}

#[derive(Default)]
pub(crate) struct Quick {
    hotkey: Mutex<Hotkey>,
    /// 창을 열 때 맨 앞에 있던 앱
    from: Mutex<Option<i32>>,
    making: Making,
    shown: Mutex<Option<Instant>>,
}

/// 창이 뜨는 동안 한 번 더 누른 것으로 볼 시간. 뜨자마자 닫히지 않게 한다.
const JUST_SHOWN: Duration = Duration::from_millis(500);

fn just_shown(shown: Option<Instant>, now: Instant) -> bool {
    shown.is_some_and(|t| now.duration_since(t) < JUST_SHOWN)
}

/// 창을 만드는 중인가. 만드는 사이에 또 눌러도 창은 하나다.
#[derive(Default)]
struct Making(AtomicBool);

impl Making {
    /// 내가 만들 차례면 참. 만들고 나면 `done` 을 부른다.
    fn start(&self) -> bool {
        !self.0.swap(true, Ordering::SeqCst)
    }

    fn done(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// 걸린 단축키를 `want` 로 바꾼다. 앞서 실패한 것은 다시 해 본다.
fn swap<E: Display>(
    held: &mut Hotkey,
    want: &str,
    on: impl FnOnce(&str) -> Result<(), E>,
    off: impl FnOnce(&str),
) {
    if held.registered && held.shortcut == want {
        return;
    }
    if held.registered {
        off(&held.shortcut);
    }
    let registered = !want.is_empty()
        && on(want)
            .inspect_err(
                |e| tracing::warn!(shortcut = want, error = %e, "quick chat shortcut not registered"),
            )
            .is_ok();
    *held = Hotkey {
        shortcut: want.to_string(),
        registered,
    };
}

fn apply(app: &AppHandle, want: &str) -> Hotkey {
    let quick = app.state::<Quick>();
    let mut held = quick.hotkey.lock().expect("hotkey");
    let keys = app.global_shortcut();
    swap(
        &mut held,
        want,
        |s| {
            keys.on_shortcut(s, |app, _, ev| {
                if ev.state == ShortcutState::Pressed {
                    toggle(app);
                }
            })
        },
        |s| {
            if let Err(e) = keys.unregister(s) {
                tracing::warn!(shortcut = s, error = %e, "quick chat shortcut not released");
            }
        },
    );
    held.clone()
}

pub(crate) fn sync(app: &AppHandle) -> Hotkey {
    let c = tting_task_manager_config::load(&tting_task_manager_config::Paths::from_env())
        .unwrap_or_default();
    apply(app, c.quick_chat_shortcut())
}

/// 단축키를 다시 걸고 걸렸는지 알린다 (설정 → 일반). async 라야 메인 스레드를 기다려도 멈추지 않는다.
#[tauri::command]
pub(crate) async fn quick_shortcut(app: AppHandle) -> Result<Hotkey, ()> {
    Ok(sync(&app))
}

/// 설정에서 새 단축키를 누르는 동안 풀어 둔다. 걸려 있으면 그 키가 화면에 오지 않는다.
#[tauri::command]
pub(crate) async fn quick_shortcut_pause(app: AppHandle) -> Result<(), ()> {
    apply(&app, "");
    Ok(())
}

#[tauri::command]
pub(crate) async fn quick_hide(app: AppHandle) -> Result<(), ()> {
    hide(&app);
    Ok(())
}

fn route_to(session: &str) -> serde_json::Value {
    json!({ "route": { "screen": "chats", "session": session } })
}

#[tauri::command]
pub(crate) async fn quick_open_app(app: AppHandle, session: String) -> Result<(), String> {
    app.state::<Quick>().from.lock().expect("from").take();
    hide(&app);
    crate::show_main(&app);
    app.emit_to("main", "tting-task-manager://route", route_to(&session))
        .map_err(|e| e.to_string())
}

fn toggle(app: &AppHandle) {
    let front = app
        .get_webview_window(LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if !front {
        open(app);
    } else if !just_shown(
        *app.state::<Quick>().shown.lock().expect("shown"),
        Instant::now(),
    ) {
        hide(app);
    }
}

pub(crate) fn open(app: &AppHandle) {
    let quick = app.state::<Quick>();
    // 만드는 중이면 다 그려졌을 때 스스로 보인다.
    if !quick.making.start() {
        return;
    }
    *quick.from.lock().expect("from") = tting_task_manager_platform::front_app();
    if let Some(w) = app.get_webview_window(LABEL) {
        quick.making.done();
        return show(&w);
    }
    // Windows 에서는 이벤트 처리 중에 창을 만들면 멈춘다.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = create(&app) {
            tracing::warn!(error = %e, "quick chat window failed");
        }
        app.state::<Quick>().making.done();
    });
}

/// 창 단추 없이 만들고 다 그려진 뒤에 보인다. 닫기는 화면의 X 하나다.
fn create(app: &AppHandle) -> tauri::Result<()> {
    let conf = app.config().app.windows.iter().find(|w| w.label == LABEL);
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))] // cfg-allow: w 는 macOS 만 쓴다
    let w = WebviewWindowBuilder::from_config(app, conf.ok_or(tauri::Error::WindowNotFound)?)?
        .decorations(tting_task_manager_platform::FRAME_WITHOUT_BUTTONS)
        .on_page_load(|w, p| {
            if p.event() == PageLoadEvent::Finished {
                show(&w);
            }
        })
        .build()?;
    #[cfg(target_os = "macos")] // cfg-allow: ns_window 는 macOS 에만 있다
    w.clone().run_on_main_thread(move || {
        if let Ok(ns) = w.ns_window() {
            // SAFETY: 살아 있는 창의 NSWindow 를 메인 스레드에서 넘긴다.
            unsafe { tting_task_manager_platform::hide_window_buttons(ns) };
        }
    })?;
    Ok(())
}

fn show(w: &WebviewWindow) {
    *w.state::<Quick>().shown.lock().expect("shown") = Some(Instant::now());
    let _ = w.show();
    let _ = w.set_focus();
}

pub(crate) fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
    if let Some(pid) = app.state::<Quick>().from.lock().expect("from").take() {
        let _ = app.run_on_main_thread(move || tting_task_manager_platform::activate_app(pid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_plugin_global_shortcut::Shortcut;

    fn run(held: &mut Hotkey, want: &str, ok: bool) -> Vec<String> {
        let log = std::cell::RefCell::new(vec![]);
        swap(
            held,
            want,
            |s| {
                log.borrow_mut().push(format!("on {s}"));
                ok.then_some(()).ok_or("taken")
            },
            |s| log.borrow_mut().push(format!("off {s}")),
        );
        log.into_inner()
    }

    #[test]
    fn a_failed_shortcut_is_reported_and_tried_again() {
        let mut h = Hotkey::default();
        assert_eq!(run(&mut h, "Alt+Space", false), ["on Alt+Space"]);
        assert_eq!((h.shortcut.as_str(), h.registered), ("Alt+Space", false));
        assert_eq!(run(&mut h, "Alt+Space", true), ["on Alt+Space"]);
        assert!(h.registered);
        assert!(run(&mut h, "Alt+Space", true).is_empty());
        assert_eq!(
            run(&mut h, "Ctrl+Alt+K", true),
            ["off Alt+Space", "on Ctrl+Alt+K"]
        );
        assert_eq!(run(&mut h, "", true), ["off Ctrl+Alt+K"]);
        assert_eq!(h, Hotkey::default());
    }

    #[test]
    fn pressing_again_while_the_window_is_being_made_makes_no_second_one() {
        let making = Making::default();
        let made: usize = std::thread::scope(|s| {
            let runs: Vec<_> = (0..16).map(|_| s.spawn(|| making.start())).collect();
            runs.into_iter()
                .map(|r| usize::from(r.join().unwrap()))
                .sum()
        });
        assert_eq!(made, 1);
        making.done();
        assert!(making.start());
    }

    #[test]
    fn open_in_app_names_the_chat() {
        assert_eq!(
            route_to("S1"),
            json!({ "route": { "screen": "chats", "session": "S1" } })
        );
    }

    #[test]
    fn a_second_press_while_the_window_appears_does_not_close_it() {
        let t = Instant::now();
        assert!(!just_shown(None, t));
        assert!(just_shown(Some(t), t + Duration::from_millis(100)));
        assert!(!just_shown(Some(t), t + JUST_SHOWN));
    }

    #[test]
    fn every_key_settings_accept_is_one_the_plugin_knows() {
        let keys = "Space Enter Tab Home End PageUp PageDown ArrowUp ArrowDown ArrowLeft ArrowRight Comma Period Slash Semicolon Quote BracketLeft BracketRight Backslash Minus Equal Backquote A Z 0 9 F1 F24";
        for k in keys.split(' ') {
            let s =
                tting_task_manager_config::normalize_shortcut(&format!("Ctrl+Alt+Shift+Cmd+{k}"))
                    .unwrap_or_else(|| panic!("{k}"));
            s.parse::<Shortcut>().unwrap_or_else(|e| panic!("{s}: {e}"));
        }
        assert!(
            tting_task_manager_platform::QUICK_CHAT_SHORTCUT
                .parse::<Shortcut>()
                .is_ok()
        );
    }

    #[test]
    fn the_window_is_made_only_when_asked() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let w = conf["app"]["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["label"] == LABEL)
            .unwrap();
        assert_eq!(
            (&w["create"], &w["visible"]),
            (&json!(false), &json!(false))
        );
        assert_eq!(w["url"], "index.html#/quick");
    }

    /// 가려져도 응답을 제때 처리하게 깨워 두는 창은 `main` 뿐이다. 숨겨 두는 이 창은 재운다 (#173).
    #[test]
    fn only_the_main_window_keeps_working_while_covered() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let policy = |label: &str| {
            conf["app"]["windows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|w| w["label"] == label)
                .unwrap()["backgroundThrottling"]
                .clone()
        };
        assert_eq!(policy("main"), json!("throttle"));
        assert_eq!(policy(LABEL), json!(null));
    }
}
