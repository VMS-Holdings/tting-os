//! 가짜 tting(HTTP + WebSocket)과 리모트: 꺼져 있으면 연결 없음 · 켜고 끄기 · 명령과 답 · 허용 목록 · 지켜보는 방 · 자르기 · 다시 붙기 · 쓸 수 없는 서버.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tting_task_manager_accounts::oauth::TokenBundle;
use tting_task_manager_accounts::store::{Owner, save_bundle};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_remote::testing::{Timing, run};
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::{TestCtx, serve};

const FRAME_MAX: usize = 24 * 1024;

#[derive(Default)]
struct Server {
    base: Mutex<String>,
    /// 연결 표를 청한 시각
    tickets: Mutex<Vec<Instant>>,
    /// 연결 표 대신 줄 답 (상태, 본문)
    ticket_answer: Mutex<Option<(u16, Value)>>,
    refuse_sockets: Mutex<bool>,
    /// pong 을 보내지 않는다
    mute: Mutex<bool>,
    /// 붙은 연결마다 쓴 연결 표
    used: Mutex<Vec<String>>,
    open: Mutex<usize>,
    frames: Mutex<Vec<Value>>,
    replies: Mutex<Vec<(String, Value)>>,
    /// 지금 연결로 보낼 것. `None` 이면 끊는다
    down: Mutex<Option<UnboundedSender<Option<String>>>>,
}

type S = State<Arc<Server>>;

async fn ticket(State(s): S, h: HeaderMap) -> Response {
    assert_eq!(h["authorization"], "Bearer at-1");
    let n = {
        let mut asked = s.tickets.lock().unwrap();
        asked.push(Instant::now());
        asked.len()
    };
    if let Some((status, body)) = s.ticket_answer.lock().unwrap().clone() {
        return (StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
    }
    let url = s.base.lock().unwrap().replace("http://", "ws://") + "/ws";
    let body = json!({"url": url, "ticket": format!("tk-{n}"), "expiresInSeconds": 60, "pingSeconds": 240});
    (StatusCode::CREATED, Json(body)).into_response()
}

async fn socket(
    State(s): S,
    Query(q): Query<HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    if *s.refuse_sockets.lock().unwrap() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    s.used.lock().unwrap().push(q["ticket"].clone());
    ws.on_upgrade(move |sock| serve_socket(s, sock))
}

async fn serve_socket(s: Arc<Server>, mut sock: WebSocket) {
    let (tx, mut rx) = unbounded_channel();
    *s.down.lock().unwrap() = Some(tx);
    *s.open.lock().unwrap() += 1;
    loop {
        tokio::select! {
            m = sock.recv() => {
                let Some(Ok(Message::Text(text))) = m else { break };
                assert!(text.len() <= FRAME_MAX, "{}", text.len());
                let v: Value = serde_json::from_str(&text).unwrap();
                let pong = v["t"] == "ping" && !*s.mute.lock().unwrap();
                s.frames.lock().unwrap().push(v);
                if pong && sock.send(Message::Text(r#"{"t":"pong"}"#.into())).await.is_err() {
                    break;
                }
            }
            d = rx.recv() => {
                let Some(Some(text)) = d else { break };
                if sock.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        }
    }
    *s.open.lock().unwrap() -= 1;
}

async fn reply(
    State(s): S,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> StatusCode {
    assert_eq!(h["authorization"], "Bearer at-1");
    s.replies.lock().unwrap().push((id, b));
    StatusCode::NO_CONTENT
}

impl Server {
    async fn start() -> Arc<Self> {
        let s = Arc::new(Self::default());
        let router = Router::new()
            .route("/v1/remote/tickets", post(ticket))
            .route("/v1/remote/replies/{id}", post(reply))
            .route("/ws", get(socket))
            .with_state(s.clone());
        *s.base.lock().unwrap() = serve(router).await;
        s
    }

    fn base(&self) -> String {
        self.base.lock().unwrap().clone()
    }

    fn asked(&self) -> usize {
        self.tickets.lock().unwrap().len()
    }

    fn sockets(&self) -> usize {
        self.used.lock().unwrap().len()
    }

    fn open(&self) -> usize {
        *self.open.lock().unwrap()
    }

    fn send(&self, frame: Value) {
        let down = self.down.lock().unwrap();
        down.as_ref()
            .unwrap()
            .send(Some(frame.to_string()))
            .unwrap();
    }

    fn drop_socket(&self) {
        let down = self.down.lock().unwrap();
        down.as_ref().unwrap().send(None).unwrap();
    }

    /// 올라온 `ev` 가운데 그 종류만.
    fn events(&self, kind: &str) -> Vec<Value> {
        let frames = self.frames.lock().unwrap();
        let of = |f: &&Value| f["t"] == "ev" && f["type"] == kind;
        frames.iter().filter(of).cloned().collect()
    }

    fn pings(&self) -> usize {
        let frames = self.frames.lock().unwrap();
        frames.iter().filter(|f| f["t"] == "ping").count()
    }
}

fn quick() -> Timing {
    Timing {
        ping: Duration::from_secs(60),
        pong: Duration::from_secs(60),
        backoff_min: Duration::from_millis(40),
        backoff_max: Duration::from_millis(160),
        stable: Duration::from_secs(60),
        unavailable: Duration::from_millis(1500),
        recheck: Duration::from_millis(50),
        connect: Duration::from_secs(5),
        text_flush: Duration::from_millis(20),
    }
}

struct Rig {
    t: TestCtx,
    server: Arc<Server>,
    status: Rpc,
    settings: Rpc,
    calls: Calls,
}

type Calls = Arc<Mutex<Vec<(String, Value)>>>;

/// 앱 RPC 자리에 세우는 것: 받은 인자를 적고 정해 둔 답을 준다.
fn stub(calls: &Calls) -> Rpc {
    let mut r = Rpc::new();
    let mut answer = |name: &'static str, result: fn() -> AppResult<Value>| {
        r.handle(calls, name, move |calls: Calls, args: Value| async move {
            calls.lock().unwrap().push((name.to_string(), args));
            result()
        });
    };
    answer("chat.send", || Ok(json!({"ok": true})));
    answer("settings.get", || Ok(json!({"raw": "secret"})));
    answer("chat.room", || {
        let e = AppError::not_found("RPC nope");
        Err(e.keyed("server.error.unknown_method", "method", "nope"))
    });
    answer("chat.messages", || {
        let at = "2026-12-18T01:02:03Z";
        Ok(json!({"items": [
            {"session_id": "S1", "seq": 1, "role": "assistant", "text": "가".repeat(4000), "meta": {}, "at": at},
            {"session_id": "S1", "seq": 2, "role": "user", "text": "짧은 글", "meta": {}, "at": at},
        ]}))
    });
    answer("runs.list", || {
        Ok(json!({"items": ["x".repeat(1024 * 1024)]}))
    });
    r
}

async fn rig(extra: &str, signed_in: bool) -> Rig {
    let server = Server::start().await;
    let base = server.base();
    let yml = format!(
        "language: en\naccounts:\n  tting: {{ source: tting, identity: {{ id: \"w-1:u-1\", label: \"\" }} }}\ntting: {{ api_url: \"{base}\", mcp_url: \"{base}/mcp\" }}\n{extra}"
    );
    let t = TestCtx::sqlite(&yml).await;
    // `settings.set` 은 파일을 고쳐 다시 읽는다. 파일이 없으면 주소가 기본값(실제 서버)으로 돌아간다.
    let file = t.ctx.paths.config_file();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, yml).unwrap();
    let rig = Rig {
        status: tting_task_manager_remote::rpc(t.ctx.clone()),
        settings: tting_task_manager_settings::rpc(t.ctx.clone()),
        calls: Arc::default(),
        server,
        t,
    };
    if signed_in {
        rig.sign_in().await;
    }
    rig
}

const ON: &str = "remote: { enabled: true }\n";

impl Rig {
    async fn sign_in(&self) {
        let base = self.server.base();
        let b = TokenBundle {
            access_token: "at-1".into(),
            refresh_token: Some("rt-1".into()),
            token_endpoint: format!("{base}/token"),
            expires_at: Some("2099-01-01T00:00:00Z".into()),
            resource: format!("{base}/mcp"),
            provider: "tting".into(),
            method: "cimd".into(),
            ..Default::default()
        };
        let secrets = self.t.ctx.secrets.as_ref();
        save_bundle(secrets, &Owner::account("tting"), &b)
            .await
            .unwrap();
        self.t.ctx.events.changed("accounts");
    }

    fn start(&self, timing: Timing) {
        self.start_with(stub(&self.calls), timing);
    }

    fn start_with(&self, rpc: Rpc, timing: Timing) {
        tokio::spawn(run(self.t.ctx.clone(), Arc::new(rpc), timing));
    }

    async fn state(&self) -> String {
        let s = self.status.call("remote.status", json!({})).await.unwrap();
        assert_eq!(s["enabled"], s["state"] != "off");
        s["state"].as_str().unwrap().to_string()
    }

    async fn until_state(&self, want: &str) {
        until(want, async || (self.state().await == want).then_some(())).await;
    }

    async fn online(&self, sockets: usize) {
        until("the socket", async || {
            (self.server.sockets() == sockets && self.server.open() == 1).then_some(())
        })
        .await;
        self.until_state("online").await;
    }

    async fn switch(&self, on: bool) {
        let set = json!({"path": "remote.enabled", "value": on});
        self.settings.call("settings.set", set).await.unwrap();
        assert_eq!(self.t.ctx.config().tting.api_url, self.server.base());
    }

    /// 폰이 보낸 명령 하나의 답.
    async fn command(&self, n: usize, method: &str, params: Value) -> Value {
        let id = format!("0190a000-0000-7000-8000-{n:012}");
        let from = json!({"name": "iPhone"});
        self.server
            .send(json!({"t": "cmd", "id": id, "method": method, "params": params, "from": from}));
        until(method, async || {
            let replies = self.server.replies.lock().unwrap();
            replies
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, b)| b.clone())
        })
        .await
    }

    fn emit(&self, kind: &str, session: &str, rest: Value) {
        let mut data = json!({"type": kind, "sessionId": session});
        let more = rest.as_object().unwrap().clone();
        data.as_object_mut().unwrap().extend(more);
        self.t.ctx.events.emit("chat", data);
    }

    /// 그 종류의 `ev` 가운데 `pick` 이 고른 첫 프레임.
    async fn event(&self, kind: &str, pick: impl Fn(&Value) -> bool) -> Value {
        until(kind, async || {
            self.server.events(kind).into_iter().find(&pick)
        })
        .await
    }
}

async fn until<T>(what: &str, mut f: impl AsyncFnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(v) = f().await {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{what} never happened");
}

async fn pause(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test]
async fn nothing_is_opened_while_off_and_the_switch_connects_and_disconnects_at_once() {
    let r = rig("", true).await;
    r.start(Timing {
        recheck: Duration::from_secs(60),
        ..quick()
    });
    pause(300).await;
    assert_eq!((r.server.asked(), r.server.sockets()), (0, 0));
    assert_eq!(r.state().await, "off");

    r.switch(true).await;
    r.online(1).await;
    assert_eq!(*r.server.used.lock().unwrap(), ["tk-1"]);

    r.switch(false).await;
    until("the hang-up", async || (r.server.open() == 0).then_some(())).await;
    assert_eq!(r.state().await, "off");
    pause(300).await;
    assert_eq!(r.server.asked(), 1, "꺼진 뒤에는 다시 붙지 않는다");
}

#[tokio::test]
async fn without_a_tting_sign_in_it_waits_for_one() {
    let r = rig(ON, false).await;
    r.start(quick());
    r.until_state("login_required").await;
    pause(200).await;
    assert_eq!(r.server.asked(), 0);
    r.sign_in().await;
    r.online(1).await;
}

#[tokio::test]
async fn a_command_runs_the_app_rpc_and_its_answer_goes_back() {
    let r = rig(ON, true).await;
    r.start(quick());
    r.online(1).await;

    let sent = json!({"session": "S1", "text": "이어서 해 줘", "_via": {"plugin": "x"}});
    let ok = r.command(1, "chat.send", sent).await;
    assert_eq!(ok, json!({"ok": true, "result": {"ok": true}}));
    let got = r.calls.lock().unwrap()[0].clone();
    let asked = json!({"session": "S1", "text": "이어서 해 줘", "_via": {"remote": true}});
    assert_eq!(got, ("chat.send".to_string(), asked));

    let no = r.command(2, "settings.get", json!({})).await;
    assert_eq!(no["ok"], false);
    assert_eq!(no["error"]["code"], "method_not_allowed");
    assert_eq!(r.calls.lock().unwrap().len(), 1, "목록 밖은 부르지 않는다");

    let failed = r.command(3, "chat.room", json!({"session": "S9"})).await;
    assert_eq!(failed["error"]["code"], "not_found");
    assert!(
        failed["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nope")
    );

    let hello = r.command(4, "remote.hello", Value::Null).await;
    let h = &hello["result"];
    assert_eq!(h["app_version"], tting_task_manager_base::VERSION);
    assert_eq!(h["methods"].as_array().unwrap().len(), 18);
    assert!(
        h["methods"]
            .as_array()
            .unwrap()
            .contains(&json!("chat.approve"))
    );
    assert!(h.get("name").is_some());
}

#[tokio::test]
async fn answers_are_cut_to_the_limits() {
    let r = rig(ON, true).await;
    r.start(quick());
    r.online(1).await;

    let page = r
        .command(1, "chat.messages", json!({"session": "S1", "limit": 200}))
        .await;
    let asked = r.calls.lock().unwrap()[0].1.clone();
    assert_eq!(asked, json!({"session": "S1", "limit": 50}));
    let items = page["result"]["items"].as_array().unwrap();
    assert!(items[0]["text"].as_str().unwrap().len() <= 8 * 1024);
    assert_eq!(items[0]["truncated"], true);
    assert_eq!(items[1]["text"], "짧은 글");
    assert!(items[1].get("truncated").is_none());

    let big = r.command(2, "runs.list", json!({})).await;
    assert_eq!(big["ok"], false);
    assert_eq!(big["error"]["code"], "response_too_large");
}

#[tokio::test]
async fn a_task_made_from_the_phone_is_recorded_as_remote() {
    let r = rig(ON, true).await;
    r.start_with(tting_task_manager_app::rpc(r.t.ctx.clone()), quick());
    r.online(1).await;
    let made = r
        .command(1, "app.capture", json!({"title": "폰에서 만든 할 일"}))
        .await;
    let item = made["result"]["ref"].as_str().unwrap().to_string();
    let app = tting_task_manager_app::rpc(r.t.ctx.clone());
    let detail = app.call("app.item", json!({"ref": item})).await.unwrap();
    assert_eq!(detail["activity"][0]["action"], "create");
    assert_eq!(detail["activity"][0]["actor"], "remote");
    r.event("changed", |e| e["data"] == json!({"scope": "tasks"}))
        .await;
}

#[tokio::test]
async fn details_go_up_only_for_a_watched_room_and_big_frames_are_cut() {
    let r = rig(ON, true).await;
    r.start(quick());
    r.online(1).await;

    r.emit("text", "S1", json!({"text": "안 보는 방"}));
    let ask =
        json!({"requestId": "q1", "tool": "Bash", "input": {"command": "ls"}, "description": null});
    r.emit("approval", "S1", ask.clone());
    let up = r.event("approval", |_| true).await;
    assert_eq!(up["session"], "S1");
    assert_eq!(up["data"], ask);
    assert!(chrono::DateTime::parse_from_rfc3339(up["at"].as_str().unwrap()).is_ok());
    assert!(r.server.events("text").is_empty());

    let watching = r.command(1, "remote.watch", json!({"session": "S1"})).await;
    let two_minutes = json!({"ok": true, "seconds": 120});
    assert_eq!(watching, json!({"ok": true, "result": two_minutes}));
    r.emit("text", "S1", json!({"text": "보는 "}));
    r.emit("text", "S1", json!({"text": "방"}));
    r.emit("text", "S2", json!({"text": "다른 방"}));
    let input = json!({"command": "x".repeat(40_000)});
    let tool = json!({"id": "t1", "name": "Bash", "input": input, "parent": null});
    r.emit("tool", "S1", tool);
    let result = json!({"id": "t1", "isError": false, "parent": null});
    r.emit("tool_result", "S1", result);
    let done = json!({"text": "끝".repeat(20_000), "costUsd": 0.1, "isError": false, "subtype": null, "continues": false});
    r.emit("done", "S1", done);

    let done = r.event("done", |_| true).await;
    assert_eq!(done["data"]["truncated"], true);
    assert!(done["data"]["text"].as_str().unwrap().len() <= 8 * 1024);
    let text = r.server.events("text");
    assert!(text.iter().all(|e| e["session"] == "S1"), "{text:?}");
    let said = |e: &Value| e["data"]["text"].as_str().unwrap().to_string();
    assert_eq!(text.iter().map(said).collect::<String>(), "보는 방");
    let tool = r.server.events("tool");
    assert_eq!(tool[0]["data"]["truncated"], true);
    assert_eq!(tool[0]["data"]["name"], "Bash");
    assert_eq!(r.server.events("tool_result").len(), 1);

    let read = json!({"read": ["n1"]});
    r.t.ctx.events.changed_with("notices", read);
    let changed = r
        .event("changed", |e| e["data"]["scope"] == "notices")
        .await;
    assert_eq!(changed["data"], json!({"scope": "notices"}));
    assert!(changed["session"].is_null());
}

#[tokio::test]
async fn a_dropped_link_comes_back_with_a_new_ticket_after_a_growing_pause() {
    let r = rig(ON, true).await;
    r.start(quick());
    r.online(1).await;

    *r.server.refuse_sockets.lock().unwrap() = true;
    let dropped = Instant::now();
    r.server.drop_socket();
    until("four more tries", async || {
        (r.server.asked() >= 5).then_some(())
    })
    .await;
    assert_eq!(r.state().await, "connecting");
    *r.server.refuse_sockets.lock().unwrap() = false;
    r.online(2).await;

    let asked = r.server.tickets.lock().unwrap().clone();
    let ms = Duration::from_millis;
    assert!(asked[1] - dropped >= ms(40), "{asked:?}");
    assert!(asked[2] - asked[1] >= ms(80), "{asked:?}");
    assert!(asked[3] - asked[2] >= ms(160), "{asked:?}");
    let used = r.server.used.lock().unwrap().clone();
    assert_eq!(used[0], "tk-1");
    assert_eq!(
        used[1],
        format!("tk-{}", asked.len()),
        "붙을 때마다 새 연결 표"
    );
}

#[tokio::test]
async fn it_pings_and_a_silent_server_is_dialed_again() {
    let r = rig(ON, true).await;
    r.start(Timing {
        ping: Duration::from_millis(40),
        pong: Duration::from_millis(1500),
        ..quick()
    });
    r.online(1).await;
    until("pings", async || (r.server.pings() >= 3).then_some(())).await;
    assert_eq!(
        (r.server.sockets(), r.server.open()),
        (1, 1),
        "pong 이 오면 그대로 붙어 있다"
    );

    *r.server.mute.lock().unwrap() = true;
    until("a second socket", async || {
        (r.server.sockets() >= 2).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_server_without_remote_is_shown_as_unavailable_and_asked_again_later() {
    for (status, body) in [
        (503, json!({"code": "REMOTE_UNAVAILABLE"})),
        (404, json!({})),
    ] {
        let r = rig(ON, true).await;
        *r.server.ticket_answer.lock().unwrap() = Some((status, body));
        r.start(quick());
        r.until_state("unavailable").await;
        pause(300).await;
        assert_eq!(
            r.server.asked(),
            1,
            "{status}: 서버가 쓸 수 없다고 하면 바로 다시 묻지 않는다"
        );
        *r.server.ticket_answer.lock().unwrap() = None;
        r.online(1).await;
        assert_eq!(r.server.asked(), 2);
    }
}

#[tokio::test]
async fn a_refused_sign_in_asks_to_sign_in_again() {
    let r = rig(ON, true).await;
    *r.server.ticket_answer.lock().unwrap() = Some((403, json!({"code": "FORBIDDEN"})));
    r.start(quick());
    r.until_state("login_required").await;
    assert_eq!(r.server.sockets(), 0);
}

#[tokio::test]
async fn status_follows_the_switch_and_the_sign_in_without_a_link() {
    let r = rig("", false).await;
    assert_eq!(r.state().await, "off");
    r.switch(true).await;
    assert_eq!(r.state().await, "login_required");
    r.sign_in().await;
    assert_eq!(r.state().await, "connecting");
    assert_eq!(r.server.asked(), 0);
}
