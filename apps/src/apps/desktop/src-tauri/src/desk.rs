//! 바탕화면의 AI 비서 창 `assistant`: tting-task-manager 창 밖, 화면 오른쪽 아래 (설정 `assistant.desktop.enabled`, 끄면 부를 때만 나온다).
//! 창은 투명하고, 캐릭터 · 말풍선 위가 아닌 곳의 누름은 뒤의 창으로 넘긴다. 다른 앱을 쓰는 중의 Ctrl 누름은 키 상태를 읽어 알린다 (`assistant.call` 이 off 면 읽지 않는다).
//! 앱 안의 비서와 이 위젯의 비서는 함께 나오지 않는다: 누름을 셀 곳은 `count_at` 이 하나만 고르고, 위젯의 비서가 나오면 앱 안의 비서는 들어간다.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Runtime, WebviewWindow, WebviewWindowBuilder,
};
use tting_task_manager_platform::HoldKeys;

pub(crate) const LABEL: &str = "assistant";
const MAIN: &str = "main";
const EVENT: &str = "tting-task-manager://desk";
/// 작업 영역 가장자리에서 띄우는 거리. 화면이 창 안쪽에 고리 · 그림자 자리를 두어서 창은 가장자리에 붙인다
const MARGIN: f64 = 0.0;
/// 대화가 보이는 동안의 창 높이. 작업 영역 위끝을 넘지 않게 줄이되, 말풍선이 들 만큼은 둔다
const TALL: f64 = 760.0;
const TALL_MIN: f64 = 360.0;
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
    /// 앱 안의 비서 · 위젯의 비서가 나와 있다 (화면이 `desk_out` 으로 알린다)
    app_out: AtomicBool,
    widget_out: AtomicBool,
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

/// Ctrl 누름을 세는 곳. 한 번의 누름은 한 곳에서만 센다
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum CountAt {
    /// 데스크톱은 알리지 않는다: 앱 창이 스스로 세거나, 앱 안의 비서가 이미 나와 있다
    #[default]
    Nowhere,
    /// 앱이 맨 앞인데 앱 창이 키 입력을 받지 않는다: 앱 창에 알려 앱 안의 비서가 나온다
    App,
    Widget,
}

/// 누름을 셀 곳을 정하는 지금 모습
#[derive(Debug, Clone, Copy)]
struct Scene {
    /// 설정 「두 번 눌러 부르기」
    call: bool,
    /// 앱 창이 키 입력을 받는다
    main_front: bool,
    /// 앱 창이 화면에 보인다
    main_seen: bool,
    /// 이 앱이 맨 앞이다 (앱 창이 아닌 창 · 메뉴가 포커스를 가졌어도)
    app_front: bool,
    app_out: bool,
    widget_out: bool,
}

fn count_at(s: Scene) -> CountAt {
    if !s.call || s.main_front {
        CountAt::Nowhere
    } else if !s.main_seen {
        CountAt::Widget
    } else if s.app_out {
        CountAt::Nowhere
    } else if s.app_front && !s.widget_out {
        CountAt::App
    } else {
        CountAt::Widget
    }
}

/// 누름을 셀 곳에 알린다. 셀 곳이 바뀌면 앞 곳에서 센 것을 버리게 하고, 손을 뗀 뒤부터 새 곳에서 센다.
#[derive(Debug, Default)]
struct HoldRoute {
    at: CountAt,
    watch: HoldWatch,
}

impl HoldRoute {
    fn step(&mut self, keys: HoldKeys, at: CountAt, now: Instant) -> Option<(CountAt, HoldOut)> {
        let was = std::mem::replace(&mut self.at, at);
        if was != at {
            self.watch.step(keys, false, now);
            return (was != CountAt::Nowhere).then_some((was, HoldOut::Cancel));
        }
        self.watch
            .step(keys, at != CountAt::Nowhere, now)
            .map(|out| (at, out))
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

/// 받는 창과 보낼 것. 화면의 `listen` 은 다른 창에 보낸 것도 받으므로 받을 곳을 `kind` 로 가른다.
fn hold_to(at: CountAt, out: HoldOut) -> Option<(&'static str, Value)> {
    let mut event = hold_event(out);
    match at {
        CountAt::Nowhere => None,
        CountAt::Widget => Some((LABEL, event)),
        CountAt::App => {
            event["kind"] = json!("app_hold");
            Some((MAIN, event))
        }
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

/// 창의 아래에서 작업 영역 위끝까지가 `room` 일 때 대화가 보이는 동안의 높이 (물리 픽셀)
fn tall(room: i32, k: f64) -> i32 {
    room.clamp((TALL_MIN * k) as i32, (TALL * k) as i32)
}

/// 창의 아래(캐릭터가 서는 곳)를 그대로 두고 높이를 `from` 에서 `to` 로 바꾼 자리
fn keep_bottom(p: Place, from: i32, to: i32) -> Place {
    Place {
        y: p.y + from - to,
        ..p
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

/// 말풍선이 닫힌 동안의 창 높이 (물리 픽셀)
fn rest_height(app: &AppHandle, k: f64) -> Option<i32> {
    let conf = app.config().app.windows.iter().find(|w| w.label == LABEL)?;
    Some((conf.height * k).round() as i32)
}

fn save_place(w: &WebviewWindow) {
    let (Ok(Some(m)), Ok(pos), Ok(size), Ok(k)) = (
        w.current_monitor(),
        w.outer_position(),
        w.outer_size(),
        w.scale_factor(),
    ) else {
        return;
    };
    let Some(rest) = rest_height(w.app_handle(), k) else {
        return;
    };
    let p = Place { x: pos.x, y: pos.y };
    let mut all = load_places();
    all.insert(monitor_key(&m), keep_bottom(p, size.height as i32, rest));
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

fn set_height(w: &WebviewWindow, p: Place, width: u32, height: i32, k: f64) -> tauri::Result<()> {
    #[cfg(target_os = "macos")] // cfg-allow: ns_window 는 macOS 에만 있다
    {
        let _ = (p, width);
        let of = w.clone();
        w.run_on_main_thread(move || {
            if let Ok(ns) = of.ns_window() {
                // SAFETY: 살아 있는 창의 NSWindow 를 메인 스레드에서 넘긴다.
                unsafe {
                    tting_task_manager_platform::set_window_height(ns, f64::from(height) / k);
                }
            }
        })
    }
    #[cfg(not(target_os = "macos"))] // cfg-allow: ns_window 는 macOS 에만 있다
    {
        let _ = k;
        w.set_size(tauri::PhysicalSize::new(width, height as u32))?;
        w.set_position(PhysicalPosition::new(p.x, p.y))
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
        (MAIN, tauri::WindowEvent::Focused(front)) => {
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

/// 숨기거나 최소화하지 않았다
fn is_up<R: Runtime>(w: &WebviewWindow<R>) -> bool {
    w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
}

/// 다 가리지 않았다. macOS 가 아니면 알 수 없어 가리지 않은 것으로 친다
#[cfg(target_os = "macos")] // cfg-allow: ns_window 는 macOS 에만 있다
fn uncovered(w: &WebviewWindow) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let win = w.clone();
    let asked = w.run_on_main_thread(move || {
        // SAFETY: 살아 있는 창의 NSWindow 를 메인 스레드에서 넘긴다.
        let seen = win
            .ns_window()
            .is_ok_and(|ns| unsafe { tting_task_manager_platform::window_seen(ns) });
        let _ = tx.send(seen);
    });
    asked.is_ok() && rx.recv().unwrap_or(false)
}

#[cfg(not(target_os = "macos"))] // cfg-allow: 위와 짝
fn uncovered(_: &WebviewWindow) -> bool {
    true
}

fn scene(app: &AppHandle, desk: &Desk) -> Scene {
    let other = tting_task_manager_platform::front_app();
    if let Some(pid) = other {
        *desk.last_app.lock().expect("last app") = Some(pid);
    }
    let call = desk.keys.load(Ordering::SeqCst);
    let main_front = desk.main_front.load(Ordering::SeqCst);
    let app_front = other.is_none() && tting_task_manager_platform::is_front();
    let app_out = desk.app_out.load(Ordering::SeqCst);
    // 메인 스레드에 묻는 값이라 답이 달라질 때만 본다
    let ask = call && !main_front && (app_front || app_out);
    let main_seen = ask
        && app
            .get_webview_window(MAIN)
            .is_some_and(|w| is_up(&w) && uncovered(&w));
    Scene {
        call,
        main_front,
        main_seen,
        app_front,
        app_out,
        widget_out: desk.widget_out.load(Ordering::SeqCst),
    }
}

pub(crate) fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut hold = HoldRoute::default();
        let mut let_go: Option<Instant> = None;
        let mut esc = EscWatch::default();
        loop {
            let Some(w) = app.get_webview_window(LABEL) else {
                hold = HoldRoute::default();
                std::thread::sleep(IDLE_TICK);
                continue;
            };
            let desk = app.state::<Desk>();
            let scene = scene(&app, &desk);
            // 앱 창이 앞이어도 읽는다: 앱 창에서 누른 채 다른 앱으로 가면 손을 뗄 때까지 세지 않는다
            let keys = match scene.call {
                true => tting_task_manager_platform::hold_keys(),
                false => HoldKeys::Up,
            };
            let now = Instant::now();
            if let Some((at, out)) = hold.step(keys, count_at(scene), now) {
                tracing::info!(?at, ?out, "desk: hold");
                if matches!(out, HoldOut::Up(_)) {
                    let_go = Some(now);
                }
                if let Some((label, event)) = hold_to(at, out) {
                    let _ = app.emit_to(label, EVENT, event);
                }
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
            let busy = hold.watch.since.is_some()
                || let_go.is_some_and(|t| now.duration_since(t) < FAST_FOR);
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

/// 비서가 나오고 들어간 것을 앱 창과 위젯이 저마다 알린다. 위젯의 비서가 나오면 앱 안의 비서는 들어간다
/// (앱 창이 앞으로 오면 위젯의 비서가 들어가는 것과 짝이다). 숨기거나 최소화한 앱 창의 비서는 그대로 둔다.
#[tauri::command]
pub(crate) fn desk_out<R: Runtime>(w: WebviewWindow<R>, desk: tauri::State<'_, Desk>, out: bool) {
    let was = match w.label() {
        MAIN => &desk.app_out,
        LABEL => &desk.widget_out,
        _ => return,
    };
    if was.swap(out, Ordering::SeqCst) == out {
        return;
    }
    tracing::info!(window = w.label(), out, "desk: assistant");
    if out && w.label() == LABEL && w.get_webview_window(MAIN).is_some_and(|m| is_up(&m)) {
        let _ = w.emit_to(MAIN, EVENT, json!({ "kind": "widget_out" }));
    }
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

/// 대화가 보이는 동안만 창을 위로 키운다. 늘 크게 두면 macOS 가 창의 위끝을 메뉴 막대 아래에서 멈춰 캐릭터를 화면 위쪽에 둘 수 없다.
#[tauri::command]
pub(crate) async fn desk_stretch(app: AppHandle, on: bool) -> Result<(), String> {
    let Some(w) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    if !tting_task_manager_platform::FIXED_WINDOW_RESIZES {
        return Ok(());
    }
    stretch(&w, on).map_err(|e| e.to_string())
}

fn stretch(w: &WebviewWindow, on: bool) -> tauri::Result<()> {
    let (k, pos, size) = (w.scale_factor()?, w.outer_position()?, w.outer_size()?);
    let (Some(rest), Some(m)) = (rest_height(w.app_handle(), k), w.current_monitor()?) else {
        return Ok(());
    };
    let now = size.height as i32;
    let height = match on {
        true => tall(pos.y + now - area_of(&m).y, k),
        false => rest,
    };
    if height == now {
        return Ok(());
    }
    tracing::info!(on, height, "desk: stretch");
    let p = keep_bottom(Place { x: pos.x, y: pos.y }, now, height);
    set_height(w, p, size.width, height, k)
}

#[tauri::command]
pub(crate) async fn desk_open_app(app: AppHandle, route: Option<Value>) -> Result<(), String> {
    crate::show_main(&app);
    match route {
        Some(route) => app
            .emit_to(
                MAIN,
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

    /// 앱 · 위젯의 비서가 들어가 있고, 다른 앱이 앞이고, 앱 창은 뒤에 보인다
    const OTHER_APP: Scene = Scene {
        call: true,
        main_front: false,
        main_seen: true,
        app_front: false,
        app_out: false,
        widget_out: false,
    };

    #[test]
    fn the_app_in_front_counts_for_the_app_and_never_for_the_widget() {
        let front = Scene {
            app_front: true,
            ..OTHER_APP
        };
        // 앱 창이 키를 받으면 앱 창이 스스로 센다
        let focused = Scene {
            main_front: true,
            ..front
        };
        assert_eq!(count_at(focused), CountAt::Nowhere);
        // 맨 앞 앱을 알 수 없는 OS 에서도 앱 창의 포커스로 안다
        let focused = Scene {
            main_front: true,
            ..OTHER_APP
        };
        assert_eq!(count_at(focused), CountAt::Nowhere);
        // 앱은 앞인데 앱 창만 포커스를 잃었다 (메뉴 · 빠른 대화 · 눌러 본 위젯)
        assert_eq!(count_at(front), CountAt::App);
    }

    #[test]
    fn an_assistant_already_out_in_a_visible_app_window_keeps_the_widget_from_coming_out() {
        for app_front in [true, false] {
            let out = Scene {
                app_front,
                app_out: true,
                ..OTHER_APP
            };
            assert_eq!(count_at(out), CountAt::Nowhere);
        }
    }

    #[test]
    fn another_app_in_front_or_a_hidden_app_window_counts_for_the_widget() {
        assert_eq!(count_at(OTHER_APP), CountAt::Widget);
        for (app_front, app_out) in [(true, true), (true, false), (false, true), (false, false)] {
            let hidden = Scene {
                main_seen: false,
                app_front,
                app_out,
                ..OTHER_APP
            };
            assert_eq!(count_at(hidden), CountAt::Widget, "{hidden:?}");
        }
        // 위젯의 말풍선이 글을 받는 동안에는 이 앱이 맨 앞이다: 앱 안의 비서를 또 부르지 않는다
        let widget_out = Scene {
            app_front: true,
            widget_out: true,
            ..OTHER_APP
        };
        assert_eq!(count_at(widget_out), CountAt::Widget);
    }

    /// pairwise.mjs: 설정 × 앱 창 포커스 × 앱 창 보임 × 맨 앞 앱 × 앱 안의 비서 × 위젯의 비서
    #[test]
    fn where_presses_count_for_each_pair_of_conditions() {
        use CountAt::{Nowhere, Widget};
        for (call, main_front, main_seen, app_front, app_out, widget_out, at) in [
            (true, true, true, true, true, true, Nowhere),
            (true, false, false, false, false, false, Widget),
            (false, true, false, false, true, true, Nowhere),
            (false, false, true, true, false, false, Nowhere),
            (true, true, false, true, false, true, Nowhere),
            (true, false, true, false, true, true, Nowhere),
            (true, true, true, true, true, false, Nowhere),
        ] {
            let s = Scene {
                call,
                main_front,
                main_seen,
                app_front,
                app_out,
                widget_out,
            };
            assert_eq!(count_at(s), at, "{s:?}");
        }
    }

    #[test]
    fn when_the_front_app_changes_between_two_presses_neither_place_gets_both() {
        for (first, second) in [
            (CountAt::Widget, CountAt::App),
            (CountAt::App, CountAt::Widget),
            (CountAt::Widget, CountAt::Nowhere),
        ] {
            let mut h = HoldRoute::default();
            assert_eq!(h.step(HoldKeys::Up, first, at(0)), None);
            assert_eq!(
                h.step(HoldKeys::Alone, first, at(10)),
                Some((first, HoldOut::Down))
            );
            assert_eq!(
                h.step(HoldKeys::Up, first, at(90)),
                Some((first, HoldOut::Up(80)))
            );
            // 센 하나를 버린다
            assert_eq!(
                h.step(HoldKeys::Up, second, at(150)),
                Some((first, HoldOut::Cancel))
            );
            let down = (second != CountAt::Nowhere).then_some((second, HoldOut::Down));
            assert_eq!(h.step(HoldKeys::Alone, second, at(200)), down);
        }
    }

    #[test]
    fn a_press_held_while_the_front_app_changes_counts_nowhere() {
        // 앱 창에서 누른 채 다른 앱으로 갔다
        let mut h = HoldRoute::default();
        assert_eq!(h.step(HoldKeys::Alone, CountAt::Nowhere, at(0)), None);
        assert_eq!(h.step(HoldKeys::Alone, CountAt::Widget, at(40)), None);
        assert_eq!(h.step(HoldKeys::Alone, CountAt::Widget, at(80)), None);
        assert_eq!(h.step(HoldKeys::Up, CountAt::Widget, at(120)), None);
        assert_eq!(
            h.step(HoldKeys::Alone, CountAt::Widget, at(160)),
            Some((CountAt::Widget, HoldOut::Down))
        );
        // 다른 앱에서 누른 채 앱으로 왔다
        assert_eq!(
            h.step(HoldKeys::Alone, CountAt::App, at(200)),
            Some((CountAt::Widget, HoldOut::Cancel))
        );
        assert_eq!(h.step(HoldKeys::Up, CountAt::App, at(240)), None);
    }

    #[test]
    fn presses_for_the_app_and_for_the_widget_are_told_apart_by_kind() {
        assert_eq!(hold_to(CountAt::Nowhere, HoldOut::Down), None);
        assert_eq!(
            hold_to(CountAt::Widget, HoldOut::Up(90)),
            Some((LABEL, json!({ "kind": "hold", "on": "up", "ms": 90 })))
        );
        assert_eq!(
            hold_to(CountAt::App, HoldOut::Up(90)),
            Some((MAIN, json!({ "kind": "app_hold", "on": "up", "ms": 90 })))
        );
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        fn scenes() -> impl Strategy<Value = Scene> {
            any::<[bool; 6]>().prop_map(
                |[call, main_front, main_seen, app_front, app_out, widget_out]| Scene {
                    call,
                    main_front,
                    main_seen,
                    app_front,
                    app_out,
                    widget_out,
                },
            )
        }

        fn keys() -> impl Strategy<Value = HoldKeys> {
            prop_oneof![
                4 => Just(HoldKeys::Up),
                4 => Just(HoldKeys::Alone),
                1 => Just(HoldKeys::Mixed),
            ]
        }

        fn places() -> impl Strategy<Value = CountAt> {
            prop_oneof![
                Just(CountAt::Nowhere),
                Just(CountAt::App),
                Just(CountAt::Widget),
            ]
        }

        proptest! {
            /// 불변: 앱 안의 비서가 보이는 채 나와 있으면 어디서도 세지 않고, 위젯의 비서가 나와 있으면 앱에서 세지 않는다
            #[test]
            fn a_press_never_brings_out_a_second_assistant(s in scenes()) {
                let at = count_at(s);
                if s.main_front || !s.call {
                    prop_assert_eq!(at, CountAt::Nowhere);
                }
                if s.main_seen && s.app_out {
                    prop_assert_eq!(at, CountAt::Nowhere);
                }
                if s.main_seen && s.app_front && !s.widget_out {
                    prop_assert_ne!(at, CountAt::Widget);
                }
                if s.widget_out {
                    prop_assert_ne!(at, CountAt::App);
                }
                if s.call && !s.main_front && !s.main_seen {
                    prop_assert_eq!(at, CountAt::Widget);
                }
            }

            /// 불변: 다른 곳에 알리기 전에 앞 곳에서 센 것을 버리게 하고, 뗌 앞에는 같은 곳의 누름이 있다.
            /// 멱등: 같은 모습을 다시 읽으면 알리지 않는다
            #[test]
            fn presses_are_counted_in_one_place_at_a_time(
                steps in prop::collection::vec((keys(), places(), 5u64..200), 1..80)
            ) {
                let mut h = HoldRoute::default();
                let mut now = 0;
                let mut counting = CountAt::Nowhere;
                let mut down = false;
                for (keys, place, ms) in steps {
                    now += ms;
                    if let Some((to, out)) = h.step(keys, place, at(now)) {
                        prop_assert_ne!(to, CountAt::Nowhere);
                        prop_assert!(counting == CountAt::Nowhere || counting == to);
                        match out {
                            HoldOut::Down => {
                                prop_assert!(!down);
                                prop_assert_eq!(to, place);
                                down = true;
                                counting = to;
                            }
                            HoldOut::Up(_) => {
                                prop_assert!(down);
                                prop_assert_eq!(to, place);
                                down = false;
                            }
                            HoldOut::Cancel => {
                                down = false;
                                counting = CountAt::Nowhere;
                            }
                        }
                    }
                    prop_assert_eq!(h.step(keys, place, at(now)), None);
                }
            }
        }
    }

    mod out {
        use std::sync::mpsc::{Receiver, channel};

        use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
        use tauri::{App, Listener};

        use super::*;

        fn app() -> (App<MockRuntime>, Receiver<String>) {
            let app = mock_builder()
                .manage(Desk::default())
                .build(mock_context(noop_assets()))
                .unwrap();
            for label in [MAIN, LABEL, "quick"] {
                if app.get_webview_window(label).is_none() {
                    WebviewWindowBuilder::new(&app, label, Default::default())
                        .build()
                        .unwrap();
                }
            }
            let (tx, rx) = channel();
            app.listen_any(EVENT, move |e| {
                let _ = tx.send(e.payload().to_string());
            });
            (app, rx)
        }

        fn tell(app: &App<MockRuntime>, label: &str, out: bool) {
            desk_out(app.get_webview_window(label).unwrap(), app.state(), out);
        }

        fn both(app: &App<MockRuntime>) -> (bool, bool) {
            let d = app.state::<Desk>();
            (
                d.app_out.load(Ordering::SeqCst),
                d.widget_out.load(Ordering::SeqCst),
            )
        }

        #[test]
        fn each_window_reports_its_own_assistant() {
            let (app, _rx) = app();
            tell(&app, "quick", true);
            assert_eq!(both(&app), (false, false));
            tell(&app, MAIN, true);
            assert_eq!(both(&app), (true, false));
            tell(&app, LABEL, true);
            assert_eq!(both(&app), (true, true));
            tell(&app, MAIN, false);
            tell(&app, LABEL, false);
            assert_eq!(both(&app), (false, false));
        }

        #[test]
        fn the_widget_coming_out_sends_the_assistant_in_the_app_away() {
            let (app, rx) = app();
            tell(&app, MAIN, true);
            tell(&app, LABEL, false);
            assert!(rx.try_recv().is_err());
            tell(&app, LABEL, true);
            let told = rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&told).unwrap(),
                json!({ "kind": "widget_out" })
            );
            // 같은 것을 다시 알려도 한 번만 보낸다
            tell(&app, LABEL, true);
            assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        }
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
    fn a_long_talk_grows_the_window_upwards_and_stops_at_the_top_of_the_work_area() {
        assert_eq!(tall(1000, 1.0), 760);
        assert_eq!(tall(2000, 2.0), 1520);
        assert_eq!(tall(700, 1.0), 700);
        // 화면 맨 위 가까이 두었다: 입력칸은 보일 만큼 둔다
        assert_eq!(tall(150, 1.0), 360);

        let p = Place { x: 868, y: 280 };
        let up = keep_bottom(p, 540, 760);
        assert_eq!(up, Place { x: 868, y: 60 });
        assert_eq!(keep_bottom(up, 760, 540), p);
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
