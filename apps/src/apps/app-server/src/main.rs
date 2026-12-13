//! tting-os 앱 서버 (127.0.0.1:7990, Settings → 고급에서 바꾼다).
//!
//! - `POST /agent/call` · `GET /agent/events` — 데스크톱 단일 진입점
//! - `/api/v1/health` — 워치독

use std::sync::Arc;

use axum::Router;
use tting_os_runtime::{Ctx, Needs};
use tting_os_server_kit::{NoArgs, Rpc, events_route, health_route, local_only, rpc_route};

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
    let guarded = Router::new()
        .merge(rpc_route(rpc))
        .merge(events_route(ctx.events.clone()))
        .layer(axum::middleware::from_fn(local_only));
    let router = Router::new()
        .merge(health_route("app", ctx.app_db.is_some()))
        .merge(guarded);

    let port = tting_os_base::ports::env_port("TTING_OS_APP_PORT", ctx.config().ports.app);
    tting_os_server_kit::serve(router, port).await?;
    Ok(())
}

fn build_rpc(ctx: &Arc<Ctx>) -> Rpc {
    let mut rpc = Rpc::new();
    rpc.merge(tting_os_settings::rpc(ctx.clone()));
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
