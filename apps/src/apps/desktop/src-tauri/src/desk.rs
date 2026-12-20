//! 바탕화면의 AI 비서 창 `assistant`: tting-os 창 밖, 화면 오른쪽 아래에 늘 떠 있다 (설정 `assistant.desktop.enabled`).
//! 창은 투명하고, 캐릭터 · 말풍선 위가 아닌 곳의 누름은 뒤의 창으로 넘긴다. 다른 앱을 쓰는 중의 ⌘ · Ctrl 누름은 키 상태를 읽어 알린다.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder};
use tting_os_platform::HoldKeys;

pub(crate) const LABEL: &str = "assistant";
const EVENT: &str = "tting-os://desk";
/// 작업 영역 가장자리에서 띄우는 거리. 화면이 창 안쪽에 고리 · 그림자 자리를 두어서 창은 가장자리에 붙인다
const MARGIN: f64 = 0.0;
const TICK: Duration = Duration::from_millis(50);
const IDLE_TICK: Duration = Duration::from_millis(250);
/// 끌어 옮기는 동안은 자리를 쓰지 않고, 멈춘 뒤에 한 번 쓴다
const SAVE_AFTER: Duration = Duration::from_millis(500);

/// 창 안에서 누름을 받는 곳 (CSS 픽셀, 창 왼쪽 위 기준)
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub(crate) struct HitRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// 모니터마다 기억한 창 자리 (물리 픽셀, 창 왼쪽 위)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Default)]
pub(crate) struct Desk {
    hits: Mutex<Vec<HitRect>>,
    through: Mutex<Option<bool>>,
    main_front: AtomicBool,
    /// 말풍선을 열 때 앞에 있던 앱. 닫으면 돌아간다
    from: Mutex<Option<i32>>,
    making: AtomicBool,
    moved: AtomicU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldOut {
    Down,
    Up,
    Cancel,
}

/// 키 상태를 1초에 20번 읽어 누름 · 뗌 · 끊김으로 바꾼다. 다른 키가 섞이면 손을 뗄 때까지 다시 세지 않는다(⌘Tab · ⌘C).
#[derive(Debug, Default)]
struct HoldWatch {
    holding: bool,
    blocked: bool,
}

impl HoldWatch {
    fn step(&mut self, keys: HoldKeys, may: bool) -> Option<HoldOut> {
        if !may {
            self.blocked = keys != HoldKeys::Up;
            return std::mem::take(&mut self.holding).then_some(HoldOut::Cancel);
        }
        match keys {
            HoldKeys::Up => {
                self.blocked = false;
                std::mem::take(&mut self.holding).then_some(HoldOut::Up)
            }
            HoldKeys::Alone if self.blocked || self.holding => None,
            HoldKeys::Alone => {
                self.holding = true;
                Some(HoldOut::Down)
            }
            HoldKeys::Mixed => {
                self.blocked = true;
                std::mem::take(&mut self.holding).then_some(HoldOut::Cancel)
            }
        }
    }
}

fn inside(hits: &[HitRect], x: f64, y: f64) -> bool {
    hits.iter()
        .any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
}

fn corner(area: Area, size: (i32, i32), margin: i32) -> Place {
    Place {
        x: area.x + area.w - size.0 - margin,
        y: area.y + area.h - size.1 - margin,
    }
}

/// 기억한 자리에 창의 오른쪽 아래(캐릭터가 서는 곳)가 작업 영역 안에 드는가
fn fits(area: Area, size: (i32, i32), p: Place) -> bool {
    let (right, bottom) = (p.x + size.0, p.y + size.1);
    right > area.x + size.0 / 4
        && right <= area.x + area.w + size.0 / 4
        && bottom > area.y + size.1 / 4
        && bottom <= area.y + area.h + size.1 / 4
}

fn places_file() -> PathBuf {
    tting_os_config::Paths::from_env()
        .data_dir()
        .join("desk-assistant.json")
}

fn load_places() -> HashMap<String, Place> {
    std::fs::read(places_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn area_of(m: &tauri::Monitor) -> Area {
    let a = m.work_area();
    Area {
        x: a.position.x,
        y: a.position.y,
        w: a.size.width as i32,
        h: a.size.height as i32,
    }
}

fn monitor_key(m: &tauri::Monitor) -> String {
    m.name().cloned().unwrap_or_default()
}

fn place_for(app: &AppHandle, w: &WebviewWindow) -> Option<PhysicalPosition<i32>> {
    let saved = load_places();
    let size = w.outer_size().ok()?;
    let size = (size.width as i32, size.height as i32);
    for m in app.available_monitors().ok()? {
        if let Some(p) = saved.get(&monitor_key(&m))
            && fits(area_of(&m), size, *p)
        {
            return Some(PhysicalPosition::new(p.x, p.y));
        }
    }
    let m = app.primary_monitor().ok()??;
    let p = corner(area_of(&m), size, (MARGIN * m.scale_factor()) as i32);
    Some(PhysicalPosition::new(p.x, p.y))
}

fn save_place(w: &WebviewWindow) {
    let (Ok(Some(m)), Ok(pos)) = (w.current_monitor(), w.outer_position()) else {
        return;
    };
    let mut all = load_places();
    all.insert(monitor_key(&m), Place { x: pos.x, y: pos.y });
    let path = places_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(b) = serde_json::to_vec_pretty(&all)
        && let Err(e) = std::fs::write(&path, b)
    {
        tracing::warn!(error = %e, "desk assistant place not saved");
    }
}

fn enabled() -> bool {
    tting_os_config::load(&tting_os_config::Paths::from_env())
        .map(|c| c.assistant.desktop.enabled)
        .unwrap_or(true)
}

pub(crate) fn sync(app: &AppHandle) {
    let open = app.get_webview_window(LABEL);
    match (enabled(), open) {
        (true, None) => make(app),
        (false, Some(w)) => {
            app.state::<Desk>().hits.lock().expect("hits").clear();
            let _ = w.destroy();
        }
        _ => {}
    }
}

fn make(app: &AppHandle) {
    let desk = app.state::<Desk>();
    if desk.making.swap(true, Ordering::SeqCst) {
        return;
    }
    *desk.through.lock().expect("through") = None;
    // Windows 에서는 이벤트 처리 중에 창을 만들면 멈춘다 (quick 과 같다).
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = create(&app) {
            tracing::warn!(error = %e, "desk assistant window failed");
        }
        app.state::<Desk>().making.store(false, Ordering::SeqCst);
    });
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let conf = app.config().app.windows.iter().find(|w| w.label == LABEL);
    let w = WebviewWindowBuilder::from_config(app, conf.ok_or(tauri::Error::WindowNotFound)?)?
        .on_page_load(|w, p| {
            if p.event() == PageLoadEvent::Finished {
                // 포커스를 가져가지 않고 보인다 (macOS 는 key 창이 되지 않고, Windows 는 활성화하지 않는다)
                let _ = w.set_ignore_cursor_events(true);
                let _ = w.show();
            }
        })
        .build()?;
    if let Some(p) = place_for(app, &w) {
        w.set_position(p)?;
    }
    Ok(())
}

pub(crate) fn on_window_event(w: &tauri::Window, ev: &tauri::WindowEvent) {
    let app = w.app_handle();
    match (w.label(), ev) {
        ("main", tauri::WindowEvent::Focused(front)) => {
            app.state::<Desk>()
                .main_front
                .store(*front, Ordering::SeqCst);
            let _ = app.emit_to(LABEL, EVENT, json!({ "kind": "shown", "shown": !*front }));
        }
        (LABEL, tauri::WindowEvent::Moved(_)) => {
            let n = app.state::<Desk>().moved.fetch_add(1, Ordering::SeqCst) + 1;
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(SAVE_AFTER).await;
                if app.state::<Desk>().moved.load(Ordering::SeqCst) == n
                    && let Some(w) = app.get_webview_window(LABEL)
                {
                    save_place(&w);
                }
            });
        }
        _ => {}
    }
}

pub(crate) fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut hold = HoldWatch::default();
        loop {
            let Some(w) = app.get_webview_window(LABEL) else {
                hold = HoldWatch::default();
                std::thread::sleep(IDLE_TICK);
                continue;
            };
            let desk = app.state::<Desk>();
            let shown = !desk.main_front.load(Ordering::SeqCst);
            if let Some(out) = hold.step(tting_os_platform::hold_keys(), shown) {
                let on = match out {
                    HoldOut::Down => "down",
                    HoldOut::Up => "up",
                    HoldOut::Cancel => "cancel",
                };
                let _ = app.emit_to(LABEL, EVENT, json!({ "kind": "hold", "on": on }));
            }
            pass_clicks(&app, &w, &desk);
            std::thread::sleep(TICK);
        }
    });
}

fn pass_clicks(app: &AppHandle, w: &WebviewWindow, desk: &Desk) {
    let hits = desk.hits.lock().expect("hits").clone();
    let through = hits.is_empty()
        || !(|| {
            let c = app.cursor_position().ok()?;
            let pos = w.outer_position().ok()?;
            let k = w.scale_factor().ok()?;
            Some(inside(
                &hits,
                (c.x - f64::from(pos.x)) / k,
                (c.y - f64::from(pos.y)) / k,
            ))
        })()
        .unwrap_or(false);
    let mut was = desk.through.lock().expect("through");
    if *was != Some(through) && w.set_ignore_cursor_events(through).is_ok() {
        *was = Some(through);
    }
}

#[tauri::command]
pub(crate) fn desk_hits(desk: tauri::State<'_, Desk>, rects: Vec<HitRect>) {
    *desk.hits.lock().expect("hits") = rects;
}

#[tauri::command]
pub(crate) fn desk_state(desk: tauri::State<'_, Desk>) -> Value {
    json!({ "shown": !desk.main_front.load(Ordering::SeqCst) })
}

/// 말풍선이 글을 받을 때만 위젯이 키 입력을 받는다. 닫으면 쓰던 앱으로 돌아간다.
#[tauri::command]
pub(crate) async fn desk_focus(app: AppHandle, on: bool) -> Result<(), ()> {
    let Some(w) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let desk = app.state::<Desk>();
    if on {
        let mut from = desk.from.lock().expect("from");
        if from.is_none() {
            *from = tting_os_platform::front_app();
        }
        let _ = w.set_focusable(true);
        let _ = w.set_focus();
    } else {
        let focused = w.is_focused().unwrap_or(false);
        let _ = w.set_focusable(false);
        if let Some(pid) = desk.from.lock().expect("from").take()
            && focused
        {
            tting_os_platform::activate_app(pid);
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn desk_open_app(app: AppHandle, route: Option<Value>) -> Result<(), String> {
    app.state::<Desk>().from.lock().expect("from").take();
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_focusable(false);
    }
    crate::show_main(&app);
    match route {
        Some(route) => app
            .emit_to("main", "tting-os://route", json!({ "route": route }))
            .map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holding_alone_then_letting_go_is_a_down_and_an_up() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Up, true), None);
        assert_eq!(h.step(HoldKeys::Alone, true), Some(HoldOut::Down));
        assert_eq!(h.step(HoldKeys::Alone, true), None);
        assert_eq!(h.step(HoldKeys::Up, true), Some(HoldOut::Up));
        assert_eq!(h.step(HoldKeys::Up, true), None);
    }

    #[test]
    fn another_key_cancels_and_counting_waits_for_the_hold_key_to_be_let_go() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Alone, true), Some(HoldOut::Down));
        assert_eq!(h.step(HoldKeys::Mixed, true), Some(HoldOut::Cancel));
        // ⌘C 의 C 를 먼저 떼도 ⌘ 를 다시 누르기 전에는 세지 않는다
        assert_eq!(h.step(HoldKeys::Alone, true), None);
        assert_eq!(h.step(HoldKeys::Up, true), None);
        assert_eq!(h.step(HoldKeys::Alone, true), Some(HoldOut::Down));
        // ⌘Tab: Tab 을 먼저 누른 채 시작해도 세지 않는다
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Mixed, true), None);
        assert_eq!(h.step(HoldKeys::Alone, true), None);
    }

    #[test]
    fn while_the_app_window_is_in_front_the_widget_does_not_count() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Alone, false), None);
        // 앱 창에서 누르기 시작해 다른 앱으로 가도 손을 떼기 전에는 세지 않는다
        assert_eq!(h.step(HoldKeys::Alone, true), None);
        assert_eq!(h.step(HoldKeys::Up, true), None);
        assert_eq!(h.step(HoldKeys::Alone, true), Some(HoldOut::Down));
        assert_eq!(h.step(HoldKeys::Alone, false), Some(HoldOut::Cancel));
    }

    #[test]
    fn clicks_pass_through_outside_the_character_and_balloon() {
        let hits = [
            HitRect {
                x: 440.0,
                y: 420.0,
                w: 104.0,
                h: 104.0,
            },
            HitRect {
                x: 30.0,
                y: 300.0,
                w: 392.0,
                h: 200.0,
            },
        ];
        assert!(inside(&hits, 500.0, 480.0));
        assert!(inside(&hits, 100.0, 400.0));
        assert!(!inside(&hits, 10.0, 10.0));
        assert!(!inside(&hits, 544.0, 480.0));
        assert!(!inside(&[], 500.0, 480.0));
    }

    #[test]
    fn the_first_place_is_the_bottom_right_of_the_work_area() {
        // 1440x900 화면에 위 막대 25, 아래 Dock 80
        let area = Area {
            x: 0,
            y: 25,
            w: 1440,
            h: 795,
        };
        assert_eq!(corner(area, (560, 540), 12), Place { x: 868, y: 268 });
        // 왼쪽에 놓인 두 번째 모니터
        let left = Area {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1040,
        };
        assert_eq!(corner(left, (560, 540), 12), Place { x: -572, y: 488 });
    }

    #[test]
    fn a_remembered_place_is_used_only_while_the_character_stays_on_that_screen() {
        let area = Area {
            x: 0,
            y: 25,
            w: 1440,
            h: 795,
        };
        let size = (560, 540);
        assert!(fits(area, size, corner(area, size, 12)));
        assert!(fits(area, size, Place { x: 0, y: 0 }));
        assert!(!fits(area, size, Place { x: 2000, y: 268 }));
        assert!(!fits(area, size, Place { x: -600, y: 268 }));
        assert!(!fits(area, size, Place { x: 868, y: 900 }));
    }
}
