//! 가짜 tting 과 알림 주고받기: 처음 로그인 · 이어 읽기 · 같은 밀리초 · 로그아웃 · 다른 사람 · 끊긴 로그인 · 보내기 · 읽음.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat};
use serde_json::{Value, json};
use tting_os_accounts::oauth::TokenBundle;
use tting_os_accounts::store::{Owner, save_bundle};
use tting_os_app::notices;
use tting_os_server_kit::{NoticeLevel, Rpc};
use tting_os_testkit::{TestCtx, serve};
use tting_os_tting::testing::{NextPoll, tick};

/// 2026-12-18T01:02:03.000Z
const EPOCH_MS: i64 = 1_797_555_723_000;

#[derive(Default)]
struct Server {
    /// 생긴 차례대로. 목록은 새것부터 주고, 커서는 앞에서부터 센 수다.
    items: Mutex<Vec<Value>>,
    /// 마지막 알림이 생긴 시각 (`EPOCH_MS` 부터 밀리초)
    clock: Mutex<i64>,
    status: Mutex<Option<u16>>,
    /// 둘째 쪽부터만 이 상태로 답한다.
    later_pages: Mutex<Option<u16>>,
    /// 보내기 · 읽음에 `mcp:write` 가 없는 로그인이라고 답한다.
    no_write_scope: Mutex<bool>,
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

fn writes_refused(s: &Server, h: &HeaderMap) -> Option<Response> {
    if *s.no_write_scope.lock().unwrap() {
        let body = json!({"code": "OAUTH_SCOPE_FORBIDDEN", "message": "mcp:write scope required"});
        return Some((StatusCode::FORBIDDEN, Json(body)).into_response());
    }
    refused(s, h)
}

async fn list(State(s): S, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    s.reads.lock().unwrap().push(q.clone());
    let known = q.keys().all(|k| ["limit", "cursor"].contains(&k.as_str()));
    assert!(known, "{q:?}");
    if let Some(r) = refused(&s, &h) {
        return r;
    }
    if q.contains_key("cursor")
        && let Some(status) = *s.later_pages.lock().unwrap()
    {
        return StatusCode::from_u16(status).unwrap().into_response();
    }
    let mut all = s.items.lock().unwrap().clone();
    let key = |n: &Value| {
        (
            n["createdAt"].as_str().unwrap().to_string(),
            n["id"].as_str().unwrap().to_string(),
        )
    };
    all.sort_by_key(|n| std::cmp::Reverse(key(n)));
    let limit: usize = q["limit"].parse().unwrap();
    assert_eq!(limit, 50);
    let from = q.get("cursor").map_or(0, |c| c.parse().unwrap());
    let to = (from + limit).min(all.len());
    let next = (to < all.len()).then(|| to.to_string());
    let cutoff = "2026-12-18T00:00:00.000Z";
    Json(json!({"items": all[from..to], "nextCursor": next, "readCutoff": cutoff})).into_response()
}

async fn send(State(s): S, h: HeaderMap, Json(b): Json<Value>) -> Response {
    s.sent.lock().unwrap().push(b);
    writes_refused(&s, &h).unwrap_or_else(|| Json(json!({"notificationId": null})).into_response())
}

async fn read(State(s): S, h: HeaderMap, Path(id): Path<String>) -> Response {
    s.read.lock().unwrap().push(id.clone());
    writes_refused(&s, &h)
        .unwrap_or_else(|| Json(json!({"notificationId": id, "count": 1})).into_response())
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
                .route("/v1/notifications", get(list).post(send))
                .route("/v1/notifications/{id}/read", post(read))
                .route("/token", post(token))
                .with_state(s.clone()),
        )
        .await;
        (s, base)
    }

    /// 1초 간격으로 `n` 개.
    fn add(&self, n: usize) {
        self.add_with(n, 1000, json!({}));
    }

    /// 앞의 알림에서 `step` 밀리초씩 띄워 `n` 개. `extra` 의 칸으로 덮어쓴다.
    fn add_with(&self, n: usize, step: i64, extra: Value) {
        let mut items = self.items.lock().unwrap();
        let mut clock = self.clock.lock().unwrap();
        for _ in 0..n {
            *clock += step;
            let at = DateTime::from_timestamp_millis(EPOCH_MS + *clock).unwrap();
            let i = items.len() + 1;
            let mut item = json!({
                "id": format!("0190a000-0000-7000-8000-{i:012}"), "type": "WORKFLOW_COMPLETED",
                "title": format!("알림 {i}"), "body": "끝났어요", "referenceType": "WORKFLOW_RUN",
                "referenceId": format!("r-{i}"), "workspaceId": "w-1", "workflowId": "wf-1",
                "agentId": null, "bundleId": null, "target": null, "readAt": null,
                "pushSuppressed": false,
                "createdAt": at.to_rfc3339_opts(SecondsFormat::Millis, true),
            });
            for (k, v) in extra.as_object().unwrap() {
                item[k] = v.clone();
            }
            items.push(item);
        }
    }

    /// 읽을 때마다 넘긴 `cursor`.
    fn cursors(&self) -> Vec<Option<String>> {
        let reads = self.reads.lock().unwrap();
        reads.iter().map(|q| q.get("cursor").cloned()).collect()
    }
}

fn id(i: usize) -> String {
    format!("tting:0190a000-0000-7000-8000-{i:012}")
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

/// 버스에 나간 알림 (알림 종의 id, OS 알림으로 띄웠나).
fn drain(
    bus: &mut tokio::sync::broadcast::Receiver<tting_os_server_kit::ServerEvent>,
) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    while let Ok(e) = bus.try_recv() {
        if e.kind == "notice" {
            out.push((
                e.data["id"].as_str().unwrap().to_string(),
                e.data["os"] == true,
            ));
        }
    }
    out
}

fn marker(t: &TestCtx) -> Value {
    let file = t.paths().data_dir().join("tting-notices.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    v["marker"].clone()
}

#[tokio::test]
async fn reads_on_from_where_it_stopped() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let mut bus = t.ctx.events.subscribe();
    s.add(3);
    poll(&t).await;
    assert_eq!(
        s.cursors(),
        [None],
        "처음에는 한 쪽만 읽어 지금 자리를 적는다"
    );
    assert!(
        drain(&mut bus).is_empty(),
        "처음 로그인한 컴퓨터에는 아무것도 띄우지 않는다"
    );
    assert_eq!(
        marker(&t),
        json!({"at": "2026-12-18T01:02:06Z", "ids": ["0190a000-0000-7000-8000-000000000003"]})
    );

    s.add(60);
    poll(&t).await;
    let v = bell(&rpc, 60).await;
    assert_eq!(
        s.cursors()[1..],
        [None, Some("50".into())],
        "적은 자리에 닿으면 더 읽지 않는다"
    );
    let shown = drain(&mut bus);
    let order: Vec<_> = shown.iter().map(|(id, _)| id.clone()).collect();
    assert_eq!(order, (4..=63).map(id).collect::<Vec<_>>(), "오래된 것부터");
    let popped: Vec<_> = shown
        .iter()
        .filter(|(_, os)| *os)
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(
        popped,
        (59..=63).map(id).collect::<Vec<_>>(),
        "밀린 알림은 마지막 몇 개만 OS 알림으로 띄운다"
    );
    let oldest = &v["items"][59];
    assert_eq!(oldest["id"], id(4));
    assert_eq!(
        (&oldest["kind"], &oldest["read"]),
        (&json!("tting"), &json!(false))
    );
    assert_eq!(oldest["key"], "server.notice.tting_message");
    assert_eq!(
        oldest["vars"],
        json!({"title": "알림 4", "body": "끝났어요"})
    );
    assert_eq!(
        oldest["route"],
        json!({"url": "https://app.tting.ai/notifications"})
    );
    assert_eq!(oldest["at"], "2026-12-18T01:02:07Z");
    assert_eq!(
        marker(&t)["ids"],
        json!(["0190a000-0000-7000-8000-000000000063"])
    );

    s.add_with(1, 1000, json!({"pushSuppressed": true}));
    s.add_with(1, 1000, json!({"readAt": "2026-12-18T02:00:00.000Z"}));
    poll(&t).await;
    bell(&rpc, 62).await;
    assert_eq!(
        drain(&mut bus),
        [(id(64), false), (id(65), false)],
        "막힌 푸시 · 이미 읽은 것은 알림 종에만"
    );

    let next = NextPoll::default();
    tick(&t.ctx, &next).await.unwrap();
    let reads = s.cursors().len();
    tick(&t.ctx, &next).await.unwrap();
    assert_eq!(
        s.cursors().len(),
        reads,
        "5분이 지나기 전에는 다시 읽지 않는다"
    );
}

#[tokio::test]
async fn notices_of_one_millisecond_are_neither_lost_nor_repeated() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    s.add(1);
    s.add_with(1, 0, json!({}));
    poll(&t).await;
    assert_eq!(
        marker(&t)["ids"],
        json!([
            "0190a000-0000-7000-8000-000000000002",
            "0190a000-0000-7000-8000-000000000001"
        ])
    );

    s.add_with(2, 0, json!({}));
    poll(&t).await;
    let v = bell(&rpc, 2).await;
    let got: Vec<_> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].clone())
        .collect();
    assert_eq!(got, [json!(id(4)), json!(id(3))]);
    assert_eq!(
        marker(&t)["ids"].as_array().unwrap().len(),
        4,
        "같은 밀리초의 본 것을 모두 적는다"
    );

    let before = std::fs::metadata(&file).unwrap().modified().unwrap();
    let reads = s.cursors().len();
    poll(&t).await;
    assert_eq!(s.cursors().len(), reads + 1);
    bell(&rpc, 2).await;
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        before,
        "새것이 없으면 파일을 다시 쓰지 않는다"
    );

    s.add_with(1, 1, json!({}));
    s.add(60);
    let reads = s.cursors().len();
    poll(&t).await;
    bell(&rpc, 63).await;
    s.add(1);
    poll(&t).await;
    bell(&rpc, 64).await;
    assert_eq!(
        s.cursors()[reads..],
        [None, Some("50".into()), None],
        "자리가 첫 쪽에 있으면 다음 쪽을 읽지 않는다"
    );
}

#[tokio::test]
async fn an_empty_first_page_makes_everything_after_it_new() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let mut bus = t.ctx.events.subscribe();
    poll(&t).await;
    assert_eq!(marker(&t), Value::Null);
    s.add(7);
    poll(&t).await;
    bell(&rpc, 7).await;
    let shown = drain(&mut bus);
    assert_eq!(shown.len(), 7);
    assert_eq!(shown.iter().filter(|(_, os)| *os).count(), 5);
    assert_eq!(
        marker(&t)["ids"],
        json!(["0190a000-0000-7000-8000-000000000007"])
    );
}

#[tokio::test]
async fn an_old_cursor_file_counts_as_none() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    std::fs::create_dir_all(t.paths().data_dir()).unwrap();
    let old = json!({"api_url": base, "account": "w-1:u-1", "after": "0"});
    std::fs::write(&file, old.to_string()).unwrap();
    s.add(3);
    poll(&t).await;
    assert_eq!(s.cursors(), [None]);
    assert_eq!(
        marker(&t)["ids"],
        json!(["0190a000-0000-7000-8000-000000000003"])
    );
    s.add(1);
    poll(&t).await;
    let v = bell(&rpc, 1).await;
    assert_eq!(v["items"][0]["id"], id(4));
}

#[tokio::test]
async fn a_failed_page_shows_nothing_and_reads_again_from_the_same_place() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    poll(&t).await;
    s.add(60);
    for status in [503, 429] {
        *s.later_pages.lock().unwrap() = Some(status);
        let _ = tick(&t.ctx, &NextPoll::default()).await;
        bell(&rpc, 0).await;
        assert_eq!(marker(&t), json!(null), "{status}");
    }
    *s.later_pages.lock().unwrap() = None;
    poll(&t).await;
    bell(&rpc, 60).await;
    assert_eq!(
        marker(&t)["ids"],
        json!(["0190a000-0000-7000-8000-000000000060"])
    );
}

#[tokio::test]
async fn another_person_starts_over_and_signing_out_forgets() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    poll(&t).await;
    s.add(2);
    std::fs::write(t.paths().config_file(), config(&base, "u-2", "")).unwrap();
    t.ctx.reload_config().unwrap();
    poll(&t).await;
    assert_eq!(s.cursors(), [None, None]);
    s.add(1);
    poll(&t).await;
    bell(&rpc, 1).await;

    tting_os_tting::rpc(t.ctx.clone())
        .call("tting.sign_out", json!({}))
        .await
        .unwrap();
    assert!(!file.exists());
    let reads = s.cursors().len();
    poll(&t).await;
    assert_eq!(s.cursors().len(), reads, "로그인하지 않았으면 묻지 않는다");
}

#[tokio::test]
async fn an_unavailable_server_is_not_a_lost_sign_in_and_keeps_the_place() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let file = t.paths().data_dir().join("tting-notices.json");
    for status in [404, 403, 429] {
        *s.status.lock().unwrap() = Some(status);
        poll(&t).await;
    }
    assert!(!file.exists(), "답하지 않은 서버로 첫 자리를 적지 않는다");
    *s.status.lock().unwrap() = None;
    poll(&t).await;
    s.add(1);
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
    s.add(1);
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
    let reads = s.cursors().len();
    poll(&t).await;
    assert_eq!(s.cursors().len(), reads);
    assert!(
        t.paths().data_dir().join("tting-notices.json").exists(),
        "다시 로그인하면 이어 읽는다"
    );
}

#[tokio::test]
async fn a_login_without_the_write_scope_is_asked_to_sign_in_again() {
    let (s, base) = Server::start().await;
    let (t, rpc) = rig(&base, "").await;
    let tting = tting_os_tting::rpc(t.ctx.clone());
    tting_os_tting::spawn_loops(t.ctx.clone());
    *s.no_write_scope.lock().unwrap() = true;
    let vars = json!({"title": "광고비 정산"});
    t.ctx
        .events
        .notice(NoticeLevel::Ok, "server.notice.run_result", vars, None);
    let state = until("asked to sign in again", async || {
        let v = tting.call("tting.status", json!({})).await.unwrap();
        (v["state"] == "needs_reauth").then_some(v)
    })
    .await;
    assert_eq!(state["signed_in"], false);
    assert_eq!(s.sent.lock().unwrap().len(), 1, "다시 보내지 않는다");
    assert_eq!(
        *s.refreshes.lock().unwrap(),
        0,
        "갱신해도 스코프는 늘지 않는다"
    );
    let v = bell(&rpc, 2).await;
    let asked = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["kind"] == "account");
    assert!(asked, "{v}");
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
    s.add(2);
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
