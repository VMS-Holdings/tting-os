//! 상주 로컬 서버 공용 부품.

mod client;
mod events;
mod guard;
mod http;
mod rpc;

use std::net::SocketAddr;

use axum::Router;
use axum::routing::get;
use serde_json::json;

pub use client::{AgentClient, CALL_PATH, DEFAULT_TIMEOUT, error_from, offline, open_envelope};
pub use events::{EventBus, NoticeLevel, ServerEvent, events_route};
pub use guard::local_only;
pub use http::{http_client, loopback_client};
pub use rpc::{LANG_HEADER, NoArgs, Rpc, Translator, rpc_route};

pub fn init_tracing(service: &str) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,sqlx=warn,hyper=warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
    tracing::info!(service, "starting");
}

/// `/api/v1/health`. 워치독이 10초마다 부른다.
pub fn health_route(service: &'static str, db: bool) -> Router {
    Router::new().route(
        "/api/v1/health",
        get(move || async move {
            axum::Json(json!({"ok": true, "service": service, "version": tting_os_base::VERSION, "db": db, "pid": std::process::id()}))
        }),
    )
}

/// 127.0.0.1 에만 묶어 띄운다. Ctrl-C · SIGTERM 에 정상 종료.
pub async fn serve(router: Router, port: u16) -> std::io::Result<()> {
    let addr: SocketAddr = format!("{}:{port}", tting_os_base::ports::HOST)
        .parse()
        .expect("addr");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

async fn shutdown_signal() {
    tting_os_platform::shutdown_signal().await;
    tracing::info!("shutting down");
}
