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

const STATE: &str = "return {panes:[...document.querySelectorAll('[data-pane]')].filter(e=>!e.hidden&&e.getBoundingClientRect().width>0).map(e=>[e.dataset.pane,...rect(e)]),d:window.__d,drops:document.querySelectorAll('[data-testid=pane-drop]').length,hash:location.hash}";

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
    js(app, "open", "location.hash='#/chats?session=S3003';await until(()=>q('[data-pane=\"chat:S3003\"]'));await sleep(800);window.__d={};for(const k of ['dragstart','dragenter','dragover','drop','dragend','pointerdown','pointerup','mousedown'])document.addEventListener(k,()=>{window.__d[k]=(window.__d[k]||0)+1},true);return {ua:navigator.userAgent,href:location.href,inner:[innerWidth,innerHeight],fixture:!!q('[data-testid=fixture-badge]')||document.body.innerText.includes('Sample')}").await;
    js(app, "before", STATE).await;
    shot("0-open");

    // A. 목록의 대화 줄을 끌어 칸 아래 가장자리에 놓는다
    let from = at(app, "row", "(()=>{const b=[...document.querySelectorAll('[data-tour=rooms-list] [draggable=true]')].find(e=>/Neo4j index question/.test(e.textContent));if(!b)return null;const [x,y,w,h]=rect(b);return [x+40,y+h/2]})()").await;
    let to = at(app, "edge", "(()=>{const [x,y,w,h]=rect(q('[data-pane=\"chat:S3003\"]'));return [x+w*0.3,y+h*0.9]})()").await;
    mouse("drag", from, to).await;
    js(app, "A_list_to_edge", STATE).await;
    shot("1-list-to-edge");

    // 칸이 둘이 아니면 「나누기」 메뉴로 연다
    let two = js(app, "count", "return document.querySelectorAll('[data-pane^=\"chat:\"]').length").await;
    if two.as_i64().unwrap_or(0) < 2 {
        let b = at(app, "split_btn", "(()=>{const b=q('[data-pane=\"chat:S3003\"] [data-testid=pane-split]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+w/2,y+h/2]})()").await;
        mouse("click", b, b).await;
        let m = at(app, "split_item", "(()=>{const b=[...document.querySelectorAll('[role=menuitem]')].find(e=>/Neo4j index question/.test(e.textContent));if(!b)return null;const [x,y,w,h]=rect(b);return [x+w/2,y+h/2]})()").await;
        mouse("click", m, m).await;
        js(app, "after_menu", STATE).await;
    }

    // B. 칸 제목 줄을 끌어 다른 칸 가운데에 놓는다 (자리 바꾸기)
    let from = at(app, "head", "(()=>{const b=q('[data-pane=\"chat:S3006\"] [data-pane-head]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+60,y+h/2]})()").await;
    let to = at(app, "center", "(()=>{const [x,y,w,h]=rect(q('[data-pane=\"chat:S3003\"]'));return [x+w*0.35,y+h*0.5]})()").await;
    mouse("drag", from, to).await;
    js(app, "B_head_to_center", STATE).await;
    shot("2-head-to-center");

    // C. 경계를 끈다 (포인터 이벤트: 마우스가 먹는지 보는 대조군)
    let from = at(app, "sep", "(()=>{const b=q('[data-panes] [role=separator]');if(!b)return null;const [x,y,w,h]=rect(b);return [x+Math.min(w/2,200),y+Math.min(h/2,200)]})()").await;
    mouse("drag", from, (from.0 + 50.0, from.1 + 50.0)).await;
    js(app, "C_border", STATE).await;
    shot("3-border");
}
