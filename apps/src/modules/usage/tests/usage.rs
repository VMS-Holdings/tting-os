//! 화면 RPC → 모으기 → 가짜 tting.ai 로 보내기.

use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_task_manager_server_kit::{Rpc, as_screen};
use tting_task_manager_testkit::{TestCtx, serve};
use tting_task_manager_usage::testing::flush;

#[derive(Clone, Default)]
struct Cloud {
    got: Arc<Mutex<Vec<Value>>>,
    answer: Arc<Mutex<Option<StatusCode>>>,
}

impl Cloud {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.got.lock().unwrap())
    }
}

async fn events(State(c): State<Cloud>, Json(body): Json<Value>) -> StatusCode {
    let status = c.answer.lock().unwrap().unwrap_or(StatusCode::OK);
    if status.is_success() {
        c.got.lock().unwrap().push(body);
    }
    status
}

struct App {
    t: TestCtx,
    rpc: Rpc,
    cloud: Cloud,
}

impl App {
    async fn new() -> Self {
        let cloud = Cloud::default();
        let router = Router::new()
            .route("/v1/task-manager/events", post(events))
            .with_state(cloud.clone());
        let yml = format!("tting: {{ api_url: \"{}\" }}\n", serve(router).await);
        let t = TestCtx::new(&yml);
        std::fs::create_dir_all(&t.ctx.paths.home).unwrap();
        std::fs::write(t.ctx.paths.config_file(), yml).unwrap();
        let mut rpc = Rpc::new();
        rpc.merge(tting_task_manager_settings::rpc(t.ctx.clone()))
            .merge(tting_task_manager_usage::rpc(t.ctx.clone()))
            .on("runs.start", |_| async { Ok(json!({})) })
            .on("chat.send", |_| async {
                Err(tting_task_manager_base::AppError::invalid("no room"))
            });
        rpc.set_observer(tting_task_manager_usage::observer(t.ctx.clone()));
        Self { t, rpc, cloud }
    }

    async fn screen(&self, method: &str, args: Value) -> Value {
        as_screen(self.rpc.call_observed(method, args, None)).await
    }

    async fn share(&self, on: bool) {
        let r = self
            .screen(
                "settings.set",
                json!({"path": "telemetry.usage", "value": on}),
            )
            .await;
        assert_eq!(r["ok"], true, "{r}");
    }

    fn id_file(&self) -> std::path::PathBuf {
        self.t.ctx.paths.data_dir().join("usage-id")
    }
}

fn names(batch: &Value) -> Vec<&str> {
    let events = batch["events"].as_array().unwrap();
    events.iter().map(|e| e["name"].as_str().unwrap()).collect()
}

const RUN: &str = "claude-opus-5-5-high";

#[tokio::test]
async fn nothing_leaves_before_the_choice_or_when_private() {
    let a = App::new().await;
    a.screen("usage.front", json!({"on": true})).await;
    a.screen("usage.view", json!({"path": "/today"})).await;
    a.screen("runs.start", json!({"model": RUN})).await;
    flush(&a.t.ctx).await;
    a.share(false).await;
    a.screen("runs.start", json!({"model": RUN})).await;
    flush(&a.t.ctx).await;
    assert!(a.cloud.take().is_empty());
    assert!(!a.id_file().exists());
}

#[tokio::test]
async fn sharing_sends_the_open_screen_and_what_people_do() {
    let a = App::new().await;
    a.screen("usage.front", json!({"on": true})).await;
    a.screen("usage.view", json!({"path": "/today"})).await;
    a.share(true).await;
    let run = json!({"task": "#T1001", "note": "비밀 메모", "model": RUN});
    a.screen("runs.start", run.clone()).await;
    a.screen("chat.send", json!({"text": "실패"})).await;
    a.rpc.call_observed("runs.start", run, None).await;
    a.screen("usage.track", json!({"name": "summon_assistant"}))
        .await;
    flush(&a.t.ctx).await;

    let got = a.cloud.take();
    assert_eq!(got.len(), 1);
    assert_eq!(
        names(&got[0]),
        ["share_usage", "page_view", "start_run", "summon_assistant"],
        "실패한 것과 화면이 아닌 데서 부른 것은 세지 않는다"
    );
    let e = &got[0]["events"];
    assert_eq!(e[1]["path"], "/today");
    assert_eq!(e[2]["model"], RUN);
    assert_eq!(got[0]["app"]["os"], std::env::consts::OS);
    let text = got[0].to_string();
    assert!(!text.contains("T1001") && !text.contains("비밀"), "{text}");
    assert_eq!(
        got[0]["clientId"],
        std::fs::read_to_string(a.id_file()).unwrap()
    );
}

#[tokio::test]
async fn turning_it_off_drops_what_waits_and_the_id() {
    let a = App::new().await;
    a.share(true).await;
    flush(&a.t.ctx).await;
    let first = a.cloud.take()[0]["clientId"].clone();
    a.screen("runs.start", json!({})).await;
    a.share(false).await;
    flush(&a.t.ctx).await;
    assert!(a.cloud.take().is_empty());
    assert!(!a.id_file().exists());
    a.share(true).await;
    flush(&a.t.ctx).await;
    let again = a.cloud.take();
    assert_eq!(names(&again[0]), ["share_usage"]);
    assert_ne!(again[0]["clientId"], first);
}

#[tokio::test]
async fn a_failed_send_waits_and_goes_again_and_a_refused_one_is_dropped() {
    let a = App::new().await;
    a.share(true).await;
    *a.cloud.answer.lock().unwrap() = Some(StatusCode::SERVICE_UNAVAILABLE);
    flush(&a.t.ctx).await;
    *a.cloud.answer.lock().unwrap() = None;
    // 보내는 동안 시계를 멈춰 두면 시계가 저절로 넘어가 요청이 시간 초과가 된다
    tokio::time::pause();
    flush(&a.t.ctx).await;
    assert!(a.cloud.take().is_empty(), "쉬는 동안은 보내지 않는다");
    tokio::time::advance(std::time::Duration::from_secs(61)).await;
    tokio::time::resume();
    flush(&a.t.ctx).await;
    assert_eq!(names(&a.cloud.take()[0]), ["share_usage"]);

    a.screen("runs.start", json!({})).await;
    *a.cloud.answer.lock().unwrap() = Some(StatusCode::BAD_REQUEST);
    flush(&a.t.ctx).await;
    *a.cloud.answer.lock().unwrap() = None;
    flush(&a.t.ctx).await;
    assert!(a.cloud.take().is_empty());
}

#[tokio::test]
async fn only_the_screen_reports_and_only_known_shapes() {
    let a = App::new().await;
    let bare = a
        .rpc
        .call_envelope("usage.view", json!({"path": "/today"}))
        .await;
    assert_eq!(bare["ok"], false);
    for (method, args) in [
        ("usage.view", json!({"path": "/rooms?task=T1001"})),
        ("usage.track", json!({"name": "anything"})),
    ] {
        assert_eq!(a.screen(method, args).await["ok"], false, "{method}");
    }
}
