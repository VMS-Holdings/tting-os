//! 가짜 tting 과 알림 주고받기: 처음 로그인 · 이어 읽기 · 로그아웃 · 다른 사람 · 끊긴 로그인 · 보내기 · 읽음.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_os_accounts::oauth::TokenBundle;
use tting_os_accounts::store::{Owner, save_bundle};
use tting_os_app::notices;
use tting_os_server_kit::{NoticeLevel, Rpc};
use tting_os_testkit::{TestCtx, serve};
use tting_os_tting::testing::{NextPoll, tick};

#[derive(Default)]
struct Server {
    /// 오래된 것부터. 커서는 읽은 수다.
    items: Mutex<Vec<Value>>,
    status: Mutex<Option<u16>>,
    /// 받지 않는 토큰
    refused: Mutex<Vec<&'static str>>,
    refreshes: Mutex<usize>,
    reads: Mutex<Vec<HashMap<String, String>>>,
    sent: Mutex<Vec<Value>>,
    read: Mutex<Vec<String>>,
}

type S = State<Arc<Server>>;

fn refused(s: &Server, h: &HeaderMap) -> Option<Response> {
    let token = h["authorization"].to_str().unwrap();
    let token = token.strip_prefix("Bearer ").unwrap();
    assert!(["at-1", "at-2"].contains(&token), "{token}");
    if s.refused.lock().unwrap().contains(&token) {
        return Some(StatusCode::UNAUTHORIZED.into_response());
    }
    let status = (*s.status.lock().unwrap())?;
    Some(StatusCode::from_u16(status).unwrap().into_response())
}

async fn list(State(s): S, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    s.reads.lock().unwrap().push(q.clone());
    if let Some(r) = refused(&s, &h) {
        return r;
    }
    let all = s.items.lock().unwrap();
    let limit: usize = q["limit"].parse().unwrap();
    let from = q.get("after").map_or(all.len(), |a| a.parse().unwrap());
    let to = (from + limit).min(all.len());
    let next = (to < all.len()).then(|| to.to_string());
    Json(json!({"items": all[from..to], "nextCursor": next, "latestCursor": all.len().to_string()}))
        .into_response()
}

async fn send(State(s): S, h: HeaderMap, Json(b): Json<Value>) -> Response {
    s.sent.lock().unwrap().push(b);
    refused(&s, &h).unwrap_or_else(|| Json(json!({"notificationId": null})).into_response())
}

async fn read(State(s): S, h: HeaderMap, Path(id): Path<String>) -> Response {
    s.read.lock().unwrap().push(id.clone());
    refused(&s, &h)
        .unwrap_or_else(|| Json(json!({"notificationId": id, "count": 0})).into_response())
}

async fn token(State(s): S) -> Json<Value> {
    *s.refreshes.lock().unwrap() += 1;
    Json(json!({"access_token": "at-2", "refresh_token": "rt-2", "expires_in": 3600}))
}

impl Server {
    async fn start() -> (Arc<Self>, String) {
        let s = Arc::new(Self::default());
        let base = serve(
            Router::new()
                .route("/v1/os/notifications", get(list).post(send))
                .route("/v1/os/notifications/{id}/read", post(read))
                .route("/token", post(token))
                .with_state(s.clone()),
        )
        .await;
        (s, base)
    }

    fn add(&self, n: usize, quiet: bool) {
        let mut items = self.items.lock().unwrap();
        for _ in 0..n {
            let i = items.len() + 1;
            items.push(json!({
                "id": format!("0190a000-0000-7000-8000-{i:012}"), "type": "WORKFLOW_COMPLETED",
                "title": format!("알림 {i}"), "body": "끝났어요", "quiet": quiet,
                "createdAt": "2026-12-18T01:02:03.000Z",
            }));
        }
    }

    fn afters(&self) -> Vec<Option<String>> {
        let reads = self.reads.lock().unwrap();
        reads.iter().map(|q| q.get("after").cloned()).collect()
    }
}

fn config(base: &str, user: &str, extra: &str) -> String {
    format!(
        "language: ko\naccounts:\n  tting: {{ source: tting, identity: {{ id: \"w-1:{user}\", label: \"\" }} }}\ntting: {{ api_url: \"{base}\", mcp_url: \"{base}/mcp\" }}\n{extra}"
    )
}

async fn rig(base: &str, extra: &str) -> (TestCtx, Rpc) {
    let t = TestCtx::sqlite(&config(base, "u-1", extra)).await;
    notices::install(&t.ctx);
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
    save_bundle(t.ctx.secrets.as_ref(), &Owner::account("tting"), &b)
        .await
        .unwrap();
    let rpc = notices::rpc(t.ctx.clone());
    (t, rpc)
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

async fn bell(rpc: &Rpc, total: usize) -> Value {
    until("the bell", async || {
        let v = rpc.call("notices.list", json!({"limit": 200})).await;
        v.ok()
            .filter(|v| v["items"].as_array().unwrap().len() == total)
    })
    .await
}

async fn poll(t: &TestCtx) {
    tick(&t.ctx, &NextPoll::default()).await.unwrap();
}

#[tokio::test]
async fn reads_on_from_where_it_stopped() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    s.add(3, false);
    poll(&t).await;
    assert_eq!(s.afters(), [None], "처음에는 지금 자리만 받는다");
    assert!(file.exists());

    let mut bus = t.ctx.events.subscribe();
    s.add(60, false);
    poll(&t).await;
    let v = bell(&rpc, 60).await;
    let after = |n: usize| Some(n.to_string());
    assert_eq!(s.afters()[1..], [after(3), after(53)]);
    let first = &v["items"][59];
    assert_eq!(first["id"], "tting:0190a000-0000-7000-8000-000000000004");
    assert_eq!(
        (&first["kind"], &first["read"]),
        (&json!("tting"), &json!(false))
    );
    assert_eq!(first["key"], "server.notice.tting_message");
    assert_eq!(
        first["vars"],
        json!({"title": "알림 4", "body": "끝났어요"})
    );
    assert_eq!(
        first["route"],
        json!({"url": "https://app.tting.ai/notifications"})
    );
    assert_eq!(first["at"], "2026-12-18T01:02:03Z");
    let mut shown = 0;
    while let Ok(e) = bus.try_recv() {
        shown += usize::from(e.kind == "notice" && e.data["os"] == true);
    }
    assert_eq!(shown, 5, "밀린 알림은 마지막 몇 개만 OS 알림으로 띄운다");

    s.add(1, true);
    poll(&t).await;
    bell(&rpc, 61).await;
    let quiet = until("a quiet notice", async || {
        bus.try_recv().ok().filter(|e| e.kind == "notice")
    })
    .await;
    assert_eq!(
        (&quiet.data["app"], &quiet.data["os"]),
        (&json!(true), &json!(false))
    );

    let next = NextPoll::default();
    tick(&t.ctx, &next).await.unwrap();
    let reads = s.afters().len();
    tick(&t.ctx, &next).await.unwrap();
    assert_eq!(
        s.afters().len(),
        reads,
        "5분이 지나기 전에는 다시 읽지 않는다"
    );
}

#[tokio::test]
async fn another_person_starts_over_and_signing_out_forgets() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    poll(&t).await;
    s.add(2, false);
    std::fs::write(t.paths().config_file(), config(&base, "u-2", "")).unwrap();
    t.ctx.reload_config().unwrap();
    poll(&t).await;
    assert_eq!(s.afters(), [None, None]);
    s.add(1, false);
    poll(&t).await;
    bell(&rpc, 1).await;

    tting_os_tting::rpc(t.ctx.clone())
        .call("tting.sign_out", json!({}))
        .await
        .unwrap();
    assert!(!file.exists());
    let reads = s.afters().len();
    poll(&t).await;
    assert_eq!(s.afters().len(), reads, "로그인하지 않았으면 묻지 않는다");
}

#[tokio::test]
async fn an_unavailable_server_is_not_a_lost_sign_in_and_keeps_the_place() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    poll(&t).await;
    s.add(1, false);
    for status in [404, 403, 429] {
        *s.status.lock().unwrap() = Some(status);
        poll(&t).await;
    }
    *s.status.lock().unwrap() = Some(503);
    assert!(tick(&t.ctx, &NextPoll::default()).await.is_err());
    *s.status.lock().unwrap() = None;
    poll(&t).await;
    bell(&rpc, 1).await;
    assert_eq!(*s.refreshes.lock().unwrap(), 0);
}

#[tokio::test]
async fn a_refused_token_is_renewed_once_before_asking_to_sign_in_again() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let tting = tting_os_tting::rpc(t.ctx.clone());
    let state = async || tting.call("tting.status", json!({})).await.unwrap()["state"].clone();
    poll(&t).await;
    s.add(1, false);
    s.refused.lock().unwrap().push("at-1");
    poll(&t).await;
    bell(&rpc, 1).await;
    assert_eq!(
        (state().await, *s.refreshes.lock().unwrap()),
        (json!("signed_in"), 1)
    );

    s.refused.lock().unwrap().push("at-2");
    poll(&t).await;
    assert_eq!(
        (state().await, *s.refreshes.lock().unwrap()),
        (json!("needs_reauth"), 2)
    );
    let v = bell(&rpc, 2).await;
    let asked = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "account");
    assert_eq!(
        asked.unwrap()["route"],
        json!({"screen": "settings", "tab": "account"})
    );
    let reads = s.afters().len();
    poll(&t).await;
    assert_eq!(s.afters().len(), reads);
    assert!(
        t.paths().data_dir().join("tting-notices.json").exists(),
        "다시 로그인하면 이어 읽는다"
    );
}

#[tokio::test]
async fn sends_the_kinds_turned_on_without_the_words() {
    let (s, base) = Server::start().await;
    let (t, _rpc) = rig(&base, "").await;
    tting_os_tting::spawn_loops(t.ctx.clone());
    let ev = &t.ctx.events;
    let vars = || json!({"title": "광고비 정산"});
    ev.notice(NoticeLevel::Ok, "server.notice.job_done", vars(), None);
    ev.notice(NoticeLevel::Ok, "server.notice.run_result", vars(), None);
    let sent = until("a notice sent", async || {
        s.sent.lock().unwrap().first().cloned()
    })
    .await;
    assert_eq!(sent["kind"], "RESULT");
    assert_eq!(sent["noticeId"].as_str().unwrap().len(), 26);
    assert_eq!(sent.as_object().unwrap().len(), 2, "{sent}");
    assert_eq!(s.sent.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn sends_the_words_only_when_allowed_and_scrubbed() {
    let (s, base) = Server::start().await;
    let cfg =
        "notifications:\n  work: { app: false, os: false, tting: true }\n  tting_text: true\n";
    let (t, _rpc) = rig(&base, cfg).await;
    tting_os_tting::spawn_loops(t.ctx.clone());
    let token = format!("ghp_{}", "a".repeat(36));
    let title = format!("{token} {}", "가".repeat(400));
    t.ctx.events.notice(
        NoticeLevel::Ok,
        "server.notice.job_done",
        json!({"title": title}),
        None,
    );
    let sent = until("a notice sent", async || {
        s.sent.lock().unwrap().first().cloned()
    })
    .await;
    let text = sent["text"].as_str().unwrap();
    assert_eq!(sent["kind"], "WORK");
    assert!(
        text.starts_with("예약 프롬프트") && !text.contains(&token),
        "{text}"
    );
    assert_eq!(text.chars().count(), 300);
}

#[tokio::test]
async fn opening_a_notice_reads_it_in_tting() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    poll(&t).await;
    tting_os_tting::spawn_loops(t.ctx.clone());
    s.add(2, false);
    poll(&t).await;
    let v = bell(&rpc, 2).await;
    t.ctx
        .events
        .notice(NoticeLevel::Ok, "server.notice.job_done", json!({}), None);
    bell(&rpc, 3).await;
    let opened = v["items"][0]["id"].as_str().unwrap();
    rpc.call("notices.read", json!({"id": opened}))
        .await
        .unwrap();
    let read = |n: usize| {
        let s = s.clone();
        async move {
            until("read in tting", async || {
                let r = s.read.lock().unwrap().clone();
                (r.len() == n).then_some(r)
            })
            .await
        }
    };
    assert_eq!(format!("tting:{}", read(1).await[0]), opened);
    rpc.call("notices.read", json!({})).await.unwrap();
    read(2).await;
    assert!(
        s.sent.lock().unwrap().is_empty(),
        "받은 알림은 되보내지 않는다"
    );
}
