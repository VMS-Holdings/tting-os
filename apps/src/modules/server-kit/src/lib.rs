//! 상주 로컬 서버 공용 부품.

mod client;
mod events;
mod guard;
mod http;
mod log;
mod rpc;
mod screen;

use axum::Router;
use axum::routing::get;
use serde_json::json;
use tokio::net::TcpListener;

pub use client::{AgentClient, CALL_PATH, DEFAULT_TIMEOUT, error_from, open_envelope, send_error};
pub use events::{EventBus, NoticeLevel, NoticeSink, ReceivedNotice, ServerEvent, events_route};
pub use guard::local_only;
pub use http::{http_client, loopback_client};
pub use log::init_tracing;
pub use rpc::{
    INTERNAL_PATH, LANG_HEADER, NoArgs, Observer, Rpc, Translator, internal_route, rpc_route,
};
pub use screen::{
    SCREEN_ENV, SCREEN_HEADER, SCREEN_STDIN, as_screen, read_screen_token, require_screen,
};

/// `/api/v1/health`. 워치독이 10초마다 부른다.
pub fn health_route(service: &'static str, db: bool) -> Router {
    Router::new().route(
        "/api/v1/health",
        get(move || async move {
            axum::Json(json!({"ok": true, "service": service, "version": tting_task_manager_base::VERSION, "db": db, "pid": std::process::id()}))
        }),
    )
}

/// 127.0.0.1 에만 묶는다. [`serve`] 전에 온 요청은 줄을 서서 기다린다.
pub async fn bind(port: u16) -> std::io::Result<TcpListener> {
    let addr = format!("{}:{port}", tting_task_manager_base::ports::HOST);
    TcpListener::bind(&addr)
        .await
        .map_err(|e| std::io::Error::new(e.kind(), format!("{addr}: {e}")))
}

/// Ctrl-C · SIGTERM 에 정상 종료.
pub async fn serve(router: Router, listener: TcpListener) -> std::io::Result<()> {
    tracing::info!(addr = %listener.local_addr()?, "listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

async fn shutdown_signal() {
    tting_task_manager_platform::shutdown_signal().await;
    tracing::info!("shutting down");
}
