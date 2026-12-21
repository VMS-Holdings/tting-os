//! app DB `items` 위의 할 일·결정·보드·메모·노트·사람·병합·검색.

mod actions;
pub mod activity;
mod board;
mod decide;
pub mod finish;
pub mod folders;
mod item;
mod layouts;
pub mod links;
mod memos;
pub mod merges;
pub mod notes;
pub mod notices;
mod people;
pub mod removal;
mod scrum;
mod search;
pub mod tasks;
pub mod tidy;
mod to_task;
mod tools;
pub mod transfer;

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::time::{parse_day, today_kst};
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

use actions::*;
pub use board::ScrumHeads;
use tasks::ListFilter;

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

/// `app.merge` 는 runs 가 낸다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "workspaces.list", |c, _: NoArgs| async move {
        Ok(workspaces(&c))
    });
    folders::rpc(&ctx, &mut r);
    r.handle(&ctx, "app.today", |c, a: WorkspaceArgs| async move {
        today(&c, a.workspace).await
    });
    r.handle(&ctx, "app.tasks", |c, mut f: ListFilter| async move {
        let ws = workspace_or_default(&c, f.workspace.take());
        f.project = f.project.take().map(|p| project_ref(&c, &ws, p));
        f.workspace = Some(ws);
        let pool = c.app_sqlite()?;
        let found = if f.requests == Some(true) {
            pool.read(move |c| board::requests(c, f.workspace.as_deref(), today_kst()))
                .await?
        } else {
            tasks::list(pool, &f).await?
        };
        let items: Vec<Value> = found.iter().map(tasks::Item::to_json).collect();
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "app.item", |c, a: RefArgs| async move {
        item::detail(&c, &parse_ref(&a.r)?).await
    });
    r.handle(&ctx, "app.layout", |c, a: RefArgs| async move {
        let v = layouts::get(c.app_sqlite()?, parse_ref(&a.r)?).await?;
        Ok(json!({"layout": v}))
    });
    r.handle(&ctx, "app.set_layout", |c, a: LayoutArgs| async move {
        layouts::set(c.app_sqlite()?, parse_ref(&a.r)?, a.layout).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "app.capture", |c, mut a: CaptureArgs| async move {
        let source = a
            .source
            .take()
            .filter(|s| s.starts_with("plugin:"))
            .unwrap_or_else(|| "manual".into());
        Ok(capture(&c, a, &source).await?.to_json())
    });
    r.handle(&ctx, "app.update", |c, mut a: UpdateArgs| async move {
        let (pool, id) = (c.app_sqlite()?, parse_ref(&a.r)?);
        if let Some(h) = a.patch.assignee.take() {
            a.patch.assignee = Some(assignee_handle(&c, &h)?);
        }
        let before = tasks::get(pool, &id).await?;
        if let Some(p) = a.patch.project.take() {
            a.patch.project = Some(project_ref(&c, &before.workspace, p));
        }
        let it = tasks::update(pool, &id, &a.patch).await?;
        let fields = a.patch.fields();
        let moved = changes(&before, &it);
        let same = moved.as_object().is_none_or(|m| m.is_empty());
        // 담당자 · 기한 · 프로젝트를 같은 값으로 다시 고른 것은 기록하지 않는다
        let tracked = |f: &&str| matches!(*f, "assignee" | "due" | "project");
        if !(same && fields.iter().all(tracked)) {
            let mut detail = json!({"fields": fields});
            if !same {
                detail["changes"] = moved;
            }
            activity::record(pool, &id, "update", &a.via.who(), detail).await?;
        }
        c.events.changed("tasks");
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.tidy", |c, a: RefArgs| async move {
        let it = tidy::again(c.app_sqlite()?, &parse_ref(&a.r)?).await?;
        c.events.changed("tasks");
        Ok(it.to_json())
    });
    r.handle(
        &ctx,
        "app.to_task",
        |c, a: to_task::ToTaskArgs| async move { to_task::to_task(&c, a).await },
    );
    r.handle(
        &ctx,
        "app.made_from",
        |c, a: to_task::MadeFromArgs| async move { to_task::made_from(&c, a).await },
    );
    r.handle(&ctx, "app.move", |c, a: MoveArgs| async move {
        let (pool, id) = (c.app_sqlite()?, parse_ref(&a.r)?);
        let from = tasks::status_of(&tasks::get(pool, &id).await?).to_string();
        let it = finish::move_to(pool, &id, &a.status).await?;
        let detail = json!({"from": from, "to": a.status});
        activity::record(pool, &id, "move", &a.via.who(), detail).await?;
        c.events.changed("tasks");
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.decide", |c, a: DecideArgs| async move {
        let who = a.via.who();
        decide_ref(&c, a, &who).await
    });
    r.handle(&ctx, "app.undo", |c, a: RefArgs| async move {
        let (pool, id) = (c.app_sqlite()?, parse_ref(&a.r)?);
        let restored = removal::restore(pool, &id).await?;
        if restored.is_some() {
            removal::after(&c, &id).await?;
        }
        let it = match restored {
            Some(it) => it,
            None => decide::undo(pool, &id).await?,
        };
        activity::record(pool, &id, "undo", &a.via.who(), json!({})).await?;
        c.events.changed("tasks");
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.delete", |c, a: RefArgs| async move {
        let (pool, id) = (c.app_sqlite()?, parse_ref(&a.r)?);
        let how = tasks::delete(pool, &id).await?;
        activity::record(pool, &id, "delete", &a.via.who(), json!({"result": how})).await?;
        removal::after(&c, &id).await?;
        Ok(json!({"ok": true, "result": how}))
    });
    r.handle(&ctx, "app.finish", |c, a: FinishArgs| async move {
        finish_ref(&c, a).await
    });
    r.handle(&ctx, "app.report", |c, a: ReportArgs| async move {
        let who = a.via.who();
        report_ref(&c, a, &who).await
    });
    r.handle(&ctx, "app.memos", |c, a: MemosArgs| async move {
        memos::memos(c.app_sqlite()?, only_workspace(a.workspace)).await
    });
    r.handle(&ctx, "app.notes", |c, a: NotesArgs| async move {
        notes::notes(
            c.app_sqlite()?,
            &a.period,
            date(a.date.as_deref())?,
            today_kst(),
            only_workspace(a.workspace),
        )
        .await
    });
    r.handle(&ctx, "app.timeline", |c, a: TimelineArgs| async move {
        timeline(&c, a).await
    });
    r.handle(&ctx, "app.people", |c, _: NoArgs| async move {
        let heads = scrum_heads(&c);
        people::people(c.app_sqlite()?, &c.config().people, today_kst(), &heads).await
    });
    r.handle(
        &ctx,
        "app.person_group",
        |c, a: PersonGroupArgs| async move {
            let ops = people::group_ops(&c.config(), &a.handle, a.group.as_deref())?;
            save_roster(&c, &ops)
        },
    );
    r.handle(&ctx, "app.person_id", |c, a: PersonIdArgs| async move {
        let ops = people::id_ops(&c.config(), &a.handle, &a.field, a.value.as_deref())?;
        save_roster(&c, &ops)
    });
    r.handle(&ctx, "app.connections", |c, a: RangeArgs| async move {
        people::connections(&c, parse_day(&a.from)?, parse_day(&a.to)?).await
    });
    r.handle(&ctx, "app.scrum", |c, a: ScrumArgs| async move {
        let me = c.config().me().map(|p| p.handle.clone());
        let ws = Some(workspace_or_default(&c, a.workspace));
        let (db, heads) = (c.app_sqlite()?, scrum_heads(&c));
        let text = notes::scrum(db, &a.kind, me.as_deref(), today_kst(), ws, &heads).await?;
        Ok(json!({"text": text}))
    });
    r.handle(&ctx, "app.scrum_save", |c, a: ScrumSaveArgs| async move {
        scrum_save(&c, a).await
    });
    r.handle(&ctx, "app.search", |c, a: SearchArgs| async move {
        search::search(
            &c,
            &a.q,
            a.sections,
            a.limit.unwrap_or(search::PER_SECTION_DEFAULT),
            a.workspace,
        )
        .await
    });
    r
}

/// 오늘 화면 「내 차례」에 올라가는 할 일.
pub struct Asking {
    /// 끝낼지 묻는 할 일 (`meta.finish_ask`)
    pub finish: Vec<tasks::Item>,
    /// 밖에서 들어와 아직 아무것도 정하지 않은 할 일 (Today 의 「요청」과 같다)
    pub requests: Vec<tasks::Item>,
}

pub async fn asking(ctx: &Ctx, workspace: Option<String>) -> AppResult<Asking> {
    let ws = workspace_or_default(ctx, workspace);
    let day = today_kst();
    ctx.app_sqlite()?
        .read(move |c| {
            Ok(Asking {
                finish: board::finish_asks(c, Some(&ws))?,
                requests: board::requests(c, Some(&ws), day)?,
            })
        })
        .await
}

pub async fn has_tasks(ctx: &Ctx) -> AppResult<bool> {
    ctx.app_sqlite()?.read(tasks::any).await
}

fn save_roster(c: &Ctx, ops: &[tting_task_manager_config::EditOp]) -> AppResult<Value> {
    tting_task_manager_config::edit_config_file(&c.paths, None, ops)?;
    c.reload_config()?;
    c.events.changed("people");
    Ok(json!({"ok": true}))
}
