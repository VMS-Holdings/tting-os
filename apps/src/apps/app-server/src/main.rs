//! tting-task-manager 앱 서버: 데스크톱 `/agent/*` · MCP `/mcp` · `/mcp/work` · `/mcp/connect` · 읽기 전용 `/mcp/memory` · Slack `/mcp/slack` · Figma `/mcp/figma` · 플러그인마다 `/mcp/plugins/<id>` · 계정 연결 · 플러그인 · 수집 · 정리.

mod find;
mod live;
mod today;
#[cfg(test)]
mod tools_tests;

use std::sync::Arc;

use axum::Router;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::ports::MEMORY_MCP_PATH;
use tting_task_manager_config::Paths;
use tting_task_manager_mcp::{ToolRegistry, mcp_router};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{
    Rpc, events_route, health_route, internal_route, local_only, rpc_route,
};

const APP_TOOL_SKILLS: [&str; 13] = [
    "app-sessions/app-mcp-tools-accounts",
    "app-sessions/app-mcp-tools-tasks",
    "app-sessions/app-mcp-tools-runs",
    "app-sessions/app-mcp-tools-chat",
    "app-sessions/app-mcp-tools-knowledge",
    "app-sessions/app-mcp-tools-outputs",
    "app-sessions/app-mcp-tools-calendar",
    "app-sessions/app-mcp-tools-screen",
    "app-sessions/app-mcp-tools-feedback",
    MESSENGER_TOOL_SKILL,
    SHARED_TOOL_SKILL,
    DATA_TOOL_SKILL,
    USAGE_TOOL_SKILL,
];
const WORK_TOOL_SKILLS: [&str; 1] = ["app-sessions/work-mcp-tools"];
const MEMORY_TOOL_SKILLS: [&str; 1] = [MEMORY_TOOL_SKILL];
const CONNECT_TOOL_SKILLS: [&str; 10] = [
    "app-sessions/connect-mcp-tools",
    "app-sessions/app-mcp-tools-accounts",
    "app-sessions/app-mcp-tools-knowledge",
    "app-sessions/app-mcp-tools-outputs",
    "app-sessions/app-mcp-tools-calendar",
    MEMORY_TOOL_SKILL,
    SHARED_TOOL_SKILL,
    MESSENGER_TOOL_SKILL,
    DATA_TOOL_SKILL,
    USAGE_TOOL_SKILL,
];
const USAGE_TOOL_SKILL: &str = "app-sessions/usage-mcp-tools";
const MESSENGER_TOOL_SKILL: &str = "app-sessions/messenger-mcp-tools";
const DATA_TOOL_SKILL: &str = "app-sessions/data-mcp-tools";
const MEMORY_TOOL_SKILL: &str = "app-sessions/memory-mcp-tools";
const SHARED_TOOL_SKILL: &str = "app-sessions/shared-mcp-tools";
const SLACK_TOOL_SKILLS: [&str; 1] = ["app-sessions/slack-mcp-tools"];
const FIGMA_TOOL_SKILLS: [&str; 1] = ["app-sessions/figma-mcp-tools"];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tting_task_manager_platform::sandbox::run_launcher_if_requested();
    take_no_arguments();
    tting_task_manager_server_kit::read_screen_token();
    let paths = Paths::from_env();
    tting_task_manager_server_kit::init_tracing(
        "tting-task-manager-app-server",
        Some(&paths.logs_dir()),
    );
    paths.ensure()?;
    let config = tting_task_manager_config::load(&paths)?;
    // DB 를 여는 것은 새 구조로 옮기는 것이기도 하다. 다른 서버가 돌고 있으면 그 DB 를 건드리기 전에 끝낸다
    let listener = tting_task_manager_server_kit::bind(config.ports.app_port()).await?;
    let ctx = Ctx::boot(paths, config).await;
    tting_task_manager_model::catalog::init(&ctx.paths.data_dir());

    tting_task_manager_app::notices::install(&ctx);
    tting_task_manager_accounts::boot(&ctx).await;
    tting_task_manager_outputs::boot(&ctx).await;
    tting_task_manager_store::boot(&ctx).await;
    let rpc = Arc::new(build_rpc(&ctx));
    ctx.set_rpc(&rpc);
    tting_task_manager_plugins::bind_app_rpc(&ctx, &rpc);
    let (app_tools, work_tools) = build_tools(&ctx, &rpc)?;
    let mut memory_tools = ToolRegistry::new("tting-task-manager-memory", &MEMORY_TOOL_SKILLS)
        .read_only()
        .on_result(tting_task_manager_accounts::names::hook(&ctx));
    tting_task_manager_store::memory_tools(ctx.clone(), &mut memory_tools)?;
    let connect_tools = build_connect_tools(&ctx, &rpc)?;
    let slack_tools = build_slack_tools(&ctx)?;
    let figma_tools = build_figma_tools(&ctx)?;
    ctx.skills.follow_bundle();
    if let Err(e) = tting_task_manager_runs::carry_past_roles(&ctx).await {
        tracing::warn!(error = %e, "carry over past roles failed");
    }
    let cut_off = tting_task_manager_chat::boot(&ctx).await;
    spawn_loops(&ctx, &rpc, cut_off);
    tting_task_manager_chat::go_on(&ctx).await;

    let guarded = Router::new()
        .nest("/mcp/work", mcp_router(Arc::new(work_tools)))
        .nest(
            tting_task_manager_skillhub::MCP_PATH,
            mcp_router(Arc::new(connect_tools)),
        )
        .nest(MEMORY_MCP_PATH, mcp_router(Arc::new(memory_tools)))
        .nest(
            tting_task_manager_slack::MCP_PATH,
            mcp_router(Arc::new(slack_tools)),
        )
        .nest(
            tting_task_manager_figma::MCP_PATH,
            mcp_router(Arc::new(figma_tools)),
        )
        .nest(
            tting_task_manager_runtime::PLUGIN_MCP_PATH,
            tting_task_manager_plugins::mcp_router(&ctx),
        )
        .nest("/mcp", mcp_router(Arc::new(app_tools)))
        .merge(rpc_route(rpc))
        .merge(events_route(ctx.events.clone()))
        .merge(internal_route(Arc::new(internal_rpc(&ctx))))
        .merge(tting_task_manager_accounts::router(ctx.clone()))
        .merge(tting_task_manager_plugins::router(ctx.clone()))
        .layer(axum::middleware::from_fn(local_only));
    let router = Router::new()
        .merge(health_route("app", ctx.stores.app.is_some()))
        .merge(guarded);

    tting_task_manager_server_kit::serve(router, listener).await?;
    tting_task_manager_usage::shutdown(&ctx).await;
    tting_task_manager_plugins::shutdown(&ctx).await;
    Ok(())
}

/// 인자로 정하는 것이 없다. `--help` 를 붙여 본 것만으로 서버가 켜지지 않게 한다.
fn take_no_arguments() {
    let Some(arg) = std::env::args_os().nth(1) else {
        return;
    };
    let usage = format!(
        "tting-task-manager-app-server {}\n\n\
         Starts the local server the tting-task-manager app talks to. It takes no arguments.\n\n\
         Environment:\n  \
         TTING_HOME                   data folder (default: ~/.tting)\n  \
         TTING_TASK_MANAGER_APP_PORT  port on 127.0.0.1",
        tting_task_manager_base::VERSION
    );
    if arg == "--help" || arg == "-h" {
        println!("{usage}");
        std::process::exit(0);
    }
    eprintln!("unknown argument: {}\n\n{usage}", arg.to_string_lossy());
    std::process::exit(2);
}

fn build_rpc(ctx: &Arc<Ctx>) -> Rpc {
    let mut rpc = Rpc::new();
    rpc.merge(tting_task_manager_settings::rpc(ctx.clone()))
        .merge(tting_task_manager_accounts::rpc(ctx.clone()))
        .merge(tting_task_manager_calendar::rpc(ctx.clone()))
        .merge(tting_task_manager_tting::rpc(ctx.clone()))
        .merge(tting_task_manager_market::rpc(ctx.clone()))
        .merge(tting_task_manager_skillhub::rpc(ctx.clone()))
        .merge(tting_task_manager_lab::rpc(ctx.clone()))
        .merge(tting_task_manager_assistant::rpc(ctx.clone()))
        .merge(tting_task_manager_remote::rpc(ctx.clone()))
        .merge(tting_task_manager_usage::rpc(ctx.clone()))
        .merge(tting_task_manager_exchange::rpc(ctx.clone()))
        .merge(tting_task_manager_app::rpc(ctx.clone()))
        .merge(tting_task_manager_app::notices::rpc(ctx.clone()))
        .merge(tting_task_manager_chat::rpc(ctx.clone()))
        .merge(tting_task_manager_runs::rpc(ctx.clone()))
        .merge(tting_task_manager_knowledge::rpc(ctx.clone()))
        .merge(tting_task_manager_vault::rpc(ctx.clone()))
        .merge(tting_task_manager_note::rpc(ctx.clone()))
        .merge(tting_task_manager_outputs::rpc(ctx.clone()))
        .merge(tting_task_manager_watch::rpc(ctx.clone()))
        .merge(tting_task_manager_task_mcp::rpc(ctx.clone()))
        .merge(tting_task_manager_doctor::rpc(ctx.clone()))
        .merge(tting_task_manager_eval::rpc(ctx.clone()))
        .merge(tting_task_manager_plugins::rpc(ctx.clone()))
        .merge(find::rpc(ctx.clone()))
        .merge(live::rpc(ctx.clone()))
        .merge(today::rpc(ctx.clone()))
        .merge(tting_task_manager_store::memory_rpc(ctx.clone()))
        .merge(tting_task_manager_collect::rpc(ctx.clone()))
        .merge(tting_task_manager_enrich::rpc(ctx.clone()));
    let catalog = ctx.i18n.clone();
    rpc.set_translator(Arc::new(move |lang, key, vars| {
        let vars: tting_task_manager_i18n::Vars = vars.clone().into_iter().collect();
        catalog.t(lang, key, &vars)
    }));
    rpc.set_observer(tting_task_manager_usage::observer(ctx.clone()));
    rpc
}

fn internal_rpc(ctx: &Arc<Ctx>) -> Rpc {
    let mut rpc = Rpc::new();
    rpc.merge(tting_task_manager_accounts::internal_rpc(ctx.clone()))
        .merge(tting_task_manager_plugins::internal_rpc(ctx.clone()));
    rpc
}

/// 앱 안 대화와 바깥 에이전트가 같이 쓴다.
fn messenger_tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tting_task_manager_collect::messenger::tools(ctx, reg)?;
    tting_task_manager_outputs::messenger_tools(ctx, reg)
}

fn build_tools(ctx: &Arc<Ctx>, rpc: &Arc<Rpc>) -> anyhow::Result<(ToolRegistry, ToolRegistry)> {
    let mut work = ToolRegistry::new("tting-task-manager-work", &WORK_TOOL_SKILLS);
    tting_task_manager_runs::work_tools(ctx.clone(), rpc.clone(), &mut work)?;

    let mut app = ToolRegistry::new("tting-task-manager", &APP_TOOL_SKILLS)
        .on_result(tting_task_manager_accounts::names::hook(ctx));
    tting_task_manager_accounts::tools(ctx.clone(), &mut app)?;
    tting_task_manager_app::tools(ctx.clone(), &mut app)?;
    tting_task_manager_chat::tools(ctx.clone(), &mut app)?;
    tting_task_manager_runs::tools(ctx.clone(), &mut app)?;
    tting_task_manager_knowledge::tools(ctx.clone(), &mut app)?;
    tting_task_manager_outputs::tools(ctx.clone(), &mut app)?;
    messenger_tools(ctx, &mut app)?;
    tting_task_manager_outputs::feedback_tools(ctx, &mut app)?;
    tting_task_manager_calendar::tools(ctx.clone(), &mut app)?;
    tting_task_manager_assistant::tools(ctx.clone(), &mut app)?;
    tting_task_manager_exchange::tools(ctx.clone(), &mut app)?;
    tting_task_manager_skillhub::tools(ctx.clone(), &mut app)?;
    tting_task_manager_connect::shared_tools(ctx.clone(), rpc.clone(), &mut app)?;
    app.extend_from(&work)?;
    tracing::info!(
        app = app.tools().len(),
        work = work.tools().len(),
        "mcp tools"
    );
    Ok((app, work))
}

/// 앱 안 대화는 Slack 을 연결했을 때만 싣는다. 바깥 에이전트는 주소를 따로 더한다.
fn build_slack_tools(ctx: &Arc<Ctx>) -> anyhow::Result<ToolRegistry> {
    let mut reg = ToolRegistry::new(tting_task_manager_slack::MCP_NAME, &SLACK_TOOL_SKILLS)
        .on_result(tting_task_manager_accounts::names::hook(ctx));
    tting_task_manager_slack::tools(ctx, &mut reg)?;
    tting_task_manager_outputs::slack_tools(ctx, &mut reg)?;
    Ok(reg)
}

/// Slack 과 같이 연결했을 때만 싣는다.
fn build_figma_tools(ctx: &Arc<Ctx>) -> anyhow::Result<ToolRegistry> {
    let mut reg = ToolRegistry::new(tting_task_manager_figma::MCP_NAME, &FIGMA_TOOL_SKILLS)
        .on_result(tting_task_manager_accounts::names::hook(ctx));
    tting_task_manager_figma::tools(ctx, &mut reg)?;
    tting_task_manager_outputs::figma_tools(ctx, &mut reg)?;
    Ok(reg)
}

/// 바깥 에이전트용 도구. 앱 안 대화의 것 가운데 화면 · Run 안에서만 뜻이 있는 것과 `work_*` 는 뺀다.
fn build_connect_tools(ctx: &Arc<Ctx>, rpc: &Arc<Rpc>) -> anyhow::Result<ToolRegistry> {
    let mut reg = ToolRegistry::new(tting_task_manager_skillhub::MCP_NAME, &CONNECT_TOOL_SKILLS)
        .guide(tting_task_manager_connect::guide(ctx))
        .on_result(tting_task_manager_accounts::names::hook(ctx))
        .on_call(tting_task_manager_skillhub::on_call(ctx.clone()));
    tting_task_manager_connect::tools(ctx.clone(), rpc.clone(), &mut reg)?;
    tting_task_manager_connect::shared_tools(ctx.clone(), rpc.clone(), &mut reg)?;
    tting_task_manager_accounts::tools(ctx.clone(), &mut reg)?;
    tting_task_manager_knowledge::tools(ctx.clone(), &mut reg)?;
    tting_task_manager_store::memory_tools(ctx.clone(), &mut reg)?;
    tting_task_manager_calendar::tools(ctx.clone(), &mut reg)?;
    tting_task_manager_outputs::tools(ctx.clone(), &mut reg)?;
    messenger_tools(ctx, &mut reg)?;
    tting_task_manager_exchange::tools(ctx.clone(), &mut reg)?;
    tting_task_manager_skillhub::tools(ctx.clone(), &mut reg)?;
    tting_task_manager_skillhub::record_tool(ctx.clone(), &mut reg)?;
    Ok(reg)
}

fn spawn_loops(ctx: &Arc<Ctx>, rpc: &Arc<Rpc>, cut_off: Vec<String>) {
    tting_task_manager_runtime::spawn_store_loops(ctx);
    tting_task_manager_accounts::spawn_loops(ctx.clone());
    tting_task_manager_tting::spawn_loops(ctx.clone());
    tting_task_manager_remote::spawn_loops(ctx.clone(), rpc.clone());
    tting_task_manager_usage::spawn_loops(ctx.clone());
    tting_task_manager_market::spawn_loops(ctx.clone());
    tting_task_manager_chat::spawn_loops(ctx.clone(), cut_off);
    tting_task_manager_runs::spawn_loops(ctx.clone());
    tting_task_manager_knowledge::spawn_loops(ctx.clone());
    tting_task_manager_index::spawn_loops(
        ctx.clone(),
        tting_task_manager_knowledge::embed::for_index(
            &ctx.config().embeddings,
            &ctx.paths.embed_models_dir(),
        ),
    );
    tting_task_manager_outputs::spawn_loops(ctx.clone());
    tting_task_manager_watch::spawn_loops(ctx.clone());
    tting_task_manager_task_mcp::spawn_loops(ctx.clone());
    tting_task_manager_skillhub::spawn_loops(ctx.clone());
    tting_task_manager_plugins::spawn_loops(ctx.clone());
    tting_task_manager_collect::spawn_loops(ctx.clone());
    tting_task_manager_enrich::spawn_loops(ctx.clone());
    tting_task_manager_index::memory_spawn_loops(ctx.clone());
    let c = ctx.clone();
    tokio::spawn(async move {
        if let Err(e) = tting_task_manager_settings::drop_provider_keys(&c).await {
            tracing::warn!(error = %e, "unused provider keys not removed");
        }
    });
}

#[cfg(test)]
mod tests {
    use tting_task_manager_testkit::TestCtx;

    use super::*;

    #[tokio::test]
    async fn every_remote_command_is_an_app_rpc() {
        let t = TestCtx::sqlite("{}").await;
        let rpc = build_rpc(&t.ctx);
        let names = rpc.names();
        let missing: Vec<_> = tting_task_manager_remote::app_methods()
            .filter(|m| !names.contains(m))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
        assert!(names.contains(&"remote.status"));
    }
}
