//! memory DB 저장소 · 관계 계약 · memory 서버의 읽기 전용 MCP.
//!
//! memory DB 의 표는 이 크레이트만 SQL 을 쓴다 (collect · enrich 는 여기 `pub` 함수를 부른다).
//! 원문·활동 삭제 메서드는 두지 않는다 (append-only, 시험이 소스를 훑어 막는다).

pub mod items;
pub mod ops;
pub mod query;
mod rel;
mod tools;

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

pub use rel::check_rel;
pub use tools::MEMORY_TOOLS;

const SUBS_LIMIT_DEFAULT: i64 = 100;
const SUBS_LIMIT_MAX: i64 = 500;

/// memory 서버(:7891) 읽기 전용 MCP 도구. 레지스트리는 `read_only()` 로 만들어진다.
pub fn memory_tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

#[derive(Deserialize)]
struct SubsArgs {
    source: Option<String>,
    limit: Option<i64>,
}

/// memory 서버 RPC. `memory.collect_now` 는 collect, `memory.enrich_now` 는 enrich 가 낸다.
pub fn memory_rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "memory.status", |c, _: NoArgs| async move {
        let mut snap = ops::status_snapshot(c.memory()?).await?;
        snap["db"] = json!(true);
        Ok(snap)
    });
    r.handle(&ctx, "memory.subscriptions", |c, a: SubsArgs| async move {
        let limit = a
            .limit
            .unwrap_or(SUBS_LIMIT_DEFAULT)
            .clamp(1, SUBS_LIMIT_MAX);
        let rows = ops::list_subscriptions(c.memory()?, a.source.as_deref(), limit).await?;
        Ok(json!({"items": rows}))
    });
    r
}

/// `collect_from` 설정값 → 시각. `YYYY-MM-DD`(KST 0시) 또는 RFC3339.
pub fn parse_collect_from(s: Option<&str>) -> Option<DateTime<Utc>> {
    let s = s?.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.with_timezone(&Utc));
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .map(|d| query::kst_day_range(d).0)
}
