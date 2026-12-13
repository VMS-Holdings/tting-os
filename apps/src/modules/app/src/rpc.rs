//! `/agent/call` RPC. `app.merge` 는 runs 가 제공한다.

use std::sync::Arc;

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::refs::parse_ref;
use tting_os_base::time::today_kst;
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

use crate::tasks::{self, ListFilter, NewTask, Patch};
use crate::{board, changed, decide, finish, item, memos, notes, scrum, search};
use tting_os_config::Person;

fn my_handle(ctx: &Ctx) -> String {
    ctx.config()
        .me()
        .map(|p| scrum::norm_handle(&p.handle))
        .unwrap_or_else(|| "me".into())
}

#[derive(Deserialize)]
pub(crate) struct RefArgs {
    #[serde(rename = "ref")]
    pub r: String,
}

#[derive(Deserialize, Default)]
pub(crate) struct CaptureArgs {
    pub kind: Option<String>,
    pub title: String,
    pub body: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<String>,
    pub tags: Option<Vec<String>>,
    pub context_ref: Option<String>,
    pub workspace: Option<String>,
    pub project: Option<String>,
    pub priority_level: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct WorkspaceArgs {
    pub workspace: Option<String>,
}

/// 요청이 workspace 를 주지 않으면 첫 workspace (없으면 `default`).
pub(crate) fn workspace_or_default(ctx: &Ctx, w: Option<String>) -> String {
    w.filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| ctx.config().default_workspace().to_string())
}

#[derive(Deserialize)]
pub(crate) struct UpdateArgs {
    #[serde(rename = "ref")]
    pub r: String,
    #[serde(flatten)]
    pub patch: Patch,
}

#[derive(Deserialize)]
struct MoveArgs {
    #[serde(rename = "ref")]
    r: String,
    status: String,
}

#[derive(Deserialize)]
pub(crate) struct DecideArgs {
    #[serde(rename = "ref")]
    pub r: String,
    pub action: String,
    pub until: Option<String>,
    pub reason: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ReportArgs {
    #[serde(rename = "ref")]
    pub r: String,
    pub kind: String,
    pub text: String,
}

#[derive(Deserialize)]
struct FinishArgs {
    #[serde(rename = "ref")]
    r: String,
    note: Option<String>,
}

#[derive(Deserialize)]
struct NotesArgs {
    period: String,
    date: Option<String>,
}

#[derive(Deserialize)]
struct TimelineArgs {
    from: String,
    to: String,
    person: Option<String>,
}

#[derive(Deserialize)]
struct ScrumArgs {
    kind: String,
}

#[derive(Deserialize)]
struct ScrumSaveArgs {
    /// 없으면 config people 의 나.
    handle: Option<String>,
    kind: String,
    text: String,
}

#[derive(Deserialize)]
struct SearchArgs {
    q: String,
    sections: Option<Vec<String>>,
    limit: Option<i64>,
}

fn date(s: Option<&str>) -> AppResult<NaiveDate> {
    match s.filter(|s| !s.trim().is_empty()) {
        Some(s) => tasks::parse_due(s),
        None => Ok(today_kst()),
    }
}

/// 만들기 (RPC `app.capture` · MCP `capture` 공용).
pub(crate) async fn capture(ctx: &Ctx, a: CaptureArgs, source: &str) -> AppResult<tasks::Item> {
    let kind = a.kind.unwrap_or_else(|| "task".into());
    if !matches!(kind.as_str(), "task" | "note") {
        return Err(AppError::invalid(format!("kind must be task|note: {kind}")));
    }
    let pool = ctx.app()?;
    let mut meta = json!({});
    let mut workspace = a.workspace.filter(|w| !w.trim().is_empty());
    if let Some(c) = a.context_ref.as_deref().filter(|s| !s.is_empty()) {
        let target = tasks::resolve(pool, c).await?;
        meta["task_id"] = json!(target.id);
        workspace.get_or_insert(target.workspace);
    }
    let workspace = workspace_or_default(ctx, workspace);
    let due = a
        .due
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(tasks::parse_due)
        .transpose()?;
    let it = tasks::create(
        pool,
        NewTask {
            title: a.title,
            body: a.body,
            source: Some(source.into()),
            status: if kind == "task" { a.status } else { None },
            priority: a.priority.filter(|p| !p.is_empty()),
            priority_level: a.priority_level.filter(|p| !p.is_empty()),
            workspace: Some(workspace),
            project: a.project.filter(|p| !p.is_empty()),
            due,
            tags: a.tags.unwrap_or_default(),
            meta: Some(meta),
            kind: Some(kind),
            ..Default::default()
        },
    )
    .await?;
    changed(ctx);
    Ok(it)
}

pub(crate) async fn decide_ref(ctx: &Ctx, a: DecideArgs) -> AppResult<Value> {
    let pool = ctx.app()?;
    let id = parse_ref(&a.r)?;
    let until = a
        .until
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(tasks::parse_due)
        .transpose()?;
    let (it, d) = decide::decide(
        pool,
        &id,
        &a.action,
        until,
        a.reason.as_deref(),
        today_kst(),
    )
    .await?;
    changed(ctx);
    Ok(json!({"item": it.to_json(), "decision": d}))
}

async fn today(ctx: &Ctx, workspace: Option<String>) -> AppResult<board::Today> {
    let me = ctx.config().me().map(|p| p.handle.clone());
    let pool = ctx.app()?;
    let day = today_kst();
    let ws = workspace_or_default(ctx, workspace);
    let mut t = board::today(pool, Some(&ws), day, me.as_deref()).await?;
    // 손으로 고친 스크럼이 있으면 그것을 보인다.
    let mut saved = scrum::saved_on(pool, day).await?;
    let h = my_handle(ctx);
    if let Some(s) = saved.remove(&(h.clone(), "morning".into())) {
        t.scrum.morning = s;
    }
    if let Some(s) = saved.remove(&(h, "evening".into())) {
        t.scrum.evening = s;
    }
    Ok(t)
}

async fn finish_ref(ctx: &Ctx, a: FinishArgs) -> AppResult<finish::Finished> {
    let dm = ctx.config().outputs.slack_dm_user.clone();
    let f = finish::finish(
        ctx.app()?,
        dm.as_deref(),
        &parse_ref(&a.r)?,
        a.note.as_deref(),
    )
    .await?;
    changed(ctx);
    if !f.outputs.is_empty() {
        ctx.events.emit("changed", json!({"scope": "outputs"}));
    }
    Ok(f)
}

/// 진행 보고 (RPC `app.report` · MCP `report` 공용).
pub(crate) async fn report_ref(ctx: &Ctx, a: ReportArgs) -> AppResult<finish::Finished> {
    let dm = ctx.config().outputs.slack_dm_user.clone();
    let f = finish::report(
        ctx.app()?,
        dm.as_deref(),
        &parse_ref(&a.r)?,
        &a.kind,
        &a.text,
    )
    .await?;
    changed(ctx);
    if !f.outputs.is_empty() {
        ctx.events.emit("changed", json!({"scope": "outputs"}));
    }
    Ok(f)
}

async fn timeline(ctx: &Ctx, a: TimelineArgs) -> AppResult<Value> {
    let person = a.person.as_deref().filter(|s| !s.is_empty()).map(|h| {
        ctx.config()
            .people
            .iter()
            .find(|p| {
                p.handle == h || p.handle.trim_start_matches('@') == h.trim_start_matches('@')
            })
            .cloned()
            .unwrap_or_else(|| Person {
                handle: h.to_string(),
                ..Default::default()
            })
    });
    notes::timeline(
        ctx.app()?,
        tasks::parse_due(&a.from)?,
        tasks::parse_due(&a.to)?,
        person.as_ref(),
    )
    .await
}

async fn scrum_save(ctx: &Ctx, a: ScrumSaveArgs) -> AppResult<Value> {
    let handle = a
        .handle
        .as_deref()
        .filter(|h| !h.trim().is_empty())
        .map(scrum::norm_handle)
        .unwrap_or_else(|| my_handle(ctx));
    let saved = scrum::save(ctx.app()?, &handle, &a.kind, today_kst(), &a.text).await?;
    ctx.events.emit("changed", json!({"scope": "scrum"}));
    Ok(json!({"ok": true, "saved": saved, "handle": handle, "kind": a.kind}))
}

/// 화면의 workspace 고르기 목록. 설정에 없으면 할 일이 들어가는 `default` 하나 (b01 §1-1).
fn workspaces(ctx: &Ctx) -> Value {
    let cfg = ctx.config();
    let items: Vec<Value> = cfg
        .workspaces
        .iter()
        .filter(|w| !w.name.trim().is_empty())
        .map(|w| json!({"name": w.name, "projects": w.projects.iter().map(|p| json!({"name": p.name})).collect::<Vec<_>>()}))
        .collect();
    if items.is_empty() {
        return json!({"items": [{"name": cfg.default_workspace(), "projects": []}]});
    }
    json!({"items": items})
}

pub(crate) fn build(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "workspaces.list", |c, _: NoArgs| async move {
        Ok(workspaces(&c))
    });
    r.handle(&ctx, "app.today", |c, a: WorkspaceArgs| async move {
        today(&c, a.workspace).await
    });
    r.handle(&ctx, "app.tasks", |c, mut f: ListFilter| async move {
        f.workspace = Some(workspace_or_default(&c, f.workspace.take()));
        let items: Vec<Value> = tasks::list(c.app()?, &f)
            .await?
            .iter()
            .map(tasks::Item::to_json)
            .collect();
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "app.item", |c, a: RefArgs| async move {
        item::detail(c.app()?, &parse_ref(&a.r)?).await
    });
    r.handle(&ctx, "app.capture", |c, a: CaptureArgs| async move {
        Ok(capture(&c, a, "manual").await?.to_json())
    });
    r.handle(&ctx, "app.update", |c, a: UpdateArgs| async move {
        let it = tasks::update(c.app()?, &parse_ref(&a.r)?, &a.patch).await?;
        changed(&c);
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.move", |c, a: MoveArgs| async move {
        let it = finish::move_to(c.app()?, &parse_ref(&a.r)?, &a.status).await?;
        changed(&c);
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.decide", |c, a: DecideArgs| async move {
        decide_ref(&c, a).await
    });
    r.handle(&ctx, "app.undo", |c, a: RefArgs| async move {
        let it = decide::undo(c.app()?, &parse_ref(&a.r)?).await?;
        changed(&c);
        Ok(it.to_json())
    });
    r.handle(&ctx, "app.delete", |c, a: RefArgs| async move {
        let how = tasks::delete(c.app()?, &parse_ref(&a.r)?).await?;
        changed(&c);
        Ok(json!({"ok": true, "result": how}))
    });
    r.handle(&ctx, "app.finish", |c, a: FinishArgs| async move {
        finish_ref(&c, a).await
    });
    r.handle(&ctx, "app.report", |c, a: ReportArgs| async move {
        report_ref(&c, a).await
    });
    r.handle(&ctx, "app.memos", |c, _: NoArgs| async move {
        memos::memos(c.app()?).await
    });
    r.handle(&ctx, "app.notes", |c, a: NotesArgs| async move {
        notes::notes(c.app()?, &a.period, date(a.date.as_deref())?, today_kst()).await
    });
    r.handle(&ctx, "app.timeline", |c, a: TimelineArgs| async move {
        timeline(&c, a).await
    });
    r.handle(&ctx, "app.members", |c, _: NoArgs| async move {
        notes::members(c.app()?, &c.config().people, today_kst()).await
    });
    r.handle(&ctx, "app.scrum", |c, a: ScrumArgs| async move {
        let me = c.config().me().map(|p| p.handle.clone());
        let text = notes::scrum(c.app()?, &a.kind, me.as_deref(), today_kst()).await?;
        Ok(json!({"text": text}))
    });
    r.handle(&ctx, "app.scrum_save", |c, a: ScrumSaveArgs| async move {
        scrum_save(&c, a).await
    });
    r.handle(&ctx, "app.search", |c, a: SearchArgs| async move {
        search::search(
            c.app()?,
            &a.q,
            a.sections.as_deref(),
            a.limit.unwrap_or(search::PER_SECTION_DEFAULT),
        )
        .await
    });
    r
}
