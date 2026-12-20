//! 실제 tting 에 붙여 본다 (네트워크 · 로그인 없는 표면만). `cargo test -p tting-task-manager-tting --test real -- --ignored`

use std::sync::Arc;

use async_trait::async_trait;
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::LiveHttp;
use tting_task_manager_tting::LiveTting;
use tting_task_manager_tting::port::{SearchQuery, TtingMarket};

struct None_;

#[async_trait]
impl Tokens for None_ {
    async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
        Err(AppError::forbidden("not signed in"))
    }
}

#[tokio::test]
#[ignore = "network"]
async fn public_market_surface() {
    let t = LiveTting {
        api_url: "https://api.tting.ai".into(),
        mcp_url: "https://mcp.tting.ai/mcp".into(),
        http: Arc::new(LiveHttp::default()),
        tokens: Arc::new(None_),
    };
    let home = t.home("ko").await.unwrap();
    assert!(!home.sections.is_empty() && !home.categories.is_empty());
    let page = t
        .search(
            &SearchQuery {
                kind: Some("WORKFLOW".into()),
                limit: Some(5),
                ..Default::default()
            },
            "en",
        )
        .await
        .unwrap();
    for card in &page.items {
        let d = t.sku(&card.sku_id, "en").await.unwrap();
        assert_eq!(d.sku_kind, "WORKFLOW");
        assert!(d.workflow_name.is_some());
    }
    println!(
        "sections={:?} workflows={} first={:?}",
        home.sections
            .iter()
            .map(|s| (s.key.clone(), s.items.len()))
            .collect::<Vec<_>>(),
        page.items.len(),
        page.items.first().map(|c| (&c.name, &c.sale_mode))
    );
}

#[tokio::test]
#[ignore = "network"]
async fn oauth_discovery() {
    let http = LiveHttp::default();
    let a = tting_task_manager_accounts::discover::discover(&http, "https://mcp.tting.ai/mcp")
        .await
        .unwrap();
    assert_eq!(a.resource, "https://mcp.tting.ai/mcp");
    assert!(a.registration_endpoint.is_some());
    println!("{a:?}");
}
