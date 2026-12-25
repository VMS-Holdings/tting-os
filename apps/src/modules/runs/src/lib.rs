//! Run 상태 머신·run_* MCP·Work Delegation MCP·스케줄러·Preview 코멘트.

mod bulk;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod follow;
mod handoffs;
mod jobs;
mod live;
mod merge;
pub mod model;
mod names;
mod past_roles;
mod preview;
mod projects;
pub mod prs;
mod recur;
mod rules;
mod schedules;
mod schema;
pub mod service;
mod tidy;
mod tools;
pub mod transfer;
mod triggers;
mod work;
mod workspace;
mod workspaces;

/// 통합 시험이 시각 · 가짜 피드를 넣어 바로 부르는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub mod bulk {
        pub use crate::bulk::{StartManyArgs, start_many};
    }
    pub mod jobs {
        pub use crate::jobs::{delete, history, list, run_now, save, tick};
    }
    pub mod names {
        pub use crate::names::{Job, LiveNamer, Namer, drain, max_chars};
    }
    pub use crate::recur::Recur;
    pub use crate::rules::MAX_RESUMES;
    pub mod schedules {
        pub use crate::schedules::{SaveArgs, save, tick};
    }
    pub mod tidy {
        pub use crate::tidy::{Answer, Draft, Heads, Job, Reference, Tidier, compose, drain, work};
    }
    pub mod triggers {
        pub use crate::triggers::{Feed, get_cursor, tick};
    }
}

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use live::{
    Detail as LiveDetail, Ended, Kind as LiveKind, Live, chatting as live_chats,
    details as live_details, ended as live_ended, entries as live_entries,
    interrupted as live_interrupted, next_scheduled, running_jobs,
};
pub use model::{NewRun, Run};
pub use past_roles::carry_past_roles;
pub use service::{Driver, TICKET_WAIT, service, service_with};
pub use workspaces::ensure_workspaces;

const KNOWLEDGE_ON_ACCEPT: i64 = 20;
/// 앱이 켜질 때 한 번, 그 뒤 1시간마다.
const PROJECT_SYNC_EVERY: Duration = Duration::from_secs(3600);

#[derive(Deserialize)]
struct RunArgs {
    run: String,
}
#[derive(Deserialize)]
struct StartArgs {
    task: String,
    note: String,
    role: Option<String>,
    model: Option<String>,
}
#[derive(Deserialize)]
struct ReplyArgs {
    run: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    files: Vec<String>,
}
#[derive(Deserialize)]
struct ModelArgs {
    run: String,
    model: String,
}
#[derive(Deserialize)]
struct NoteArgs {
    run: String,
    note: String,
}
#[derive(Deserialize)]
struct TaskArgs {
    task: String,
}
#[derive(Deserialize)]
struct EditArgs {
    id: String,
    body: String,
}
#[derive(Deserialize)]
struct IdArgs {
    id: String,
}
#[derive(Deserialize)]
struct MergeArgs {
    keep: String,
    merge: Vec<String>,
}

/// `runs.get` — Run + 세션 메시지.
async fn run_detail(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let r = model::get(ctx.app_sqlite()?, id).await?;
    let mut v = r.to_json();
    v["messages"] = match &r.session_id {
        Some(s) => {
            json!(tting_task_manager_chat::store::messages(ctx.app_sqlite()?, s, None, 500).await?)
        }
        None => json!([]),
    };
    v["busy"] = json!(
        r.session_id
            .as_deref()
            .is_some_and(|s| tting_task_manager_chat::engine(ctx).is_busy(s))
    );
    Ok(v)
}

async fn list_runs(ctx: &Arc<Ctx>, f: &model::ListFilter) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let runs = model::list(pool, f).await?;
    let ids: Vec<String> = runs.iter().map(|r| r.task_id.clone()).collect();
    let tasks = tting_task_manager_app::tasks::briefs(pool, ids).await?;
    let asking = live::asking(ctx);
    let sessions = runs.iter().filter_map(|r| r.session_id.clone()).collect();
    let contexts = tting_task_manager_chat::store::context_sizes(pool, sessions).await?;
    let items: Vec<Value> = runs
        .iter()
        .map(|r| {
            let mut v = r.to_json();
            let context = r.session_id.as_ref().and_then(|s| contexts.get(s));
            v["context"] =
                json!(context.map(|(tokens, max)| json!({"tokens": tokens, "max": max})));
            let (title, status) = tasks.get(&r.task_id).cloned().unzip();
            v["task_title"] = json!(title);
            v["task_status"] = json!(status);
            let asks = r.session_id.as_ref().is_some_and(|s| asking.contains(s));
            v["live"] = json!(LiveKind::of_run(
                &r.state,
                r.waiting_for.as_deref(),
                r.pending_result,
                asks
            ));
            v
        })
        .collect();
    Ok(json!({"items": items}))
}

async fn start_run(ctx: &Arc<Ctx>, a: StartArgs) -> AppResult<Value> {
    let run = service(ctx)
        .request(NewRun {
            task_id: tting_task_manager_base::refs::parse_ref(&a.task)?,
            note: a.note,
            role: a.role.filter(|x| !x.is_empty()),
            model: a.model.filter(|x| !x.is_empty()),
            origin: "app".into(),
            ..Default::default()
        })
        .await?;
    Ok(run.to_json())
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let _ = service(&ctx); // chat 엔진에 Run 세션 훅을 단다
    let mut r = Rpc::new();
    r.handle(&ctx, "runs.list", |c, f: model::ListFilter| async move {
        list_runs(&c, &f).await
    });
    r.handle(&ctx, "runs.live", |c, a: live::LiveArgs| async move {
        live::live(&c, a.workspace).await
    });
    r.handle(&ctx, "runs.get", |c, a: RunArgs| async move {
        run_detail(&c, &a.run).await
    });
    r.handle(&ctx, "runs.read_prs", |c, a: TaskArgs| async move {
        prs::refresh(&c, &a.task).await
    });
    r.handle(&ctx, "runs.start", |c, a: StartArgs| async move {
        start_run(&c, a).await
    });
    r.handle(&ctx, "runs.reply", |c, a: ReplyArgs| async move {
        let run = service(&c).reply_with(&a.run, &a.text, &a.files).await?;
        Ok(run.to_json())
    });
    r.handle(&ctx, "runs.set_model", |c, a: ModelArgs| async move {
        Ok(service(&c).set_model(&a.run, &a.model).await?.to_json())
    });
    r.handle(&ctx, "runs.set_note", |c, a: NoteArgs| async move {
        Ok(service(&c).set_note(&a.run, &a.note).await?.to_json())
    });
    r.handle(&ctx, "runs.stop", |c, a: RunArgs| async move {
        Ok(service(&c).stop(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.restart", |c, a: RunArgs| async move {
        Ok(service(&c).restart(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.accept", |c, a: RunArgs| async move {
        let run = service(&c).accept(&a.run).await?;
        // 받아들인 Run 의 지식은 다음 주기를 기다리지 않고 저장한다 (모델을 부를 수 있어 답은 먼저 보낸다)
        tokio::spawn(async move {
            if let Err(e) = tting_task_manager_knowledge::save_ready(&c, KNOWLEDGE_ON_ACCEPT).await
            {
                tracing::debug!(error = %e, "saving run knowledge skipped");
            }
        });
        Ok(run.to_json())
    });
    r.handle(&ctx, "runs.discard", |c, a: RunArgs| async move {
        Ok(service(&c).discard(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.delete", |c, a: RunArgs| async move {
        service(&c).delete(&a.run).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "runs.undelete", |c, a: RunArgs| async move {
        Ok(service(&c).undelete(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.restart_session", |c, a: RunArgs| async move {
        service(&c).restart_session(&a.run).await
    });
    r.handle(&ctx, "runs.seen", |c, a: RunArgs| async move {
        let pool = c.app_sqlite()?;
        let seen = json!({"seen_at": chrono::Utc::now().to_rfc3339()});
        let before = model::get(pool, &a.run).await?;
        let run = model::patch(pool, &a.run, &seen).await?;
        // 끝난 것을 처음 봤을 때만 작업 현황을 다시 읽게 한다
        if before
            .finished_at
            .is_some_and(|f| before.seen_at.is_none_or(|s| s < f))
        {
            c.events.changed("runs");
        }
        Ok(run.to_json())
    });
    r.handle(&ctx, "preview.list", |c, a: TaskArgs| async move {
        preview::list(&c, &a.task).await
    });
    r.handle(&ctx, "preview.get", |c, a: IdArgs| async move {
        preview::content(&c, &a.id).await
    });
    r.handle(&ctx, "preview.file", |c, a: IdArgs| async move {
        preview::file(&c, &a.id).await
    });
    r.handle(&ctx, "preview.path", |c, a: IdArgs| async move {
        preview::path(&c, &a.id).await
    });
    r.handle(
        &ctx,
        "preview.comments",
        |c, a: preview::CommentsArgs| async move { preview::comments(&c, &a).await },
    );
    r.handle(&ctx, "preview.add", |c, a: preview::AddArgs| async move {
        preview::add(&c, a).await
    });
    r.handle(&ctx, "preview.edit", |c, a: EditArgs| async move {
        preview::edit(&c, &a.id, &a.body).await
    });
    r.handle(&ctx, "preview.remove", |c, a: IdArgs| async move {
        preview::remove(&c, &a.id).await
    });
    r.handle(&ctx, "preview.hide", |c, a: IdArgs| async move {
        preview::set_hidden(&c, &a.id, true).await
    });
    r.handle(&ctx, "preview.show", |c, a: IdArgs| async move {
        preview::set_hidden(&c, &a.id, false).await
    });
    r.handle(&ctx, "preview.send", |c, a: preview::SendArgs| async move {
        preview::send(&c, a).await
    });
    r.handle(&ctx, "preview.html", |c, a: RunArgs| async move {
        preview::html(&c, &a.run).await
    });
    r.handle(&ctx, "schedules.list", |c, _: NoArgs| async move {
        let items: Vec<Value> = schedules::list(&c)
            .await?
            .iter()
            .map(|s| s.view())
            .collect();
        Ok(json!({"items": items}))
    });
    r.handle(
        &ctx,
        "schedules.save",
        |c, a: schedules::SaveArgs| async move { Ok(schedules::save(&c, a).await?.view()) },
    );
    r.handle(&ctx, "schedules.delete", |c, a: IdArgs| async move {
        schedules::delete(&c, &a.id).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(
        &ctx,
        "runs.start_many",
        |c, a: bulk::StartManyArgs| async move { bulk::start_many(&c, a).await },
    );
    r.handle(&ctx, "jobs.list", |c, _: NoArgs| async move {
        Ok(json!({"items": jobs::list(&c).await?}))
    });
    r.handle(&ctx, "jobs.save", |c, a: jobs::SaveArgs| async move {
        jobs::save(&c, a).await
    });
    r.handle(&ctx, "jobs.delete", |c, a: IdArgs| async move {
        jobs::delete(&c, &a.id).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "jobs.run_now", |c, a: IdArgs| async move {
        Ok(json!(jobs::run_now(&c, &a.id).await?))
    });
    r.handle(&ctx, "jobs.seen", |c, a: IdArgs| async move {
        jobs::mark_seen(&c, &a.id).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "jobs.history", |c, a: jobs::HistoryArgs| async move {
        Ok(json!({"items": jobs::history(&c, &a.id, a.limit).await?}))
    });
    r.handle(&ctx, "app.merge", |c, a: MergeArgs| async move {
        merge::merge(&c, &a.keep, &a.merge).await
    });
    r.handle(&ctx, "projects.list", |c, _: NoArgs| async move {
        Ok(projects_view(&c))
    });
    r.handle(&ctx, "projects.sync", |c, a: SyncArgs| async move {
        if let Some(p) = a.project.as_deref() {
            projects::forget_failure(&c.paths, p);
        }
        let items = sync_projects(&c, a.project.as_deref()).await;
        Ok(json!({"items": items}))
    });
    r.handle(
        &ctx,
        "projects.create",
        |c, a: projects::CreateArgs| async move { projects::create(&c, a).await },
    );
    r.handle(
        &ctx,
        "projects.rename",
        |c, a: projects::RenameArgs| async move { projects::rename(&c, &a.project, &a.name).await },
    );
    r.handle(
        &ctx,
        "projects.delete",
        |c, a: projects::ProjectArgs| async move { projects::delete(&c, &a.project).await },
    );
    r.handle(&ctx, "workspaces.info", |c, _: NoArgs| async move {
        workspaces::info(&c).await
    });
    r.handle(
        &ctx,
        "workspaces.create",
        |c, a: workspaces::NameArgs| async move { workspaces::create(&c, &a.name).await },
    );
    r.handle(
        &ctx,
        "workspaces.rename",
        |c, a: workspaces::RenameArgs| async move { workspaces::rename(&c, &a.name, &a.to).await },
    );
    r.handle(
        &ctx,
        "workspaces.delete",
        |c, a: workspaces::NameArgs| async move { workspaces::delete(&c, &a.name).await },
    );
    r.handle(&ctx, "runs.place", |c, a: projects::PlaceArgs| async move {
        projects::place_of_ref(&c, &a.task, a.run.as_deref()).await
    });
    work::rpc(&ctx, &mut r);
    r
}

#[derive(Deserialize)]
struct SyncArgs {
    /// `'{workspace}/{project}'` 또는 workspace 이름. 비우면 전부.
    project: Option<String>,
}

/// 설정의 workspace · project 와 내려받은 상태.
fn projects_view(ctx: &Ctx) -> Value {
    let cfg = ctx.config();
    let items: Vec<Value> = cfg
        .workspaces
        .iter()
        .map(|w| {
            let projects: Vec<Value> = w
                .projects
                .iter()
                .map(|p| {
                    let main = ctx.paths.project_git_main(&w.name, &p.name);
                    let mut v = json!({
                        "name": p.name,
                        "ref": format!("{}/{}", w.name, p.name),
                        "git": p.git,
                        "tting": p.tting,
                        "downloaded": main.join(".git").exists(),
                        "path": ctx.paths.project_dir(&w.name, &p.name),
                    });
                    if let (Value::Object(v), Value::Object(st)) =
                        (&mut v, projects::status(&ctx.paths, &w.name, p))
                    {
                        v.extend(st);
                    }
                    v
                })
                .collect();
            json!({"name": w.name, "projects": projects})
        })
        .collect();
    json!({"items": items, "default": cfg.default_workspace()})
}

async fn sync_projects(ctx: &Ctx, only: Option<&str>) -> Vec<workspace::ProjectSync> {
    let out =
        workspace::sync_projects(&ctx.paths, &ctx.config(), only.filter(|s| !s.is_empty())).await;
    ctx.events.changed("projects");
    out
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::tools(ctx.clone(), reg)?;
    handoffs::register(ctx, reg)
}

/// 주기 루프: chat 이벤트 감시(nudge·실패), 기동 복구, 15초 tick, 1분 예약.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let svc = service(&ctx);
    let mut rx = ctx.events.subscribe();
    let s = svc.clone();
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ev) if ev.kind == "chat" => {
                    let s = s.clone();
                    tokio::spawn(async move {
                        if let Err(e) = s.on_chat_event(&ev.data).await {
                            tracing::warn!(error = %e, "handle chat event for run failed");
                        }
                    });
                }
                Ok(ev) if ev.kind == "run" => {
                    if let Err(e) = s.on_run_event(&ev.data).await {
                        tracing::warn!(error = %e, "clean up after a deleted run failed");
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(n, "run event receiver lagged")
                }
                Err(_) => break,
            }
        }
    });
    let s = svc;
    tokio::spawn(async move {
        let cut = s.interrupted().await;
        // 줄 선 Run 은 끊긴 것을 다 적은 뒤에 시작한다
        let t = s.clone();
        tting_task_manager_runtime::every("runs.tick", Duration::from_secs(15), move || {
            let s = t.clone();
            async move { s.tick().await.map(|_| ()) }
        });
        // MCP 가 뜬 뒤에 이어 간다
        tokio::time::sleep(Duration::from_secs(3)).await;
        let resumed = match cut {
            Ok(cut) => s.recover_all(cut).await,
            Err(e) => Err(e),
        };
        match resumed {
            Ok(n) if n > 0 => tracing::info!(n, "resumed runs after restart"),
            Err(e) => tracing::warn!(error = %e, "resume runs failed"),
            _ => {}
        }
    });
    let c = ctx.clone();
    tting_task_manager_runtime::every("projects.sync", PROJECT_SYNC_EVERY, move || {
        let c = c.clone();
        async move {
            for r in sync_projects(&c, None).await {
                if let Some(e) = r.error {
                    tracing::warn!(project = %r.project, error = %e, "project download failed");
                }
            }
            Ok(())
        }
    });
    let c = ctx.clone();
    tting_task_manager_runtime::every("runs.schedules", Duration::from_secs(60), move || {
        let c = c.clone();
        async move { schedules::tick(&c, chrono::Utc::now()).await.map(|_| ()) }
    });
    let c = ctx.clone();
    tting_task_manager_runtime::every("runs.jobs", Duration::from_secs(60), move || {
        let c = c.clone();
        async move { jobs::tick(&c, chrono::Utc::now()).await.map(|_| ()) }
    });
    tidy::spawn(ctx.clone());
    names::spawn(ctx.clone());
    // 자동 트리거 (runs.auto_triggers 가 켜졌을 때만 실제로 읽는다)
    let feed: Arc<dyn triggers::Feed> = Arc::new(triggers::HttpFeed::new(&ctx));
    tting_task_manager_runtime::every("runs.triggers", Duration::from_secs(60), move || {
        let c = ctx.clone();
        let f = feed.clone();
        async move {
            let r = triggers::tick(&c, f.as_ref(), chrono::Utc::now()).await?;
            if !r.queued.is_empty() {
                tracing::info!(n = r.queued.len(), "queued runs from auto triggers");
            }
            Ok(())
        }
    });
}

pub use jobs::list as prompt_jobs;
pub use schedules::{Schedule, list as schedules};
pub use work::work_tools;
