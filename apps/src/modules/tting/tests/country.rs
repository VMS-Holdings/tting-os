//! 로그인한 계정의 국가: 값은 하루 · 모르면 한 시간 기억하고, 서버가 거절해도 로그인을 끊지 않는다.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use serde_json::json;
use tting_task_manager_accounts::oauth::TokenBundle;
use tting_task_manager_accounts::store::{Owner, load_bundle, save_bundle};
use tting_task_manager_testkit::{TestCtx, serve};
use tting_task_manager_tting::CountryCache;
use tting_task_manager_tting::testing::country_at;

const HOUR: Duration = Duration::from_secs(60 * 60);
const KR: &str = r#"{"country":"KR"}"#;

struct Server {
    answer: Mutex<(u16, String)>,
    asked: Mutex<usize>,
}

async fn account(State(s): State<Arc<Server>>, h: HeaderMap) -> (StatusCode, String) {
    assert_eq!(h["authorization"], "Bearer at-1");
    *s.asked.lock().unwrap() += 1;
    let (status, body) = s.answer.lock().unwrap().clone();
    (StatusCode::from_u16(status).unwrap(), body)
}

impl Server {
    async fn start() -> (Arc<Self>, String) {
        let s = Arc::new(Self {
            answer: Mutex::new((200, KR.into())),
            asked: Mutex::new(0),
        });
        let router = Router::new()
            .route("/v1/task-manager/account", get(account))
            .with_state(s.clone());
        (s, serve(router).await)
    }

    fn answers(&self, status: u16, body: &str) {
        *self.answer.lock().unwrap() = (status, body.into());
    }

    fn asked(&self) -> usize {
        *self.asked.lock().unwrap()
    }
}

fn config(base: &str, user: &str) -> String {
    format!(
        "accounts:\n  tting: {{ source: tting, identity: {{ id: \"{user}\", label: \"\" }} }}\ntting: {{ api_url: \"{base}\", mcp_url: \"{base}/mcp\" }}\n"
    )
}

async fn signed_in(base: &str) -> TestCtx {
    let t = TestCtx::new(&config(base, "u-1"));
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
    t
}

#[tokio::test]
async fn a_known_country_is_kept_for_a_day_and_per_person() {
    let (s, base) = Server::start().await;
    let t = signed_in(&base).await;
    let cache = CountryCache::default();
    let start = SystemTime::now();
    let at = async |hours: u32| country_at(&cache, &t.ctx, start + HOUR * hours).await;

    assert_eq!(at(0).await.as_deref(), Some("KR"));
    s.answers(200, r#"{"country":"JP"}"#);
    assert_eq!(at(23).await.as_deref(), Some("KR"));
    assert_eq!(s.asked(), 1);
    assert_eq!(at(24).await.as_deref(), Some("JP"));
    assert_eq!(s.asked(), 2);

    s.answers(200, KR);
    t.paths().ensure().unwrap();
    std::fs::write(t.paths().config_file(), config(&base, "u-2")).unwrap();
    t.ctx.reload_config().unwrap();
    assert_eq!(
        at(24).await.as_deref(),
        Some("KR"),
        "다른 사람의 국가를 주지 않는다"
    );
    assert_eq!(s.asked(), 3);

    tting_task_manager_tting::rpc(t.ctx.clone())
        .call("tting.sign_out", json!({}))
        .await
        .unwrap();
    assert_eq!(at(24).await, None);
    assert_eq!(s.asked(), 3, "로그인하지 않았으면 묻지 않는다");
}

#[tokio::test]
async fn an_unknown_country_is_asked_again_in_an_hour_and_the_sign_in_stays() {
    let (s, base) = Server::start().await;
    let t = signed_in(&base).await;
    let start = SystemTime::now();
    for (status, body) in [
        (200, r#"{"country":null}"#),
        (200, r#"{"country":"Ana Kim"}"#),
        (200, "<html>"),
        (401, r#"{"code":"UNAUTHORIZED"}"#),
        (403, r#"{"code":"OAUTH_SCOPE_FORBIDDEN"}"#),
        (404, ""),
        (503, ""),
    ] {
        let cache = CountryCache::default();
        let before = s.asked();
        s.answers(status, body);
        assert_eq!(
            country_at(&cache, &t.ctx, start).await,
            None,
            "{status} {body}"
        );
        s.answers(200, KR);
        let soon = start + HOUR - Duration::from_secs(1);
        assert_eq!(country_at(&cache, &t.ctx, soon).await, None);
        assert_eq!(s.asked(), before + 1, "한 번만 묻는다: {status}");
        let later = country_at(&cache, &t.ctx, start + HOUR).await;
        assert_eq!(later.as_deref(), Some("KR"));
        let b = load_bundle(t.ctx.secrets.as_ref(), &Owner::account("tting")).await;
        assert!(!b.unwrap().unwrap().needs_reauth, "{status}");
    }
}

#[tokio::test]
async fn an_unreachable_server_is_not_an_error() {
    let t = signed_in("http://127.0.0.1:1").await;
    assert_eq!(CountryCache::default().get(&t.ctx).await, None);
}
