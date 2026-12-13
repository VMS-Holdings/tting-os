//! Run 상태 머신·run_* MCP·Work Delegation MCP·스케줄러·Preview 코멘트.

pub mod bulk;
mod handoffs;
pub mod jobs;
pub mod merge;
pub mod model;
mod preview;
pub mod recur;
pub mod rules;
pub mod schedules;
pub mod service;
mod tools;
pub mod triggers;
mod work;
pub mod workspace;

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

pub use model::{NewRun, Run};
pub use service::{Driver, service};

/// 앱이 켜질 때 한 번, 그 뒤 1시간마다 (02 §1-1).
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
    text: String,
}
#[derive(Deserialize)]
struct CommentArgs {
    run: String,
    anchor: Option<String>,
    quote: Option<String>,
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
    let r = model::get(ctx.app()?, id).await?;
    let mut v = r.to_json();
    v["messages"] = match &r.session_id {
        Some(s) => json!(tting_os_chat::store::messages(ctx.app()?, s, None, 500).await?),
        None => json!([]),
    };
    v["busy"] = json!(
        r.session_id
            .as_deref()
            .is_some_and(|s| tting_os_chat::engine(ctx).is_busy(s))
    );
    Ok(v)
}

async fn list_runs(ctx: &Arc<Ctx>, f: &model::ListFilter) -> AppResult<Value> {
    let items: Vec<Value> = model::list(ctx.app()?, f)
        .await?
        .iter()
        .map(Run::to_json)
        .collect();
    Ok(json!({"items": items}))
}

async fn start_run(ctx: &Arc<Ctx>, a: StartArgs) -> AppResult<Value> {
    let run = service(ctx)
        .request(NewRun {
            task_id: tting_os_base::refs::parse_ref(&a.task)?,
            note: a.note,
            role: a.role.filter(|x| !x.is_empty()),
            model: a.model.filter(|x| !x.is_empty()),
            origin: "app".into(),
            ..Default::default()
        })
        .await?;
    Ok(run.to_json())
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let _ = service(&ctx); // chat 엔진에 Run 세션 훅을 단다
    let mut r = Rpc::new();
    r.handle(&ctx, "runs.list", |c, f: model::ListFilter| async move {
        list_runs(&c, &f).await
    });
    r.handle(&ctx, "runs.get", |c, a: RunArgs| async move {
        run_detail(&c, &a.run).await
    });
    r.handle(&ctx, "runs.start", |c, a: StartArgs| async move {
        start_run(&c, a).await
    });
    r.handle(&ctx, "runs.reply", |c, a: ReplyArgs| async move {
        Ok(service(&c).reply(&a.run, &a.text).await?.to_json())
    });
    r.handle(&ctx, "runs.stop", |c, a: RunArgs| async move {
        Ok(service(&c).stop(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.restart", |c, a: RunArgs| async move {
        Ok(service(&c).restart(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.accept", |c, a: RunArgs| async move {
        Ok(service(&c).accept(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.discard", |c, a: RunArgs| async move {
        Ok(service(&c).discard(&a.run).await?.to_json())
    });
    r.handle(&ctx, "runs.restart_session", |c, a: RunArgs| async move {
        service(&c).restart_session(&a.run).await
    });
    r.handle(&ctx, "runs.seen", |c, a: RunArgs| async move {
        let seen = json!({"seen_at": chrono::Utc::now().to_rfc3339()});
        Ok(model::patch(c.app()?, &a.run, &seen).await?.to_json())
    });
    r.handle(&ctx, "preview.comments", |c, a: RunArgs| async move {
        Ok(json!({"items": preview::comments(&c, &a.run).await?}))
    });
    r.handle(&ctx, "preview.add", |c, a: CommentArgs| async move {
        preview::add(&c, &a.run, a.anchor.as_deref(), a.quote.as_deref(), &a.body).await
    });
    r.handle(&ctx, "preview.send", |c, a: RunArgs| async move {
        preview::send(&c, &a.run).await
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
        let items = sync_projects(&c, a.project.as_deref()).await;
        Ok(json!({"items": items}))
    });
    work::rpc(&ctx, &mut r);
    r
}

#[derive(Deserialize)]
struct SyncArgs {
    /// `'{workspace}/{project}'` 또는 workspace 이름. 비우면 전부.
    project: Option<String>,
}

/// 설정의 workspace · project 와 내려받은 상태 (02 §1-1).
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
                    json!({
                        "name": p.name,
                        "ref": format!("{}/{}", w.name, p.name),
                        "git": p.git,
                        "tting": p.tting,
                        "downloaded": main.join(".git").exists(),
                        "path": ctx.paths.project_dir(&w.name, &p.name),
                    })
                })
                .collect();
            json!({"name": w.name, "projects": projects})
        })
        .collect();
    json!({"items": items, "default": cfg.default_workspace()})
}

async fn sync_projects(ctx: &Ctx, only: Option<&str>) -> Vec<workspace::ProjectSync> {
    let out = workspace::sync_projects(
        &ctx.paths,
        &ctx.config(),
        &workspace::TtingDownloadNotYet,
        only.filter(|s| !s.is_empty()),
    )
    .await;
    ctx.events.emit("changed", json!({"scope": "projects"}));
    out
}

/// 앱 MCP(`/mcp`) 도구.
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
                            tracing::warn!(error = %e, "run: chat 이벤트 처리 실패");
                        }
                    });
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(n, "run: 이벤트 밀림")
                }
                Err(_) => break,
            }
        }
    });
    let s = svc.clone();
    tokio::spawn(async move {
        // MCP 가 뜬 뒤에 이어 간다
        tokio::time::sleep(Duration::from_secs(3)).await;
        match s.recover().await {
            Ok(n) if n > 0 => tracing::info!(n, "Run 재기동 복구"),
            Err(e) => tracing::warn!(error = %e, "Run 복구 실패"),
            _ => {}
        }
    });
    let s = svc;
    tting_os_runtime::every("runs.tick", Duration::from_secs(15), move || {
        let s = s.clone();
        async move { s.tick().await.map(|_| ()) }
    });
    let c = ctx.clone();
    tting_os_runtime::every("projects.sync", PROJECT_SYNC_EVERY, move || {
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
    tting_os_runtime::every("runs.schedules", Duration::from_secs(60), move || {
        let c = c.clone();
        async move { schedules::tick(&c, chrono::Utc::now()).await.map(|_| ()) }
    });
    let c = ctx.clone();
    tting_os_runtime::every("runs.jobs", Duration::from_secs(60), move || {
        let c = c.clone();
        async move { jobs::tick(&c, chrono::Utc::now()).await.map(|_| ()) }
    });
    // 자동 트리거 (runs.auto_triggers 가 켜졌을 때만 실제로 읽는다)
    let feed: Arc<dyn triggers::Feed> = Arc::new(triggers::HttpFeed::default());
    tting_os_runtime::every("runs.triggers", Duration::from_secs(60), move || {
        let c = ctx.clone();
        let f = feed.clone();
        async move {
            let r = triggers::tick(&c, f.as_ref(), chrono::Utc::now()).await?;
            if !r.queued.is_empty() {
                tracing::info!(n = r.queued.len(), "자동 트리거 Run");
            }
            Ok(())
        }
    });
}

/// Work Delegation MCP (`/mcp/work`) 9개 도구. `/mcp` 에도 같이 노출된다.
pub fn work_tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    work::tools(ctx, reg)
}

/// 로컬 REST `/api/v1/work/*`.
pub fn work_router(ctx: Arc<Ctx>) -> axum::Router {
    work::router(ctx)
}
