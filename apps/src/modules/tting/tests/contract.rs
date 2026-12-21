//! 계약 시험: 실제 tting 응답 모양(이름만 바꾼 녹화본)과 경로가 포트에 맞는가.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_tting::port::{
    CloudRunRequest, RunStart, RunState, SearchQuery, TtingMarket,
};
use tting_task_manager_tting::{LiveTting, paths};

const LISTINGS: &str = include_str!("fixtures/listings.json");
const FEATURED: &str = include_str!("fixtures/featured.json");
const CATEGORIES: &str = include_str!("fixtures/categories.json");
const DETAIL: &str = include_str!("fixtures/detail-workflow.json");
const WF_SKU: &str = "0190a000-0000-7000-8000-000000000001";

struct Fixed;

#[async_trait]
impl Tokens for Fixed {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        assert_eq!(account, "tting");
        assert_eq!(resource, Some("https://mcp.test/mcp"));
        Ok("tok".into())
    }
}

fn j(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn tool(v: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "result": {"content": [{"type": "text", "text": v.to_string()}]}})
}

fn adapter(http: FakeHttp) -> (LiveTting, Arc<FakeHttp>) {
    let http = Arc::new(http);
    (
        LiveTting {
            api_url: "https://api.test".into(),
            mcp_url: "https://mcp.test/mcp".into(),
            http: http.clone(),
            tokens: Arc::new(Fixed),
        },
        http,
    )
}

fn rest() -> FakeHttp {
    FakeHttp::default()
        .route("GET", "/v1/marketplace/featured", j(FEATURED))
        .route(
            "GET",
            "/v1/marketplace/publishers/official/listings",
            j(LISTINGS),
        )
        .route(
            "GET",
            &format!("/v1/marketplace/listings/{WF_SKU}"),
            j(DETAIL),
        )
        .route(
            "GET",
            "/v1/marketplace/listings/0190a000-0000-7000-8000-0000000000ff",
            json!({"__status": 404, "__body": "{\"code\":\"SKU_NOT_FOUND\"}"}),
        )
        .route("GET", "/v1/marketplace/listings", j(LISTINGS))
        .route("GET", "/v1/marketplace/categories", j(CATEGORIES))
}

#[tokio::test]
async fn check_tells_which_address_is_up() {
    let refused = |status: u16| json!({"__status": status, "__body": ""});
    let up = rest().route("GET", "https://mcp.test/mcp", refused(401));
    let [api, mcp] = adapter(up).0.check().await;
    assert_eq!((api.ok, api.status), (true, Some(200)));
    assert_eq!(api.url, "https://api.test");
    assert_eq!((mcp.ok, mcp.status), (true, Some(401)));

    let down = FakeHttp::default().route("GET", "/v1/marketplace/categories", refused(502));
    let [api, mcp] = adapter(down).0.check().await;
    assert_eq!((api.ok, api.status), (false, Some(502)));
    assert!(!mcp.ok);
}

#[tokio::test]
async fn home_search_detail() {
    let (t, http) = adapter(rest());
    let home = t.home("ja").await.unwrap();
    let keys: Vec<_> = home.sections.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["featured", "official", "popular", "recent"]);
    assert!(home.sections[1].items[0].publisher.official);
    assert_eq!(home.categories.len(), 3);
    let calls = http.calls.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|c| c.contains("listings?limit=12&sort=POPULAR"))
    );

    let page = t
        .search(
            &SearchQuery {
                q: Some("brief".into()),
                kind: Some("WORKFLOW".into()),
                ..Default::default()
            },
            "en",
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 2);
    assert!(page.next_cursor.is_some());
    assert_eq!(page.items[0].rest["taskCount"], 3);
    assert!(
        http.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.contains("listings?q=brief&kind=WORKFLOW"))
    );

    let d = t.sku(WF_SKU, "en").await.unwrap();
    assert_eq!(d.sku_kind, "WORKFLOW");
    assert_eq!(d.workflow_name.as_deref(), Some("Weekly Release Briefing"));
    assert!(d.cloud_runnable());
    let back = serde_json::to_value(&d).unwrap();
    assert_eq!(
        back["runEstimate"],
        j(DETAIL)["runEstimate"],
        "모르는 칸은 그대로 지나간다"
    );

    let e = t
        .sku("0190a000-0000-7000-8000-0000000000ff", "en")
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.market_sku_not_found"));
}

#[tokio::test]
async fn broken_shape_is_contract_error() {
    let http =
        FakeHttp::default().route("GET", "/v1/marketplace/listings/", json!({"skuId": WF_SKU}));
    let (t, _) = adapter(http);
    let e = t.sku(WF_SKU, "en").await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.tting_contract"));
}

fn mcp(workflows: Value) -> FakeHttp {
    FakeHttp::default()
        .route("POST", "notifications/initialized", json!(""))
        .route("POST", "\"initialize\"", json!({"jsonrpc": "2.0", "id": 0, "result": {}}))
        .route("POST", "list_workflows", tool(workflows))
        .route("POST", "run_workflow", tool(json!({"historyId": "h1", "workflowId": "w1", "runState": "RUNNING"})))
        .route(
            "POST",
            "get_workflow_run",
            tool(json!({"historyId": "h1", "runState": "SUCCEEDED", "points": 42, "artifacts": [{"storageFileId": "f1", "name": "brief.pdf"}], "result": {"taskKey": "t3", "body": {"available": true, "value": "# Briefing"}}})),
        )
}

#[tokio::test]
async fn cloud_run_through_mcp() {
    let req = CloudRunRequest {
        sku_id: WF_SKU.into(),
        workflow_name: "Weekly Release Briefing".into(),
        workflow_id: None,
    };
    let one = json!([{"workflowId": "w1", "name": "Weekly Release Briefing"}, {"workflowId": "w9", "name": "Other"}]);
    let (t, http) = adapter(mcp(one));
    let RunStart::Started(r) = t.run(&req).await.unwrap() else {
        panic!("not started")
    };
    assert_eq!(
        (r.run_id.as_str(), r.workflow_id.as_str(), r.state),
        ("h1", "w1", RunState::Running)
    );
    let calls = http.calls.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|c| c.contains(r#""workflowId":"w1""#) && c.contains("run_workflow"))
    );

    let s = t.run_status("w1", "h1").await.unwrap();
    assert_eq!(s.state, RunState::Succeeded);
    assert_eq!(s.points, Some(42));
    assert_eq!(s.result, Some(json!("# Briefing")));
    assert_eq!(s.artifacts.len(), 1);

    let (t, _) = adapter(mcp(
        json!([{"workflowId": "w1", "name": "Weekly Release Briefing"}, {"workflowId": "w2", "name": "Weekly Release Briefing"}]),
    ));
    assert!(matches!(t.run(&req).await.unwrap(), RunStart::Choose(c) if c.len() == 2));
    let (t, _) = adapter(mcp(json!([])));
    assert!(matches!(t.run(&req).await.unwrap(), RunStart::NotOwned));
}

/// tting 앱과 같은 알림 API 를 쓴다 (tting-task-manager 전용 경로 없음).
#[test]
fn notifications_use_the_app_api() {
    assert_eq!(paths::NOTIFICATIONS, "/v1/notifications");
    assert_eq!(
        paths::notification_read("0190a000-0000-7000-8000-000000000001"),
        "/v1/notifications/0190a000-0000-7000-8000-000000000001/read"
    );
}
