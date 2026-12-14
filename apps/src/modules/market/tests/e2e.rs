//! 로컬 가짜 tting(공개 마켓 REST · OAuth 인가 서버 · 공개 MCP)으로 끝에서 끝까지:
//! 로그인 → 홈 · 검색 · 상세 → 클라우드 실행 → Artifact 저장 → 오프라인 · 언어 변경 → 로그아웃 (03 §8 1 · 6 · 7).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_os_config::Paths;
use tting_os_db::Db;
use tting_os_market::{Market, rpc_for};
use tting_os_runtime::Ctx;

const LISTINGS: &str = include_str!("../../tting/tests/fixtures/listings.json");
const FEATURED: &str = include_str!("../../tting/tests/fixtures/featured.json");
const CATEGORIES: &str = include_str!("../../tting/tests/fixtures/categories.json");
const DETAIL: &str = include_str!("../../tting/tests/fixtures/detail-workflow.json");
const WF_SKU: &str = "0190a000-0000-7000-8000-000000000001";
const ACCESS: &str = "at-e2e-0f3c9a71";

#[derive(Default)]
struct Tting {
    base: Mutex<String>,
    rest_hits: AtomicUsize,
    langs: Mutex<Vec<String>>,
    polls: AtomicUsize,
    runs: AtomicUsize,
}

type S = State<Arc<Tting>>;

fn j(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn seen(t: &Tting, h: &HeaderMap) {
    t.rest_hits.fetch_add(1, Ordering::SeqCst);
    let l = h
        .get("accept-language")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    t.langs.lock().unwrap().push(l.to_string());
}

async fn featured(State(t): S, h: HeaderMap) -> Json<Value> {
    seen(&t, &h);
    Json(j(FEATURED))
}
async fn listings(State(t): S, h: HeaderMap) -> Json<Value> {
    seen(&t, &h);
    Json(j(LISTINGS))
}
async fn categories(State(t): S, h: HeaderMap) -> Json<Value> {
    seen(&t, &h);
    Json(j(CATEGORIES))
}
async fn detail(State(t): S, h: HeaderMap, Path(id): Path<String>) -> Response {
    seen(&t, &h);
    if id != WF_SKU {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "SKU_NOT_FOUND", "message": "no"})),
        )
            .into_response();
    }
    Json(j(DETAIL)).into_response()
}

async fn prm(State(t): S) -> Json<Value> {
    let b = t.base.lock().unwrap().clone();
    Json(
        json!({"resource": format!("{b}/mcp"), "authorization_servers": [b], "scopes_supported": ["mcp:read", "mcp:write", "mcp:run"]}),
    )
}
async fn as_meta(State(t): S) -> Json<Value> {
    let b = t.base.lock().unwrap().clone();
    Json(json!({
        "issuer": b, "authorization_endpoint": format!("{b}/oauth/authorize"),
        "token_endpoint": format!("{b}/oauth/token"), "registration_endpoint": format!("{b}/oauth/register"),
        "revocation_endpoint": format!("{b}/oauth/revoke"), "client_id_metadata_document_supported": true,
        "code_challenge_methods_supported": ["S256"], "scopes_supported": ["mcp:read", "mcp:write", "mcp:run", "offline_access"],
    }))
}
async fn register(Json(v): Json<Value>) -> (StatusCode, Json<Value>) {
    assert_eq!(v["token_endpoint_auth_method"], "none");
    (
        StatusCode::CREATED,
        Json(json!({"client_id": "dcr-client-1"})),
    )
}
async fn token(Form(f): Form<HashMap<String, String>>) -> Json<Value> {
    assert_eq!(f["grant_type"], "authorization_code");
    assert_eq!(f["client_id"], "dcr-client-1");
    assert!(f["resource"].ends_with("/mcp"));
    Json(
        json!({"access_token": ACCESS, "refresh_token": "rt-e2e", "expires_in": 3600, "token_type": "Bearer"}),
    )
}
async fn revoke() -> StatusCode {
    StatusCode::OK
}

fn text(v: Value) -> Value {
    json!({"content": [{"type": "text", "text": v.to_string()}]})
}

async fn mcp(State(t): S, h: HeaderMap, Json(m): Json<Value>) -> Response {
    let bearer = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if bearer != format!("Bearer {ACCESS}") {
        let b = t.base.lock().unwrap().clone();
        let mut r = StatusCode::UNAUTHORIZED.into_response();
        // API Gateway 는 이 헤더를 바꿔 싣는다. 탐색은 well-known 으로 이어 가야 한다.
        r.headers_mut().insert(
            "x-amzn-remapped-www-authenticate",
            format!("Bearer resource_metadata=\"{b}/.well-known/oauth-protected-resource/mcp\"")
                .parse()
                .unwrap(),
        );
        return r;
    }
    let id = m.get("id").cloned().unwrap_or(Value::Null);
    let result = match m["method"].as_str().unwrap_or("") {
        "initialize" => json!({"protocolVersion": "2025-06-18", "capabilities": {}}),
        "tools/list" => {
            json!({"tools": [{"name": "whoami"}, {"name": "list_workflows"}, {"name": "run_workflow"}, {"name": "get_workflow_run"}]})
        }
        "tools/call" => match m["params"]["name"].as_str().unwrap_or("") {
            "whoami" => text(json!({"userId": "u-1", "workspaceId": "w-1"})),
            "list_workflows" => text(
                json!([{"workflowId": "wf-1", "key": "weekly", "name": "Weekly Release Briefing", "lifecycleState": "ACTIVE"}]),
            ),
            "run_workflow" => {
                t.runs.fetch_add(1, Ordering::SeqCst);
                assert_eq!(m["params"]["arguments"]["workflowId"], "wf-1");
                text(json!({"historyId": "hist-1", "workflowId": "wf-1", "runState": "RUNNING"}))
            }
            "get_workflow_run" => {
                let n = t.polls.fetch_add(1, Ordering::SeqCst);
                let state = if n == 0 { "RUNNING" } else { "SUCCEEDED" };
                text(json!({
                    "historyId": "hist-1", "runState": state, "points": 120,
                    "artifacts": [{"storageFileId": "f-1", "name": "brief.pdf", "contentType": "application/pdf"}],
                    "result": {"taskKey": "t3", "name": "Write", "body": {"available": true, "value": "# This week\n\n- Show A"}},
                }))
            }
            other => panic!("tool {other}"),
        },
        _ => return StatusCode::ACCEPTED.into_response(),
    };
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

async fn serve(router: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    format!("http://{addr}")
}

fn write_config(paths: &Paths, api: &str, app_port: u16) {
    std::fs::write(
        paths.config_file(),
        format!("language: en\ntting:\n  api_url: {api}\n  mcp_url: {api}/mcp\nports:\n  app: {app_port}\n  memory: 1\n"),
    )
    .unwrap();
}

#[tokio::test]
async fn sign_in_browse_run_and_sign_out() {
    let Some(pool) = tting_os_db::testing_db(Db::App).await else {
        return;
    };
    let fake = Arc::new(Tting::default());
    let api = serve(
        Router::new()
            .route("/v1/marketplace/featured", get(featured))
            .route(
                "/v1/marketplace/publishers/official/listings",
                get(listings),
            )
            .route("/v1/marketplace/listings", get(listings))
            .route("/v1/marketplace/listings/{id}", get(detail))
            .route("/v1/marketplace/categories", get(categories))
            .route("/.well-known/oauth-protected-resource/mcp", get(prm))
            .route("/.well-known/oauth-authorization-server", get(as_meta))
            .route("/oauth/register", post(register))
            .route("/oauth/token", post(token))
            .route("/oauth/revoke", post(revoke))
            .route("/mcp", post(mcp))
            .with_state(fake.clone()),
    )
    .await;
    *fake.base.lock().unwrap() = api.clone();

    let home = tempfile::tempdir().unwrap();
    let paths = Paths::at(home.path(), home.path());
    let app = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let app_port = app.local_addr().unwrap().port();
    write_config(&paths, &api, app_port);
    let ctx = Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        Some(pool),
        None,
        None,
    );
    let callback_router = tting_os_accounts::router(ctx.clone());
    tokio::spawn(async move { axum::serve(app, callback_router).await.unwrap() });

    let tting = tting_os_tting::rpc(ctx.clone());
    let r = rpc_for(Market::live(ctx.clone()));

    // 1. 로그인 전: 목록 · 상세는 보이고 실행은 로그인을 요구한다.
    let h = r.call("market.home", json!({})).await.unwrap();
    assert_eq!(h["signed_in"], false);
    assert_eq!(h["offline"], false);
    let keys: Vec<_> = h["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].clone())
        .collect();
    assert_eq!(
        keys,
        [
            json!("featured"),
            json!("official"),
            json!("popular"),
            json!("recent")
        ]
    );
    let d = r
        .call("market.detail", json!({"sku_id": WF_SKU}))
        .await
        .unwrap();
    assert_eq!(d["cloud_runnable"], true);
    assert_eq!(d["run_kind"], "once");
    assert_eq!(d["requirements"][2]["key"], "req-2");
    let e = r
        .call("market.run", json!({"sku_id": WF_SKU, "confirm": true}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.tting_signed_out"));
    let e = r
        .call(
            "market.detail",
            json!({"sku_id": "0190a000-0000-7000-8000-0000000000ff"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.market_sku_not_found"));

    // 로그인: DCR → 브라우저 대신 콜백을 바로 부른다.
    let out = tting.call("tting.sign_in", json!({})).await.unwrap();
    assert_eq!(out["kind"], "browser");
    assert_eq!(out["method"], "dcr");
    let url = url::Url::parse(out["url"].as_str().unwrap()).unwrap();
    let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(q["scope"], "mcp:read mcp:run");
    assert_eq!(
        q["redirect_uri"],
        format!("http://127.0.0.1:{app_port}/oauth/callback")
    );
    let cb = reqwest::get(format!(
        "{}?code=code-1&state={}",
        q["redirect_uri"], q["state"]
    ))
    .await
    .unwrap();
    assert_eq!(cb.status(), 200);
    ctx.reload_config().unwrap();
    let st = tting.call("tting.status", json!({})).await.unwrap();
    assert_eq!(st["signed_in"], true, "{st}");
    assert_eq!(st["identity"], Value::Null, "{st}");

    // 검색은 질의마다 캐시한다.
    let s = r
        .call("market.search", json!({"q": "brief", "kind": "WORKFLOW"}))
        .await
        .unwrap();
    assert_eq!(s["items"].as_array().unwrap().len(), 2);
    let hits = fake.rest_hits.load(Ordering::SeqCst);
    r.call("market.search", json!({"q": "brief", "kind": "WORKFLOW"}))
        .await
        .unwrap();
    assert_eq!(
        fake.rest_hits.load(Ordering::SeqCst),
        hits,
        "두 번째는 캐시"
    );

    // 클라우드 실행: 승인 없이는 안 되고, 승인하면 tting 이 돌린 결과를 Artifact 로 남긴다.
    let e = r
        .call("market.run", json!({"sku_id": WF_SKU}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.market_run_needs_confirm"));
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    let started = r
        .call("market.run", json!({"sku_id": WF_SKU, "confirm": true}))
        .await
        .unwrap();
    assert_eq!(started["kind"], "started", "{started}");
    assert_eq!(started["run"]["tting_run_id"], "hist-1");
    assert_eq!(started["run"]["kind"], "once");
    let m = Market::live(ctx.clone());
    assert_eq!(tting_os_market::runs::poll_once(&m).await.unwrap(), 0);
    assert_eq!(tting_os_market::runs::poll_once(&m).await.unwrap(), 1);
    let runs = r.call("market.runs", json!({})).await.unwrap();
    let run = &runs["items"][0];
    assert_eq!(run["state"], "succeeded");
    assert_eq!(run["points"], 120);
    let refs: Vec<String> = serde_json::from_value(run["artifact_refs"].clone()).unwrap();
    assert_eq!(refs.len(), 2);
    let result = std::fs::read_to_string(home.path().join(&refs[0])).unwrap();
    assert!(result.starts_with("# This week"));
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(home.path().join(&refs[1])).unwrap())
            .unwrap();
    assert_eq!(meta["tting_artifacts"][0]["storageFileId"], "f-1");

    // 토큰은 키 저장소 밖(설정 · Artifact · 캐시) 어디에도 없다.
    for f in std::fs::read_dir(home.path()).unwrap().flatten() {
        if f.path().is_file() {
            assert!(
                !std::fs::read_to_string(f.path())
                    .unwrap_or_default()
                    .contains(ACCESS)
            );
        }
    }
    for f in refs {
        assert!(
            !std::fs::read_to_string(home.path().join(f))
                .unwrap()
                .contains(ACCESS)
        );
    }
    let cache: Vec<(String,)> = tting_os_db::sqlx::query_as("SELECT body::text FROM market_cache")
        .fetch_all(ctx.app().unwrap())
        .await
        .unwrap();
    assert!(cache.iter().all(|(b,)| !b.contains(ACCESS)));

    // 6. 오프라인: 지난 캐시로 뜨고 offline 띠.
    tting_os_db::sqlx::query("UPDATE market_cache SET expires_at = now() - interval '1 second'")
        .execute(ctx.app().unwrap())
        .await
        .unwrap();
    write_config(&paths, "http://127.0.0.1:9", app_port);
    ctx.reload_config().unwrap();
    let off = r.call("market.home", json!({})).await.unwrap();
    assert_eq!(off["offline"], true);
    assert_eq!(off["sections"].as_array().unwrap().len(), 4);
    write_config(&paths, &api, app_port);
    std::fs::write(
        paths.config_file(),
        std::fs::read_to_string(paths.config_file())
            .unwrap()
            .replace("language: en", "language: ko"),
    )
    .unwrap();
    ctx.reload_config().unwrap();

    // 7. 언어 변경: 새 언어로 다시 받는다.
    let before = fake.rest_hits.load(Ordering::SeqCst);
    let ko = r.call("market.home", json!({})).await.unwrap();
    assert_eq!(ko["offline"], false);
    assert!(fake.rest_hits.load(Ordering::SeqCst) > before);
    assert_eq!(fake.langs.lock().unwrap().last().unwrap(), "ko");

    tting.call("tting.sign_out", json!({})).await.unwrap();
    let st = tting.call("tting.status", json!({})).await.unwrap();
    assert_eq!(st["signed_in"], false);
}
