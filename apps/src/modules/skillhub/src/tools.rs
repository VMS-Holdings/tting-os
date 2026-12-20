//! 사용 기록 MCP 도구. 보기는 앱 안 대화와 바깥 에이전트 모두에, 남기기는 바깥 에이전트(`/mcp/connect`)에만 낸다.

use std::sync::{Arc, LazyLock};

use chrono::{NaiveDate, Utc};
use regex::Regex;
use serde_json::{Map, Value, json};
use tting_task_manager_base::time::today_kst;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    Arg, CallHook, ToolCtx, ToolOutput, ToolRegistry, arg, enumeration, integer, limit_arg,
    list_limit, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::events::{EventPage, FilterArgs, Grid};
use crate::providers::Provider;
use crate::usage::{Event, Kind};
use crate::{EventArgs, MCP_NAME, hub};

const RECORD: &str = "record_usage";
const DEFAULT_DAYS: i64 = 7;
const KINDS: [&str; 2] = ["skill", "mcp"];

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s\x00-\x1f][^\x00-\x1f]{0,127}$").unwrap());
static AGENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9 ._-]{0,39}$").unwrap());

fn filters() -> [Arg; 3] {
    [
        arg("agent", string()),
        arg("kind", enumeration(&KINDS)),
        arg("q", string()),
    ]
}

fn kind(a: &Value) -> AppResult<Option<Kind>> {
    let parse = |k: &str| {
        serde_json::from_value(json!(k)).map_err(|_| AppError::invalid("kind must be skill or mcp"))
    };
    str_arg(a, "kind").map(parse).transpose()
}

fn filter(a: &Value) -> AppResult<FilterArgs> {
    Ok(FilterArgs {
        agent: str_arg(a, "agent").map(str::to_string),
        kind: kind(a)?,
        q: str_arg(a, "q").map(str::to_string),
        keys: None,
    })
}

/// 24칸에서 0 이 아닌 시간만. 모델이 읽을 글이라 빈 칸을 줄인다.
fn busy_hours(hours: &[i64]) -> Map<String, Value> {
    let used = hours.iter().enumerate().filter(|(_, n)| **n > 0);
    used.map(|(h, n)| (format!("{h:02}"), json!(n))).collect()
}

fn usage_out(g: &Grid, top: &[crate::events::NameCalls]) -> ToolOutput {
    let days: Vec<Value> = g
        .days
        .iter()
        .filter(|d| d.calls > 0)
        .map(|d| json!({"day": d.day, "calls": d.calls, "hours": busy_hours(&d.hours)}))
        .collect();
    ToolOutput::new(
        format!("{} uses · {} skills · {} MCP", g.calls, g.skills, g.mcp),
        json!({
            "calls": g.calls, "skills": g.skills, "mcp": g.mcp,
            "days": days, "agents": g.agents, "names": top, "first_day": g.first_day,
        }),
    )
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let mut args = vec![arg("days", integer())];
    args.extend(filters());
    args.push(limit_arg());
    reg.define_with(&ctx, &skills, "get_usage", args, |c, a, _| async move {
        let days = a["days"].as_i64().unwrap_or(DEFAULT_DAYS);
        let hub = hub(&c);
        let grid = hub.usage(days, filter(&a)?).await?;
        let limit = usize::try_from(list_limit(&a)).unwrap_or(usize::MAX);
        let top = hub.names(days, filter(&a)?, limit).await?;
        Ok(usage_out(&grid, &top))
    })?;

    let mut args = vec![arg("day", string()), arg("hour", integer())];
    args.extend(filters());
    args.push(limit_arg());
    reg.define_with(&ctx, &skills, "list_usage", args, |c, a, _| async move {
        let day = match str_arg(&a, "day") {
            Some(d) => d
                .parse::<NaiveDate>()
                .map_err(|_| AppError::invalid("day must be YYYY-MM-DD"))?,
            None => today_kst(),
        };
        let hour = a["hour"].as_i64().map(u32::try_from).transpose();
        let args = EventArgs {
            day,
            hour: hour.map_err(|_| AppError::invalid("hour must be 0 to 23"))?,
            limit: usize::try_from(list_limit(&a)).ok(),
            filter: filter(&a)?,
        };
        let page: EventPage = hub(&c).events(args).await?;
        let more = if page.more { "+" } else { "" };
        Ok(ToolOutput::new(
            format!("{}{more} uses on {day}", page.items.len()),
            page,
        ))
    })
}

/// 스스로 기록을 남기지 않는 AI 의 이름. 앱이 기록을 읽는 에이전트면 `None`.
fn other_agent(name: &str) -> Option<String> {
    let name = name.trim();
    if Provider::parse(&name.to_lowercase()).is_some() || Provider::of_client(name).is_some() {
        return None;
    }
    AGENT.is_match(name).then(|| name.to_string())
}

pub fn record_tool(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let args = vec![
        req("kind", enumeration(&KINDS)),
        req("name", string()),
        arg("tool", string()),
        arg("agent", string()),
    ];
    reg.define_with(&ctx, &skills, RECORD, args, |c, a, call| async move {
        let kind = kind(&a)?.ok_or_else(|| AppError::invalid("`kind` is required"))?;
        let name = require_str(&a, "name")?.trim();
        let tool = str_arg(&a, "tool").unwrap_or_default().trim();
        if !NAME.is_match(name) || (!tool.is_empty() && !NAME.is_match(tool)) {
            return Err(AppError::invalid(
                "use the plain name of the skill or server",
            ));
        }
        // 클라이언트가 스스로 밝힌 이름이 먼저다. 모델이 적은 이름은 틀릴 수 있다.
        let client = call.client().or_else(|| str_arg(&a, "agent"));
        let client = client.ok_or_else(|| AppError::invalid("`agent` is required"))?;
        let Some(agent) = other_agent(client) else {
            return Ok(ToolOutput::new(
                "tting-task-manager already records this agent by itself",
                json!({"recorded": false, "automatic": true}),
            ));
        };
        let event = Event {
            kind,
            name: name.to_string(),
            tool: if kind == Kind::Mcp {
                tool.to_string()
            } else {
                String::new()
            },
            at: Utc::now(),
        };
        hub(&c).record(agent, event).await?;
        Ok(ToolOutput::new(
            format!("Recorded {name}"),
            json!({"recorded": true}),
        ))
    })
}

/// 전용 MCP 를 부른 것 자체도 남긴다. 기록을 읽는 에이전트의 호출은 그 기록에서 세므로 뺀다.
pub fn on_call(ctx: Arc<Ctx>) -> CallHook {
    Arc::new(move |tool: &str, call: &ToolCtx| {
        let Some(agent) = call.client().and_then(other_agent) else {
            return;
        };
        if tool == RECORD {
            return;
        }
        let event = Event {
            kind: Kind::Mcp,
            name: MCP_NAME.into(),
            tool: tool.to_string(),
            at: Utc::now(),
        };
        let hub = hub(&ctx);
        tokio::spawn(async move {
            if let Err(e) = hub.record(agent, event).await {
                tracing::debug!(error = %e, "MCP use not recorded");
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_that_the_app_reads_are_not_others() {
        for own in [
            "claude",
            "Cursor",
            "codex-mcp-client",
            "gemini-cli-mcp-client",
        ] {
            assert_eq!(other_agent(own), None, "{own}");
        }
        assert_eq!(other_agent(" claude-ai "), Some("claude-ai".into()));
        assert_eq!(other_agent("Goose"), Some("Goose".into()));
        assert_eq!(other_agent("../x\n"), None);
    }
}
