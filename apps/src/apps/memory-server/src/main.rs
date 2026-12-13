//! tting-os memory 서버 (127.0.0.1:7991). 기억 · 지식 읽기 전용 MCP 가 S2 에서 여기에 붙는다.

use axum::Router;
use tting_os_runtime::{Ctx, Needs};
use tting_os_server_kit::health_route;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tting_os_server_kit::init_tracing("tting-os-memory-server");
    let ctx = Ctx::boot(Needs {
        app: false,
        memory: true,
        kg: true,
    })
    .await?;
    let router = Router::new().merge(health_route("memory", ctx.memory_db.is_some()));
    let port = tting_os_base::ports::env_port("TTING_OS_MEMORY_PORT", ctx.config().ports.memory);
    tting_os_server_kit::serve(router, port).await?;
    Ok(())
}
