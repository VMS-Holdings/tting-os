//! 바탕화면의 AI 비서 창 `assistant`: tting-task-manager 창 밖, 화면 오른쪽 아래 (설정 `assistant.desktop.enabled`, 끄면 부를 때만 나온다).
//! 창은 투명하고, 캐릭터 · 말풍선 위가 아닌 곳의 누름은 뒤의 창으로 넘긴다. 다른 앱을 쓰는 중의 Ctrl 누름은 키 상태를 읽어 알린다 (`assistant.call` 이 off 면 읽지 않는다).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder};
use tting_task_manager_platform::HoldKeys;

pub(crate) const LABEL: &str = "assistant";
const EVENT: &str = "tting-task-manager://desk";
/// 작업 영역 가장자리에서 띄우는 거리. 화면이 창 안쪽에 고리 · 그림자 자리를 두어서 창은 가장자리에 붙인다
const MARGIN: f64 = 0.0;
const TICK: Duration = Duration::from_millis(40);
/// 누르는 중이거나 막 뗀 뒤에는 짧게 두 번 누르는 것을 놓치지 않게 자주 읽는다
const FAST_TICK: Duration = Duration::from_millis(15);
const FAST_FOR: Duration = Duration::from_millis(600);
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
    keys: AtomicBool,
    /// 말풍선 · 메뉴가 열려 있다
    open: AtomicBool,
    focused: AtomicBool,
    /// 마지막으로 앞에 있던 다른 앱. 말풍선을 닫으면 돌아간다
    last_app: Mutex<Option<i32>>,
    making: AtomicBool,
    moved: AtomicU64,
}

/// 누른 시간(ms)은 데스크톱이 센다. 두 번 누르기는 위젯 화면이 센다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldOut {
    Down,
    Up(u64),
    Cancel,
}

/// 키 상태를 읽어 누름 · 뗌 · 끊김으로 바꾼다. 다른 키가 섞이면 손을 뗄 때까지 다시 세지 않는다(⌘Tab · ⌘C).
#[derive(Debug, Default)]
struct HoldWatch {
    since: Option<Instant>,
    blocked: bool,
}

impl HoldWatch {
    fn step(&mut self, keys: HoldKeys, may: bool, now: Instant) -> Option<HoldOut> {
        let ms = |t: Instant| now.duration_since(t).as_millis() as u64;
        if !may {
            self.blocked = keys != HoldKeys::Up;
            return self.since.take().map(|_| HoldOut::Cancel);
        }
        match keys {
            HoldKeys::Up => {
                self.blocked = false;
                self.since.take().map(|t| HoldOut::Up(ms(t)))
            }
            HoldKeys::Alone if self.blocked => None,
            HoldKeys::Alone if self.since.is_some() => None,
            HoldKeys::Alone => {
                self.since = Some(now);
                Some(HoldOut::Down)
            }
            HoldKeys::Mixed => {
                self.blocked = true;
                self.since.take().map(|_| HoldOut::Cancel)
            }
        }
    }
}

/// 비서가 나와 있는데 위젯이 키 입력을 받지 않을 때(다른 앱을 쓰는 중) 누른 Esc 를 한 번씩 알린다.
#[derive(Debug, Default)]
struct EscWatch {
    down: bool,
}

impl EscWatch {
    fn step(&mut self, watching: bool, down: bool) -> bool {
        let down = watching && down;
        let pressed = down && !self.down;
        self.down = down;
        pressed
    }
}

fn hold_event(out: HoldOut) -> Value {
    let (on, ms) = match out {
        HoldOut::Down => ("down", 0),
        HoldOut::Up(ms) => ("up", ms),
        HoldOut::Cancel => ("cancel", 0),
    };
    json!({ "kind": "hold", "on": on, "ms": ms })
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
    tting_task_manager_config::Paths::from_env()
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

/// (창을 둘지, 키를 읽을지)
fn wanted() -> (bool, bool) {
    let a = tting_task_manager_config::load(&tting_task_manager_config::Paths::from_env())
        .map(|c| c.assistant)
        .unwrap_or_default();
    let keys = a.call.enabled;
    (a.desktop.enabled || keys, keys)
}

pub(crate) fn sync(app: &AppHandle) {
    let open = app.get_webview_window(LABEL);
    let (window, keys) = wanted();
    app.state::<Desk>().keys.store(keys, Ordering::SeqCst);
    match (window, open) {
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
                // 포커스를 가져가지 않고 보인 뒤에야 포커스를 받을 수 있게 한다. 그래야 위젯을 누를 때 위젯이 key · main 창이 되어
                // macOS 가 앱을 활성화하면서 tting-task-manager 창을 앞으로 가져오지 않는다
                // Linux 는 보인 적 없는 창에 클릭 통과를 걸면 창 이벤트 루프가 죽는다 (tao)
                let _ = w.show();
                let _ = w.set_ignore_cursor_events(true);
                let _ = w.set_focusable(true);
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
            tracing::info!(front, "desk: tting-task-manager window focus");
            app.state::<Desk>()
                .main_front
                .store(*front, Ordering::SeqCst);
            let _ = app.emit_to(LABEL, EVENT, json!({ "kind": "shown", "shown": !*front }));
        }
        (LABEL, tauri::WindowEvent::Focused(on)) => {
            app.state::<Desk>().focused.store(*on, Ordering::SeqCst);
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
        let mut let_go: Option<Instant> = None;
        let mut esc = EscWatch::default();
        loop {
            let Some(w) = app.get_webview_window(LABEL) else {
                hold = HoldWatch::default();
                std::thread::sleep(IDLE_TICK);
                continue;
            };
            let desk = app.state::<Desk>();
            if let Some(pid) = tting_task_manager_platform::front_app() {
                *desk.last_app.lock().expect("last app") = Some(pid);
            }
            let may = desk.keys.load(Ordering::SeqCst) && !desk.main_front.load(Ordering::SeqCst);
            let keys = match may {
                true => tting_task_manager_platform::hold_keys(),
                false => HoldKeys::Up,
            };
            let now = Instant::now();
            if let Some(out) = hold.step(keys, may, now) {
                tracing::info!(?out, "desk: hold");
                if matches!(out, HoldOut::Up(_)) {
                    let_go = Some(now);
                }
                let _ = app.emit_to(LABEL, EVENT, hold_event(out));
            }
            let watching = desk.open.load(Ordering::SeqCst) && !desk.focused.load(Ordering::SeqCst);
            if esc.step(
                watching,
                watching && tting_task_manager_platform::escape_down(),
            ) {
                tracing::info!("desk: escape");
                let _ = app.emit_to(LABEL, EVENT, json!({ "kind": "escape" }));
            }
            pass_clicks(&app, &w, &desk);
            let busy =
                hold.since.is_some() || let_go.is_some_and(|t| now.duration_since(t) < FAST_FOR);
            std::thread::sleep(if busy { FAST_TICK } else { TICK });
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
    // 보이는지는 메인 스레드에 묻는다: 메인 스레드(`make`)도 이 잠금을 잡으므로 쥔 채 묻지 않는다
    let changed = *desk.through.lock().expect("through") != Some(through);
    if changed && w.is_visible().unwrap_or(false) && w.set_ignore_cursor_events(through).is_ok() {
        *desk.through.lock().expect("through") = Some(through);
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

/// 말풍선이 글을 받을 때만 위젯이 키 입력을 받는다. 닫으면 쓰던 앱으로 돌아간다(`stay` 면 그대로).
#[tauri::command]
pub(crate) async fn desk_focus(app: AppHandle, on: bool, stay: Option<bool>) -> Result<(), ()> {
    app.state::<Desk>().open.store(on, Ordering::SeqCst);
    let Some(w) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let focused = w.is_focused().unwrap_or(false);
    let back = *app.state::<Desk>().last_app.lock().expect("last app");
    tracing::info!(on, focused, ?back, "desk: focus");
    if on {
        let _ = w.set_focus();
    } else if focused
        && !stay.unwrap_or(false)
        && let Some(pid) = back
    {
        let _ = app.run_on_main_thread(move || tting_task_manager_platform::activate_app(pid));
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn desk_open_app(app: AppHandle, route: Option<Value>) -> Result<(), String> {
    crate::show_main(&app);
    match route {
        Some(route) => app
            .emit_to(
                "main",
                "tting-task-manager://route",
                json!({ "route": route }),
            )
            .map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// 위젯 화면이 받은 신호를 데스크톱 로그에 남긴다 (설치본에서 원인을 찾을 때)
#[tauri::command]
pub(crate) fn desk_log(line: String) {
    tracing::info!("desk: {}", line.chars().take(200).collect::<String>());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Instant {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *T0.get_or_init(Instant::now) + Duration::from_millis(ms)
    }

    #[test]
    fn pressing_alone_reports_down_and_how_long_until_letting_go() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Up, true, at(0)), None);
        assert_eq!(h.step(HoldKeys::Alone, true, at(100)), Some(HoldOut::Down));
        assert_eq!(h.step(HoldKeys::Alone, true, at(150)), None);
        assert_eq!(h.step(HoldKeys::Up, true, at(190)), Some(HoldOut::Up(90)));
        assert_eq!(h.step(HoldKeys::Up, true, at(250)), None);
        assert_eq!(
            hold_event(HoldOut::Up(90)),
            json!({ "kind": "hold", "on": "up", "ms": 90 })
        );
    }

    #[test]
    fn another_key_cancels_and_counting_waits_for_the_hold_key_to_be_let_go() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Alone, true, at(0)), Some(HoldOut::Down));
        assert_eq!(h.step(HoldKeys::Mixed, true, at(50)), Some(HoldOut::Cancel));
        // Ctrl+C 의 C 를 먼저 떼도 Ctrl 을 다시 누르기 전에는 세지 않는다
        assert_eq!(h.step(HoldKeys::Alone, true, at(100)), None);
        assert_eq!(h.step(HoldKeys::Up, true, at(150)), None);
        assert_eq!(h.step(HoldKeys::Alone, true, at(200)), Some(HoldOut::Down));
        // Ctrl+Tab: Tab 을 먼저 누른 채 시작해도 세지 않는다
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Mixed, true, at(0)), None);
        assert_eq!(h.step(HoldKeys::Alone, true, at(50)), None);
    }

    #[test]
    fn while_the_app_window_is_in_front_the_widget_does_not_count() {
        let mut h = HoldWatch::default();
        assert_eq!(h.step(HoldKeys::Alone, false, at(0)), None);
        // 앱 창에서 누르기 시작해 다른 앱으로 가도 손을 떼기 전에는 세지 않는다
        assert_eq!(h.step(HoldKeys::Alone, true, at(50)), None);
        assert_eq!(h.step(HoldKeys::Up, true, at(100)), None);
        assert_eq!(h.step(HoldKeys::Alone, true, at(150)), Some(HoldOut::Down));
        assert_eq!(
            h.step(HoldKeys::Alone, false, at(200)),
            Some(HoldOut::Cancel)
        );
    }

    #[test]
    fn escape_in_another_app_is_reported_once_per_press_while_the_assistant_is_out() {
        let mut e = EscWatch::default();
        assert!(!e.step(false, true));
        assert!(e.step(true, true));
        assert!(!e.step(true, true));
        assert!(!e.step(true, false));
        assert!(e.step(true, true));
        // 위젯이 키 입력을 받는 동안의 Esc 는 화면이 받는다
        assert!(!e.step(false, false));
        assert!(!e.step(false, true));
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
