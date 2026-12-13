//! tting 쪽 경로는 여기 한곳에 둔다 (03 §3-1). 바뀌면 `tests/contract.rs` 가 깨진다.

/// 로그인 없이 읽는 마켓 표면 (`api.tting.ai`).
pub const FEATURED: &str = "/v1/marketplace/featured";
pub const LISTINGS: &str = "/v1/marketplace/listings";
pub const CATEGORIES: &str = "/v1/marketplace/categories";
pub const OFFICIAL_LISTINGS: &str = "/v1/marketplace/publishers/official/listings";

pub fn listing(sku_id: &str) -> String {
    format!("{LISTINGS}/{sku_id}")
}

/// 구매 · 받기는 tting 웹에서 한다 (03 §2-4).
pub const WEB_URL: &str = "https://app.tting.ai";

pub fn web_listing(sku_id: &str) -> String {
    format!("{WEB_URL}/market/{sku_id}")
}

/// 공개 MCP 도구. OAuth 토큰은 MCP 표면에만 통한다 (REST 보호 경로는 앱 세션 토큰만 받는다).
pub const TOOL_WHOAMI: &str = "whoami";
pub const TOOL_LIST_WORKFLOWS: &str = "list_workflows";
pub const TOOL_RUN_WORKFLOW: &str = "run_workflow";
pub const TOOL_GET_WORKFLOW_RUN: &str = "get_workflow_run";
