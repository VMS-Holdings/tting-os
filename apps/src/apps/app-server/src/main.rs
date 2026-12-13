//! tting-os 앱 서버 (127.0.0.1:7990, Settings → 고급에서 바꾼다).
//!
//! - `POST /agent/call` · `GET /agent/events` — 데스크톱 단일 진입점
//! - `POST /mcp` 앱 MCP · `/mcp/work` Work Delegation MCP · `/mcp/connect` 바깥 에이전트용 MCP (b05 §4-5)
//! - `/api/v1/health` · `/api/v1/work/*`
//! - `GET /oauth/callback` 계정 연결 콜백 · `POST /internal/call` 다른 프로세스용 토큰 (05 §4)

use std::sync::Arc;

use axum::Router;
use tting_os_mcp::{ToolRegistry, mcp_router};
use tting_os_runtime::{Ctx, Needs};
use tting_os_server_kit::{NoArgs, Rpc, events_route, health_route, local_only, rpc_route};

const APP_TOOL_SKILLS: [&str; 4] = [
    "app-sessions/app-mcp-tools-tasks",
    "app-sessions/app-mcp-tools-runs",
    "app-sessions/app-mcp-tools-knowledge",
    "app-sessions/app-mcp-tools-outputs",
];
const WORK_TOOL_SKILLS: [&str; 1] = ["app-sessions/work-mcp-tools"];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tting_os_server_kit::init_tracing("tting-os-app-server");
    let ctx = Ctx::boot(Needs {
        app: true,
        memory: false,
        kg: true,
    })
    .await?;

    let rpc = Arc::new(build_rpc(&ctx));
    let (app_tools, work_tools) = build_tools(&ctx)?;
    let mut connect_tools = ToolRegistry::new("tting-os-connect", &[]);
    tting_os_connect::tools(ctx.clone(), &mut connect_tools)?;
    spawn_loops(&ctx);

    let guarded = Router::new()
        .nest("/mcp/work", mcp_router(Arc::new(work_tools)))
        .nest("/mcp/connect", mcp_router(Arc::new(connect_tools)))
        .nest("/mcp", mcp_router(Arc::new(app_tools)))
        .merge(rpc_route(rpc))
        .merge(events_route(ctx.events.clone()))
        .merge(tting_os_runs::work_router(ctx.clone()))
        .merge(tting_os_accounts::router(ctx.clone()))
        .merge(tting_os_plugins::router(ctx.clone()))
        .layer(axum::middleware::from_fn(local_only));
    let router = Router::new()
        .merge(health_route("app", ctx.app_db.is_some()))
        .merge(guarded);

    let port = tting_os_base::ports::env_port("TTING_OS_APP_PORT", ctx.config().ports.app);
    tting_os_server_kit::serve(router, port).await?;
    tting_os_plugins::shutdown(&ctx).await;
    Ok(())
}

fn build_rpc(ctx: &Arc<Ctx>) -> Rpc {
    let mut rpc = Rpc::new();
    rpc.merge(tting_os_settings::rpc(ctx.clone()))
        .merge(tting_os_accounts::rpc(ctx.clone()))
        .merge(tting_os_tting::rpc(ctx.clone()))
        .merge(tting_os_market::rpc(ctx.clone()))
        .merge(tting_os_app::rpc(ctx.clone()))
        .merge(tting_os_chat::rpc(ctx.clone()))
        .merge(tting_os_runs::rpc(ctx.clone()))
        .merge(tting_os_knowledge::rpc(ctx.clone()))
        .merge(tting_os_search::rpc(ctx.clone()))
        .merge(tting_os_vault::rpc(ctx.clone()))
        .merge(tting_os_outputs::rpc(ctx.clone()))
        .merge(tting_os_watch::rpc(ctx.clone()))
        .merge(tting_os_doctor::rpc(ctx.clone()))
        .merge(tting_os_eval::rpc(ctx.clone()))
        .merge(tting_os_plugins::rpc(ctx.clone()));
    let catalog = ctx.i18n.clone();
    rpc.set_translator(Arc::new(move |lang, key, vars| {
        let vars: tting_os_i18n::Vars = vars.clone().into_iter().collect();
        catalog.t(lang, key, &vars)
    }));
    let names: Vec<String> = rpc.names().iter().map(|s| s.to_string()).collect();
    rpc.handle(&names, "system.methods", |names, _: NoArgs| async move {
        Ok(names)
    });
    rpc
}

fn build_tools(ctx: &Arc<Ctx>) -> anyhow::Result<(ToolRegistry, ToolRegistry)> {
    let mut work = ToolRegistry::new("tting-os-work", &WORK_TOOL_SKILLS);
    tting_os_runs::work_tools(ctx.clone(), &mut work)?;

    let mut app = ToolRegistry::new("tting-os", &APP_TOOL_SKILLS);
    tting_os_app::tools(ctx.clone(), &mut app)?;
    tting_os_chat::tools(ctx.clone(), &mut app)?;
    tting_os_runs::tools(ctx.clone(), &mut app)?;
    tting_os_knowledge::tools(ctx.clone(), &mut app)?;
    tting_os_search::tools(ctx.clone(), &mut app)?;
    tting_os_vault::tools(ctx.clone(), &mut app)?;
    tting_os_outputs::tools(ctx.clone(), &mut app)?;
    tting_os_watch::tools(ctx.clone(), &mut app)?;
    tting_os_doctor::tools(ctx.clone(), &mut app)?;
    tting_os_eval::tools(ctx.clone(), &mut app)?;
    app.extend_from(&work)?;
    tracing::info!(
        app = app.tools().len(),
        work = work.tools().len(),
        "mcp tools"
    );
    Ok((app, work))
}

fn spawn_loops(ctx: &Arc<Ctx>) {
    tting_os_accounts::spawn_loops(ctx.clone());
    tting_os_market::spawn_loops(ctx.clone());
    tting_os_app::spawn_loops(ctx.clone());
    tting_os_chat::spawn_loops(ctx.clone());
    tting_os_runs::spawn_loops(ctx.clone());
    tting_os_knowledge::spawn_loops(ctx.clone());
    tting_os_search::spawn_loops(ctx.clone());
    tting_os_vault::spawn_loops(ctx.clone());
    tting_os_outputs::spawn_loops(ctx.clone());
    tting_os_watch::spawn_loops(ctx.clone());
    tting_os_doctor::spawn_loops(ctx.clone());
    tting_os_eval::spawn_loops(ctx.clone());
    tting_os_plugins::spawn_loops(ctx.clone());
}
