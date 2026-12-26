//! tting 쪽 경로는 여기 한곳에 둔다. 바뀌면 `tests/contract.rs` 가 깨진다.

/// 로그인 없이 읽는 마켓 표면 (`api.tting.ai`).
pub const FEATURED: &str = "/v1/marketplace/featured";
pub const LISTINGS: &str = "/v1/marketplace/listings";
pub const CATEGORIES: &str = "/v1/marketplace/categories";
pub const OFFICIAL_LISTINGS: &str = "/v1/marketplace/publishers/official/listings";

pub fn listing(sku_id: &str) -> String {
    format!("{LISTINGS}/{sku_id}")
}

/// 알림 읽기 · 보내기 · 읽음. tting 앱과 같은 알림 API 이고, 보호된 REST 가운데 이 경로만 로그인의 MCP 토큰을 받는다
/// (읽기는 `mcp:read`, 보내기 · 읽음은 `mcp:write`). 서버가 tting-task-manager 토큰을 알아보고 읽음으로 바꾸지 않는다.
pub const NOTIFICATIONS: &str = "/v1/notifications";

pub fn notification_read(id: &str) -> String {
    format!("{NOTIFICATIONS}/{id}/read")
}

/// 리모트: WebSocket 연결 표 받기와 폰이 보낸 명령의 답 올리기. 로그인의 MCP 토큰(`mcp:write`)을 받는다.
pub const REMOTE_TICKETS: &str = "/v1/remote/tickets";

pub fn remote_reply(call_id: &str) -> String {
    format!("/v1/remote/replies/{call_id}")
}

/// 로그인한 계정의 국가만 준다 (`{ "country": "KR" | null }`). 로그인의 MCP 토큰을 받는다.
pub const TASK_MANAGER_ACCOUNT: &str = "/v1/task-manager/account";

/// 구매 · 받기는 tting 웹에서 한다.
pub const WEB_URL: &str = "https://app.tting.ai";
pub const WEB_NOTIFICATIONS: &str = "https://app.tting.ai/notifications";

pub fn web_listing(sku_id: &str) -> String {
    format!("{WEB_URL}/market/{sku_id}")
}

/// 공개 MCP 도구. OAuth 토큰은 MCP 표면과 [`NOTIFICATIONS`] · 리모트 · [`TASK_MANAGER_ACCOUNT`] 경로에만 통한다 (다른 REST 보호 경로는 앱 세션 토큰만 받는다).
pub const TOOL_LIST_WORKFLOWS: &str = "list_workflows";
pub const TOOL_RUN_WORKFLOW: &str = "run_workflow";
pub const TOOL_GET_WORKFLOW_RUN: &str = "get_workflow_run";
