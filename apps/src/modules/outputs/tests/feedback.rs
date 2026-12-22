//! 피드백 도구 — 가짜 GitHub(토큰 없음) · 가짜 tting.ai 로 찾아보기 · 보내기 · 실제 이름 바꾸기 · 같은 제목 한 번 · 서버 거절.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_testkit::TestCtx;

const SKILLS: [&str; 2] = [
    "app-sessions/app-mcp-tools-outputs",
    "app-sessions/app-mcp-tools-feedback",
];

#[derive(Clone, Default)]
struct Mock {
    log: Arc<Mutex<Vec<(String, Value)>>>,
    /// tting.ai 가 돌려줄 상태 코드. 0 이면 200.
    reply: Arc<Mutex<u16>>,
}

impl Mock {
    fn push(&self, what: &str, v: Value) {
        self.log.lock().unwrap().push((what.into(), v));
    }
    fn count(&self, what: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(w, _)| w == what)
            .count()
    }
    fn last(&self, what: &str) -> Value {
        let log = self.log.lock().unwrap();
        log.iter().rev().find(|(w, _)| w == what).unwrap().1.clone()
    }
}

fn issue(number: i64, title: &str, state: &str, reason: Value, closed: Value) -> Value {
    json!({"number": number, "title": title, "state": state, "state_reason": reason,
           "closed_at": closed, "body": "본문",
           "html_url": format!("https://github.com/VMS-Holdings/tting-task-manager/issues/{number}")})
}

async fn search(
    State(m): State<Mock>,
    h: HeaderMap,
    Query(q): Query<Vec<(String, String)>>,
) -> Json<Value> {
    let q = q
        .iter()
        .find(|(k, _)| k == "q")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    m.push(
        "search",
        json!({"q": q, "auth": h.contains_key("authorization")}),
    );
    if !q.contains(" OR ") {
        return Json(json!({"items": []}));
    }
    Json(json!({"items": [
        issue(187, "로그인 대기에 취소가 없다", "open", Value::Null, Value::Null),
        issue(178, "플러그인 탭이 두 군데", "closed", json!("not_planned"), json!("2026-12-20T06:51:22Z")),
        {"number": 200, "title": "fix: 진단 띠", "state": "closed", "body": "",
         "html_url": "https://github.com/VMS-Holdings/tting-task-manager/pull/200",
         "pull_request": {"merged_at": "2026-12-18T19:20:00Z"}},
    ]}))
}

async fn timeline(State(m): State<Mock>, Path(n): Path<i64>) -> Json<Value> {
    m.push("timeline", json!(n));
    let pr = |num: i64, body: &str| {
        json!({"event": "cross-referenced", "source": {"issue": {
        "number": num, "state": "open", "body": body, "pull_request": {"merged_at": null},
        "html_url": format!("https://github.com/VMS-Holdings/tting-task-manager/pull/{num}"),
        "repository": {"full_name": "VMS-Holdings/tting-task-manager"}}}})
    };
    Json(json!([
        pr(223, "#187 을 언급만 한다"),
        pr(220, "Closes #187")
    ]))
}

async fn releases() -> Json<Value> {
    Json(
        json!([{"tag_name": "app-v0.1.67", "published_at": "2026-12-18T20:00:14Z", "draft": false}]),
    )
}

async fn feedback(State(m): State<Mock>, Json(b): Json<Value>) -> (StatusCode, Json<Value>) {
    m.push("feedback", b);
    match *m.reply.lock().unwrap() {
        0 => (StatusCode::OK, Json(json!({"accepted": true}))),
        s => (
            StatusCode::from_u16(s).unwrap(),
            Json(json!({"code": "X", "message": "no"})),
        ),
    }
}

async fn serve() -> (String, Mock) {
    let m = Mock::default();
    let app = Router::new()
        .route("/search/issues", get(search))
        .route(
            "/repos/VMS-Holdings/tting-task-manager/releases",
            get(releases),
        )
        .route(
            "/repos/VMS-Holdings/tting-task-manager/issues/{n}/timeline",
            get(timeline),
        )
        .route("/v1/task-manager/feedback", post(feedback))
        .with_state(m.clone());
    (tting_task_manager_testkit::serve(app).await, m)
}

async fn call(
    reg: &ToolRegistry,
    name: &str,
    args: Value,
) -> tting_task_manager_base::AppResult<Value> {
    reg.call(name, args, ToolCtx::default())
        .await
        .map(|o| json!({"summary": o.summary, "result": o.result}))
}

fn report(title: &str) -> Value {
    json!({"title": title, "kind": "bug", "body": "설정 → 서비스에서 20초 넘게 기다렸다."})
}

/// 모든 단계가 같은 가짜 서버 주소(환경 변수)를 쓰므로 한 시험 안에서 차례로 본다.
#[tokio::test]
async fn feedback_tools() {
    let (base, m) = serve().await;
    // SAFETY: 이 시험 파일 안에서만 쓰는 환경 변수.
    unsafe { std::env::set_var("TTING_TASK_MANAGER_GITHUB_API_URL", &base) };
    let t = TestCtx::sqlite(&format!(
        "tting:\n  api_url: {base}/\nworkspaces:\n  - name: brightmart\n    projects:\n      - name: ads-console\npeople:\n  - handle: mina\n    name: 박미나\n"
    ))
    .await;
    let mut reg = ToolRegistry::new("tting-task-manager", &SKILLS);
    tting_task_manager_outputs::feedback_tools(&t.ctx, &mut reg).unwrap();

    // 찾아보기: 토큰 없이, 한정어를 빼고, 모든 낱말 · 아무 낱말 둘 다.
    let out = call(
        &reg,
        "feedback_lookup",
        json!({"query": "로그인 취소 repo:someone/private"}),
    )
    .await
    .unwrap();
    let qs: Vec<Value> = m
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|(w, _)| w == "search")
        .map(|(_, v)| v.clone())
        .collect();
    let mut q: Vec<&str> = qs.iter().map(|v| v["q"].as_str().unwrap()).collect();
    q.sort();
    assert_eq!(
        q,
        [
            "repo:VMS-Holdings/tting-task-manager 로그인 OR 취소",
            "repo:VMS-Holdings/tting-task-manager 로그인 취소"
        ]
    );
    assert!(qs.iter().all(|v| v["auth"] == false));
    let hits = &out["result"]["matches"];
    assert_eq!(hits[0]["status"], "in_progress");
    assert_eq!(
        hits[0]["pr"]["number"], 220,
        "언급만 한 PR 223 이 아니라 닫는 PR"
    );
    assert_eq!(hits[1]["status"], "not_planned");
    assert_eq!(hits[2]["status"], "released");
    assert_eq!(hits[2]["released_in"], "app-v0.1.67");
    assert_eq!(m.count("timeline"), 1, "열린 이슈만 타임라인을 읽는다");
    assert!(
        out["summary"]
            .as_str()
            .unwrap()
            .contains("#187 in_progress")
    );

    // 보내기: tting.ai 로, 비밀은 가리고 앱 정보를 싣는다. 가짜 비밀은 레포 비밀 검사에 걸리지 않게 조립한다.
    let leak = format!("{}: hunter22secret 가 보였다", "password");
    let out = call(
        &reg,
        "feedback_report",
        json!({
            "title": "서비스 상태가 오래 「확인하는 중」에 머문다", "kind": "bug",
            "body": leak, "related": [173], "issue": 173,
        }),
    )
    .await
    .unwrap();
    assert!(
        out["summary"]
            .as_str()
            .unwrap()
            .starts_with("sent to the tting-task-manager team")
    );
    let sent = m.last("feedback");
    assert!(!sent["body"].as_str().unwrap().contains("hunter22secret"));
    assert_eq!(sent["issue"], 173);
    assert!(
        sent.get("related").is_none(),
        "issue 와 같은 번호는 related 에서 뺀다"
    );
    assert_eq!(sent["app"]["os"], std::env::consts::OS);
    assert!(sent["app"]["version"].is_string());

    // 같은 것은 다시 보내지 않는다.
    let again = call(
        &reg,
        "feedback_report",
        json!({
            "title": "x", "kind": "bug", "body": leak, "issue": 173,
        }),
    )
    .await
    .unwrap();
    assert!(again["summary"].as_str().unwrap().contains("already sent"));
    assert_eq!(m.count("feedback"), 1);

    // 서버가 못 받으면 실패로 남기고, 다음에 같은 제목으로 다시 보낼 수 있다.
    *m.reply.lock().unwrap() = 503;
    let err = call(&reg, "feedback_report", report("문제 0"))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("could not deliver"));
    *m.reply.lock().unwrap() = 429;
    let err = call(&reg, "feedback_report", report("문제 0"))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("daily limit"));
    *m.reply.lock().unwrap() = 0;
    call(&reg, "feedback_report", report("문제 0"))
        .await
        .unwrap();

    // 이 컴퓨터는 수를 세지 않는다: 하루 상한은 tting.ai 만 센다.
    for i in 1..8 {
        call(&reg, "feedback_report", report(&format!("문제 {i}")))
            .await
            .unwrap();
    }

    // 앱이 아는 실제 이름 · 메일 주소 · 홈 폴더는 바꿔서 보낸다.
    call(
        &reg,
        "feedback_report",
        json!({
            "title": "ads-console 할 일의 Run 이 멈춘다", "kind": "bug",
            "body": "박미나가 Brightmart 의 /Users/mina/ads-console/plan.md 를 kim@brightmart.io 에게 보내려 했다.",
        }),
    )
    .await
    .unwrap();
    let sent = m.last("feedback");
    assert_eq!(sent["title"], "project-1 할 일의 Run 이 멈춘다");
    assert_eq!(
        sent["body"],
        "person-1가 workspace-1 의 /Users/user/project-1/plan.md 를 person@company.example 에게 보내려 했다."
    );

    let rows = tting_task_manager_outputs::list(t.ctx.app_sqlite().unwrap(), None, 50)
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .filter(|r| r.target == "tting" && r.state == "sent")
            .count(),
        10
    );
}
