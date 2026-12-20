//! 캘린더 MCP 도구. RPC 와 같은 함수를 부른다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::{ToolOutput, ToolRegistry, arg, array_of, req, str_arg, string};
use tting_task_manager_runtime::Ctx;

use crate::{CreateArgs, DeleteArgs, Env, RangeArgs, UpdateArgs, after_write, args};

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let fields = || {
        vec![
            arg("title", string()),
            arg("start", string()),
            arg("end", string()),
            arg("location", string()),
            arg("description", string()),
            arg("attendees", array_of(string())),
        ]
    };
    reg.define_with(
        &ctx,
        &skills,
        "list_calendars",
        vec![arg("account", string())],
        |c, a, _| async move {
            let items = crate::list(&Env::of(&c), str_arg(&a, "account")).await?;
            Ok(ToolOutput::new(
                format!("{} calendar accounts", items.len()),
                json!({"items": items}),
            ))
        },
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "list_calendar_events",
        vec![
            req("from", string()),
            req("to", string()),
            arg("account", string()),
        ],
        |c, a, _| async move {
            let r: RangeArgs = args(a)?;
            let items = crate::events(&Env::of(&c), &r).await?;
            Ok(ToolOutput::new(
                format!("{} events", items.len()),
                json!({"items": items}),
            ))
        },
    )?;
    let mut create = vec![arg("account", string()), arg("calendar", string())];
    create.extend(fields());
    reg.define_with(
        &ctx,
        &skills,
        "create_calendar_event",
        create,
        |c, a, _| async move {
            let a: CreateArgs = args(a)?;
            let out = crate::create(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(ToolOutput::new(format!("Created {}", out.href), out))
        },
    )?;
    let mut update = vec![
        arg("account", string()),
        req("href", string()),
        arg("etag", string()),
    ];
    update.extend(fields());
    reg.define_with(
        &ctx,
        &skills,
        "update_calendar_event",
        update,
        |c, a, _| async move {
            let a: UpdateArgs = args(a)?;
            let out = crate::update(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(ToolOutput::new(format!("Updated {}", out.href), out))
        },
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "delete_calendar_event",
        vec![
            arg("account", string()),
            req("href", string()),
            arg("etag", string()),
        ],
        |c, a, _| async move {
            let a: DeleteArgs = args(a)?;
            let href = a.href.clone();
            crate::delete(&Env::of(&c), a).await?;
            after_write(&c);
            Ok(ToolOutput::new(
                format!("Deleted {href}"),
                json!({"ok": true, "href": href}),
            ))
        },
    )
}
