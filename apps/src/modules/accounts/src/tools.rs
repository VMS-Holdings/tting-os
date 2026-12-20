//! 연결 이름을 알려 주는 MCP 도구.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::{ToolOutput, ToolRegistry};
use tting_task_manager_runtime::Ctx;

use crate::providers::Cap;

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(&ctx, &skills, "list_accounts", vec![], |c, _, _| async move {
        let items: Vec<_> = crate::list(&c)
            .await?
            .iter()
            .map(|r| {
                // 쓰기는 사용자가 켠 것만 할 수 있는 일로 알린다.
                let caps: Vec<Cap> = r
                    .accounts
                    .iter()
                    .flat_map(|a| a.caps.iter().filter(|c| a.write || !c.writes()))
                    .copied()
                    .collect();
                json!({"name": r.name, "note": r.note, "provider": r.provider, "identity": r.identity, "status": r.status, "caps": caps})
            })
            .collect();
        let names: Vec<&str> = items.iter().filter_map(|i| i["name"].as_str()).collect();
        Ok(ToolOutput::new(
            format!("{} connections: {}", items.len(), names.join(", ")),
            json!({"items": items}),
        ))
    })
}
