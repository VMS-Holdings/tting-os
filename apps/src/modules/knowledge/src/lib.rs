//! 온톨로지 TBox·kg sync·추론·임베딩·Neo4j·CQ-1/2/3·후보 기억·충돌.

pub mod community;
pub mod cq1;
pub mod dupjudge;
pub mod embed;
pub mod facts;
pub mod feedback;
pub mod index;
pub mod kg;
pub mod memory;
pub mod meta;
pub mod mirror;
pub mod neo4j;
pub mod ontology;
pub mod qualifiers;
pub mod queries;
pub mod rerank;
pub mod rollup;
pub mod run_context;
pub mod search_log;
pub mod settings;

mod loops;
mod rpc;
mod service;
mod tools;

use std::sync::Arc;

use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

pub use service::*;

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    rpc::build(ctx)
}

/// 앱 MCP(`/mcp`) 도구.
pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

/// 주기 루프: 1분 (출력 사실 추출 · 2단 판정 · 후보 GC · 새 OKF → kg sync+embed) · 6시간 메타 백업 ·
/// 30분 (app 상태 거울 → episodic) · 하루 (시간 롤업 · 커뮤니티 요약) · 주 1회 (진화 제안).
pub fn spawn_loops(ctx: Arc<Ctx>) {
    loops::spawn(ctx)
}
