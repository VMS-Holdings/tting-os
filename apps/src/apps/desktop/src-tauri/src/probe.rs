//! 임시 점검. 머지하지 않는다.
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::rpc::Api;

static GOT: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("PROBE_DIR").unwrap_or_default())
}

fn log(name: &str, v: &Value) {
    let line = format!("PROBE {name} {v}");
    eprintln!("{line}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(dir().join("out.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

#[tauri::command]
pub(crate) fn probe_report(name: String, value: Value) {
    if name.starts_with("at_") {
        let t = START.elapsed().as_millis();
        log(&name, &json!({"t": t, "page": value}));
        return;
    }
    GOT.lock().unwrap().push((name, value));
}

#[tauri::command]
pub(crate) async fn probe_wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

const HELP: &str = "const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));const until=async(f,ms=12000)=>{const t=Date.now();for(;;){const v=f();if(v)return v;if(Date.now()-t>ms)throw new Error('timeout '+f);await sleep(100)}};const q=(s)=>document.querySelector(s);const rect=(e)=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(Math.round)};";

async fn js(app: &AppHandle, name: &str, body: &str) -> Value {
    let code = format!(
        "(async()=>{{{HELP}let v;try{{v=await(async()=>{{{body}}})()}}catch(e){{v={{error:String(e)}}}};await window.__TAURI_INTERNALS__.invoke('probe_report',{{name:'{name}',value:v??null}})}})()"
    );
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(&code);
    }
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut got = GOT.lock().unwrap();
        if let Some(i) = got.iter().position(|(n, _)| n == name) {
            let v = got.remove(i).1;
            log(name, &v);
            return v;
        }
    }
    log(name, &json!("no answer from the page"));
    Value::Null
}

async fn call(app: &AppHandle, method: &str, args: Value) -> Value {
    let api = app.state::<Api>().inner().clone();
    let v = api.call(method, args).await;
    if v["ok"] == false {
        log(method, &v);
    }
    v["value"].clone()
}

fn os_mouse(mode: &str, from: (f64, f64), to: (f64, f64)) {
    let n = |v: f64| (v.round() as i64).to_string();
    let script = std::env::var("PROBE_DRAG").unwrap_or_default();
    let mut parts = script.split_whitespace();
    let Some(bin) = parts.next() else { return };
    let out = std::process::Command::new(bin)
        .args(parts)
        .args([n(from.0), n(from.1), n(to.0), n(to.1), mode.into()])
        .output();
    match out {
        Ok(o) if !o.status.success() => log(
            "os_mouse",
            &json!({"code": o.status.code(), "out": String::from_utf8_lossy(&o.stdout), "err": String::from_utf8_lossy(&o.stderr)}),
        ),
        Ok(_) => {}
        Err(e) => log("os_mouse", &json!(e.to_string())),
    }
}

fn shot(name: &str) {
    if let Ok(s) = std::env::var("PROBE_SHOT") {
        let mut parts = s.split_whitespace();
        if let Some(bin) = parts.next() {
            let _ = std::process::Command::new(bin)
                .args(parts)
                .arg(dir().join(format!("{name}.png")))
                .output();
        }
    }
}


pub(crate) fn spawn(app: AppHandle) {
    let _ = *START;
    tauri::async_runtime::spawn(async move {
        for _ in 0..240 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let api = app.state::<Api>().inner().clone();
            if api.call("chat.processes", json!({})).await["ok"] == true {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let stage = std::env::var("PROBE_STAGE").unwrap_or_default();
        log("stage", &json!(stage));
        panes(&app).await;
        app.exit(0);
    });
}

fn main_window(app: &AppHandle) -> tauri::WebviewWindow {
    app.get_webview_window("main").expect("main")
}

/// 화면 안의 자리(px)를 OS 마우스 자리로 바꾼다
fn screen(app: &AppHandle, x: f64, y: f64) -> (f64, f64) {
    let w = main_window(app);
    let scale = w.scale_factor().unwrap_or(1.0);
    let p = w.inner_position().unwrap_or_default();
    let k = if std::env::var("PROBE_POINTS").is_ok() { 1.0 } else { scale };
    (f64::from(p.x) / scale * k + x * k, f64::from(p.y) / scale * k + y * k)
}

async fn at(app: &AppHandle, name: &str, find: &str) -> (f64, f64) {
    let r = js(app, name, &format!("const p=await until(()=>{find});const hit=document.elementFromPoint(p[0],p[1]);return {{x:p[0],y:p[1],hit:hit?(hit.dataset.testid||hit.tagName)+':'+(hit.textContent||'').slice(0,24):null}}")).await;
    screen(app, r["x"].as_f64().unwrap_or(0.0), r["y"].as_f64().unwrap_or(0.0))
}

async fn mouse(mode: &'static str, from: (f64, f64), to: (f64, f64)) {
    tokio::task::spawn_blocking(move || os_mouse(mode, from, to)).await.ok();
    tokio::time::sleep(Duration::from_millis(1500)).await;
}

/// 끄는 도중(놓기 직전)의 화면을 찍는다
async fn drag_shot(name: &'static str, from: (f64, f64), to: (f64, f64)) {
    let snap = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2150));
        shot(name);
    });
    mouse("drag", from, to).await;
    let _ = snap.join();
}

const STATE: &str = "return {panes:[...document.querySelectorAll('[data-pane]')].filter(e=>!e.hidden&&e.getBoundingClientRect().width>0).map(e=>[e.dataset.pane,...rect(e)]),d:window.__d,menus:document.querySelectorAll('[role=menu]').length,ghost:document.querySelectorAll('[data-pane-ghost]').length,hash:location.hash}";
const COUNT: &str = "window.__d={};for(const k of ['dragstart','pointerdown','pointerup','pointercancel','mousedown','click'])document.addEventListener(k,()=>{window.__d[k]=(window.__d[k]||0)+1},true);";

fn center(sel: &str) -> String {
    format!("(()=>{{const b={sel};if(!b)return null;const [x,y,w,h]=rect(b);return [x+w/2,y+h/2]}})()")
}
fn in_pane(pane: &str, fx: f64, fy: f64) -> String {
    format!("(()=>{{const b=q('[data-pane=\"{pane}\"]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+w*{fx},y+h*{fy}]}})()")
}

async fn panes(app: &AppHandle) {
    let w = main_window(app);
    let mon = w.current_monitor().ok().flatten().map(|m| (m.size().width, m.size().height, m.scale_factor()));
    log("monitor", &json!(format!("{mon:?}")));
    let _ = w.set_size(tauri::LogicalSize::new(1300.0, 680.0));
    let _ = w.set_position(tauri::LogicalPosition::new(-216.0, 30.0));
    let _ = w.set_focus();
    let _ = w.eval("if(!location.search.includes('seed=topics'))location.search='?seed=topics'");
    tokio::time::sleep(Duration::from_secs(6)).await;
    let _ = w.set_focus();
    js(app, "open", &format!("location.hash='#/chats?session=S3003';await until(()=>q('[data-pane=\"chat:S3003\"]'));await sleep(800);{COUNT}return {{ua:navigator.userAgent,inner:[innerWidth,innerHeight]}}")).await;
    js(app, "before", STATE).await;

    // A. 목록의 대화 줄을 끌어 칸 아래 가장자리에 놓는다
    let from = at(app, "row", "(()=>{const b=[...document.querySelectorAll('[data-tour=rooms-list] [data-pane-drag]')].find(e=>/Neo4j index question/.test(e.textContent));if(!b)return null;const [x,y,w,h]=rect(b);return [x+40,y+h/2]})()").await;
    let to = at(app, "edge", &in_pane("chat:S3003", 0.3, 0.9)).await;
    drag_shot("1-list-to-edge", from, to).await;
    js(app, "A_list_to_edge", STATE).await;

    // B. 칸 제목 줄을 끌어 다른 칸 가운데에 놓는다 (자리 바꾸기)
    let from = at(app, "head", "(()=>{const b=q('[data-pane=\"chat:S3006\"] [data-pane-head]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+60,y+h/2]})()").await;
    let to = at(app, "center", &in_pane("chat:S3003", 0.35, 0.5)).await;
    drag_shot("2-head-to-center", from, to).await;
    js(app, "B_head_to_center", STATE).await;

    // C. 끌고 난 직후 첫 누르기: 「나누기」 메뉴가 열린다
    let b = at(app, "split_btn", &center("q('[data-pane=\"chat:S3003\"] [data-testid=pane-split]')")).await;
    mouse("click", b, b).await;
    js(app, "C_menu_after_drag", STATE).await;
    shot("3-menu");
    js(app, "close_menu", "document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await sleep(400);return document.querySelectorAll('[role=menu]').length").await;

    // D. 다시 끌고 난 직후 경계를 끈다
    let from = at(app, "head2", "(()=>{const b=q('[data-pane=\"chat:S3006\"] [data-pane-head]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+60,y+h/2]})()").await;
    let to = at(app, "center2", &in_pane("chat:S3003", 0.35, 0.5)).await;
    mouse("drag", from, to).await;
    js(app, "D_swapped_back", STATE).await;
    let from = at(app, "sep", "(()=>{const b=q('[data-panes] [role=separator]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+Math.min(w/2,200),y+Math.min(h/2,200)]})()").await;
    mouse("drag", from, (from.0 + 50.0, from.1 + 50.0)).await;
    js(app, "D_border_after_drag", STATE).await;

    // E. 대화가 만든 파일 카드를 끌어 놓는다
    let from = at(app, "card", "(()=>{const b=[...document.querySelectorAll('[data-pane=\"chat:S3003\"] [data-testid=output-card]')].find(e=>{const r=e.getBoundingClientRect();const p=e.closest('[data-pane]').getBoundingClientRect();return r.top>p.top+60&&r.bottom<p.bottom-20});if(!b)return null;const [x,y,w,h]=rect(b);return [x+60,y+h/2]})()").await;
    let to = at(app, "into", &in_pane("chat:S3006", 0.4, 0.5)).await;
    drag_shot("4-file-card", from, to).await;
    js(app, "E_file_card", STATE).await;

    // F. 할 일 방: Run 탭을 떼어 칸 아래에 놓는다. 그 뒤 탭을 눌러 본다
    js(app, "room", &format!("location.hash='#/rooms?task=%23T1001&run=R4001';await until(()=>q('[data-pane=\"run:R4001\"]'));await sleep(1000);{COUNT}return true")).await;
    js(app, "F_before", STATE).await;
    let from = at(app, "tab", &center("[...document.querySelectorAll('[data-pane=\"run:R4001\"] [role=tab]')].find(e=>/Run B/.test(e.textContent))")).await;
    let to = at(app, "below", &in_pane("run:R4001", 0.3, 0.9)).await;
    drag_shot("5-run-tab", from, to).await;
    js(app, "F_tab_torn", STATE).await;
    let b = at(app, "close", &center("q('[data-pane=\"run:R4002\"] [data-testid=pane-close]')")).await;
    mouse("click", b, b).await;
    js(app, "F_closed", STATE).await;
    let b = at(app, "tab2", &center("[...document.querySelectorAll('[data-pane=\"run:R4001\"] [role=tab]')].find(e=>/Run B/.test(e.textContent))")).await;
    mouse("click", b, b).await;
    js(app, "F_tab_clicked", STATE).await;

    // G. Run 목록에서 Run 카드를 끌어 놓는다
    js(app, "list", "location.hash='#/rooms?task=%23T1004';await sleep(300);location.hash='#/rooms?task=%23T1001';await sleep(300);const back=q('[data-testid=back-runs]');back?.click();await until(()=>q('[data-pane=list]'));await sleep(800);return true").await;
    js(app, "G_before", STATE).await;
    let from = at(app, "run_card", "(()=>{const b=[...document.querySelectorAll('[data-pane=list] [data-pane-drag]')].find(e=>/Run B/.test(e.textContent));if(!b)return null;const [x,y,w,h]=rect(b);return [x+60,y+h/2]})()").await;
    let to = at(app, "list_edge", &in_pane("list", 0.5, 0.92)).await;
    drag_shot("6-run-card", from, to).await;
    js(app, "G_run_card", STATE).await;
}
