//! RPC · MCP 가 같이 쓰는 동작.

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::time::{parse_day, today_kst};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;

use tting_task_manager_config::Person;

use crate::activity::{self, Who};
use crate::tasks::{self, NewTask, Patch};
use crate::{board, decide, finish, notes, scrum, tidy};

fn my_handle(ctx: &Ctx) -> String {
    ctx.config()
        .me()
        .map(|p| scrum::norm_handle(&p.handle))
        .unwrap_or_else(|| "me".into())
}

#[derive(Deserialize)]
pub(crate) struct RefArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize)]
pub(crate) struct LayoutArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    pub(crate) layout: Option<Value>,
}

#[derive(Deserialize, Default)]
pub(crate) struct CaptureArgs {
    pub(crate) kind: Option<String>,
    pub(crate) title: String,
    pub(crate) body: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) priority: Option<String>,
    pub(crate) due: Option<String>,
    pub(crate) tags: Option<Vec<String>>,
    pub(crate) context_ref: Option<String>,
    pub(crate) workspace: Option<String>,
    pub(crate) project: Option<String>,
    pub(crate) priority_level: Option<String>,
    /// People 의 handle. 비우면 담당 없이 만든다 (내 것으로 본다).
    pub(crate) assignee: Option<String>,
    /// 플러그인 `host.call` 이 넣는 `plugin:<id>`. 그 밖의 값은 버린다.
    #[serde(default)]
    pub(crate) source: Option<String>,
    /// 화면이 보낸 원문과 첨부. 제목 · 본문은 여기서 뽑은 임시 값이다.
    #[serde(flatten)]
    pub(crate) typed: tidy::Ask,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize, Default)]
pub(crate) struct WorkspaceArgs {
    pub(crate) workspace: Option<String>,
}

/// 요청이 workspace 를 주지 않으면 첫 workspace (없으면 `default`).
pub(crate) fn workspace_or_default(ctx: &Ctx, w: Option<String>) -> String {
    w.filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| ctx.config().default_workspace().to_string())
}

/// 할 일의 project 는 `<workspace>/<project>` 다. 이름만 주면 그 workspace 에서 찾아 붙인다.
pub(crate) fn project_ref(ctx: &Ctx, workspace: &str, project: String) -> String {
    let full = format!("{workspace}/{project}");
    if ctx.config().project(&full).is_some() {
        full
    } else {
        project
    }
}

#[derive(Deserialize)]
pub(crate) struct UpdateArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    #[serde(flatten)]
    pub(crate) patch: Patch,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize)]
pub(crate) struct MoveArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    pub(crate) status: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize)]
pub(crate) struct DecideArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    pub(crate) action: String,
    pub(crate) until: Option<String>,
    pub(crate) reason: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize)]
pub(crate) struct ReportArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    pub(crate) kind: String,
    pub(crate) text: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

#[derive(Deserialize)]
pub(crate) struct FinishArgs {
    #[serde(rename = "ref")]
    pub(crate) r: String,
    pub(crate) note: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: crate::activity::Via,
}

/// 받은 메모 · 정리 · 타임라인은 이 workspace 의 것만. 비우면 모두.
#[derive(Deserialize)]
pub(crate) struct MemosArgs {
    pub(crate) workspace: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct NotesArgs {
    pub(crate) period: String,
    pub(crate) date: Option<String>,
    pub(crate) workspace: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct TimelineArgs {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) person: Option<String>,
    pub(crate) workspace: Option<String>,
}

pub(crate) fn only_workspace(w: Option<String>) -> Option<String> {
    w.filter(|w| !w.trim().is_empty())
}

#[derive(Deserialize)]
pub(crate) struct RangeArgs {
    pub(crate) from: String,
    pub(crate) to: String,
}

#[derive(Deserialize)]
pub(crate) struct PersonGroupArgs {
    pub(crate) handle: String,
    pub(crate) group: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct PersonIdArgs {
    pub(crate) handle: String,
    pub(crate) field: String,
    pub(crate) value: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ScrumArgs {
    pub(crate) kind: String,
    pub(crate) workspace: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ScrumSaveArgs {
    /// 없으면 config people 의 나.
    pub(crate) handle: Option<String>,
    pub(crate) kind: String,
    pub(crate) text: String,
}

#[derive(Deserialize)]
pub(crate) struct SearchArgs {
    pub(crate) q: String,
    pub(crate) sections: Option<Vec<String>>,
    pub(crate) limit: Option<i64>,
    /// 할 일 · 메모 · Run · 대화를 이 workspace 의 것만. 비우면 모두.
    pub(crate) workspace: Option<String>,
}

pub(crate) fn date(s: Option<&str>) -> AppResult<NaiveDate> {
    match s.filter(|s| !s.trim().is_empty()) {
        Some(s) => parse_day(s),
        None => Ok(today_kst()),
    }
}

/// People 에 있는 사람만 담당으로 둔다 (`@` 는 떼고 맞춘다). 빈 값은 담당을 지운다는 뜻의 빈 문자열.
pub(crate) fn assignee_handle(ctx: &Ctx, raw: &str) -> AppResult<String> {
    let want = raw.trim().trim_start_matches('@');
    if want.is_empty() {
        return Ok(String::new());
    }
    let cfg = ctx.config();
    let found = cfg
        .people
        .iter()
        .find(|p| p.handle.trim_start_matches('@') == want);
    found.map(|p| p.handle.clone()).ok_or_else(|| {
        AppError::invalid(format!("unknown person: {want}")).keyed(
            "server.error.unknown_person",
            "name",
            want,
        )
    })
}

/// 담당자 · 기한 · 프로젝트 중 바뀐 것의 앞뒤 값 (활동 기록용).
pub(crate) fn changes(before: &tasks::Item, after: &tasks::Item) -> Value {
    let who = |i: &tasks::Item| i.meta.get("assignee").cloned().unwrap_or(Value::Null);
    let pairs = [
        ("assignee", who(before), who(after)),
        ("due", json!(before.due), json!(after.due)),
        ("project", json!(before.project), json!(after.project)),
    ];
    let changed = pairs
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(k, from, to)| (k.to_string(), json!({"from": from, "to": to})));
    Value::Object(changed.collect())
}

/// 만들기 (RPC `app.capture` · MCP `capture` 공용).
pub(crate) async fn capture(ctx: &Ctx, a: CaptureArgs, source: &str) -> AppResult<tasks::Item> {
    let who = if source == "agent" {
        Who::agent()
    } else {
        a.via.who()
    };
    let kind = a.kind.unwrap_or_else(|| "task".into());
    if !matches!(kind.as_str(), "task" | "note") {
        return Err(AppError::invalid(format!("kind must be task|note: {kind}")));
    }
    let pool = ctx.app_sqlite()?;
    let mut meta = json!({});
    if let Some(h) = a.assignee.as_deref().filter(|_| kind == "task") {
        let handle = assignee_handle(ctx, h)?;
        if !handle.is_empty() {
            meta["assignee"] = json!(handle);
        }
    }
    let mut workspace = a.workspace.filter(|w| !w.trim().is_empty());
    let mut context = None;
    if let Some(c) = a.context_ref.as_deref().filter(|s| !s.is_empty()) {
        let target = tasks::resolve(pool, c).await?;
        meta["task_id"] = json!(target.id);
        context = (kind == "note").then(|| target.id.clone());
        workspace.get_or_insert(target.workspace);
    }
    let workspace = workspace_or_default(ctx, workspace);
    let due = a
        .due
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(parse_day)
        .transpose()?;
    let project = a.project.filter(|p| !p.is_empty());
    let project = project.map(|p| project_ref(ctx, &workspace, p));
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
            project,
            due,
            tags: a.tags.unwrap_or_default(),
            meta: Some(meta),
            tidy: tidy::wanted(&who).then_some(a.typed),
            kind: Some(kind),
            ..Default::default()
        },
    )
    .await?;
    activity::record(pool, &it.id, "create", &who, json!({})).await?;
    if let Some(task) = context {
        let detail = json!({"memo": it.r#ref(), "title": it.title});
        activity::record(pool, &task, "memo", &who, detail).await?;
    }
    ctx.events.changed("tasks");
    Ok(it)
}

pub(crate) async fn decide_ref(ctx: &Ctx, a: DecideArgs, who: &Who) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let id = parse_ref(&a.r)?;
    let until = a
        .until
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(parse_day)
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
    activity::record(
        pool,
        &id,
        "decide",
        who,
        json!({"action": a.action, "until": a.until}),
    )
    .await?;
    ctx.events.changed("tasks");
    Ok(json!({"item": it.to_json(), "decision": d}))
}

pub(crate) fn scrum_heads(ctx: &Ctx) -> board::ScrumHeads {
    board::ScrumHeads::translated(|key| ctx.t(key, &Default::default()))
}

pub(crate) async fn today(ctx: &Ctx, workspace: Option<String>) -> AppResult<board::Today> {
    let me = ctx.config().me().map(|p| p.handle.clone());
    let heads = scrum_heads(ctx);
    let pool = ctx.app_sqlite()?;
    let day = today_kst();
    let ws = workspace_or_default(ctx, workspace);
    let (mut t, mut saved) = pool
        .read(move |c| {
            Ok((
                board::today(c, Some(&ws), day, me.as_deref(), &heads)?,
                scrum::saved_on(c, day)?,
            ))
        })
        .await?;
    // 손으로 고친 스크럼이 있으면 그것을 보인다.
    let h = my_handle(ctx);
    if let Some(s) = saved.remove(&(h.clone(), "morning".into())) {
        t.scrum.morning = s;
    }
    if let Some(s) = saved.remove(&(h, "evening".into())) {
        t.scrum.evening = s;
    }
    Ok(t)
}

pub(crate) async fn finish_ref(ctx: &Ctx, a: FinishArgs) -> AppResult<finish::Finished> {
    let dm = ctx.config().outputs.slack_dm_user.clone();
    let (pool, id) = (ctx.app_sqlite()?, parse_ref(&a.r)?);
    let f = finish::finish(pool, dm.as_deref(), &id, a.note.as_deref()).await?;
    activity::record(pool, &id, "finish", &a.via.who(), json!({})).await?;
    finished(ctx, &f);
    Ok(f)
}

fn finished(ctx: &Ctx, f: &finish::Finished) {
    ctx.events.changed("tasks");
    if !f.outputs.is_empty() {
        ctx.events.changed("outputs");
    }
}

/// 진행 보고 (RPC `app.report` · MCP `report` 공용).
pub(crate) async fn report_ref(ctx: &Ctx, a: ReportArgs, who: &Who) -> AppResult<finish::Finished> {
    let dm = ctx.config().outputs.slack_dm_user.clone();
    let (pool, id) = (ctx.app_sqlite()?, parse_ref(&a.r)?);
    let f = finish::report(pool, dm.as_deref(), &id, &a.kind, &a.text).await?;
    activity::record(pool, &id, "report", who, json!({"kind": a.kind})).await?;
    finished(ctx, &f);
    Ok(f)
}

pub(crate) async fn timeline(ctx: &Ctx, a: TimelineArgs) -> AppResult<Value> {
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
        ctx.app_sqlite()?,
        parse_day(&a.from)?,
        parse_day(&a.to)?,
        person.as_ref(),
        only_workspace(a.workspace),
    )
    .await
}

pub(crate) async fn scrum_save(ctx: &Ctx, a: ScrumSaveArgs) -> AppResult<Value> {
    let handle = a
        .handle
        .as_deref()
        .filter(|h| !h.trim().is_empty())
        .map(scrum::norm_handle)
        .unwrap_or_else(|| my_handle(ctx));
    let saved = scrum::save(ctx.app_sqlite()?, &handle, &a.kind, today_kst(), &a.text).await?;
    ctx.events.changed("scrum");
    Ok(json!({"ok": true, "saved": saved, "handle": handle, "kind": a.kind}))
}

/// 화면의 workspace 고르기 목록. 설정에 없으면 할 일이 들어가는 `default` 하나.
pub(crate) fn workspaces(ctx: &Ctx) -> Value {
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
