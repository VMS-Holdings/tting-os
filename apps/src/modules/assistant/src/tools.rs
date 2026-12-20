//! 앱 MCP 의 화면 도구: `current_screen` · `open_screen`.
//! 설명은 `skills/app-sessions/app-mcp-tools-screen/SKILL.md`.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, enumeration, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::service;

/// 셸이 여는 화면. 셸의 화면 이름과 같다.
const SCREENS: [&str; 13] = [
    "today", "tasks", "rooms", "explorer", "chats", "note", "mail", "people", "trigger", "graph",
    "plugins", "help", "settings",
];
const TARGETS: [&str; 3] = ["task", "session", "tab"];
const OPEN_EVENT: &str = "open_screen";

pub(crate) fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "current_screen",
        vec![],
        |c, _, _| async move {
            let screen = service(&c).screen.lock().expect("screen lock").clone();
            let name = screen.get("screen").and_then(Value::as_str);
            Ok(ToolOutput::new(
                match name {
                    Some(n) => format!("the user is looking at the {n} screen"),
                    None => "the screen the user is looking at is not known".to_string(),
                },
                json!({"screen": screen}),
            ))
        },
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "open_screen",
        vec![
            req("screen", enumeration(&SCREENS)),
            arg("task", string()),
            arg("session", string()),
            arg("tab", string()),
        ],
        |c, a, _| async move {
            let screen = require_str(&a, "screen")?;
            if !SCREENS.contains(&screen) {
                return Err(AppError::invalid(format!("no such screen: {screen}")));
            }
            let mut route = json!({"screen": screen});
            for k in TARGETS {
                if let Some(v) = str_arg(&a, k).map(str::trim).filter(|v| !v.is_empty()) {
                    route[k] = json!(v);
                }
            }
            c.events.emit(OPEN_EVENT, json!({"route": route}));
            Ok(ToolOutput::new(
                format!("opened the {screen} screen"),
                json!({"route": route}),
            ))
        },
    )?;
    Ok(())
}
