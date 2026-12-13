//! app DB `items` 위의 할 일·결정·보드·메모·노트·멤버·병합·검색.

mod board;
mod decide;
pub mod finish;
mod item;
pub mod links;
mod memos;
pub mod merges;
pub mod notes;
mod rpc;
mod scrum;
mod search;
pub mod tasks;
mod tools;

use std::sync::Arc;

use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

/// 할 일 도구 설명이 든 스킬.
pub const TOOL_SKILL: &str = "app-sessions/app-mcp-tools-tasks";

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    rpc::build(ctx)
}

/// 앱 MCP(`/mcp`) 도구.
pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

/// 주기 루프는 없다. 결정 무효화는 읽을 때 계산한다.
pub fn spawn_loops(_ctx: Arc<Ctx>) {}

/// 할 일이 바뀌었다고 화면에 알린다.
pub(crate) fn changed(ctx: &Ctx) {
    ctx.events
        .emit("changed", serde_json::json!({"scope": "tasks"}));
}
