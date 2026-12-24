//! 상주 로컬 서버 공용 부품.

mod client;
mod events;
mod guard;
mod http;
mod log;
pub mod model_files;
mod rpc;
mod screen;

use std::time::Duration;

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

/// 끝내라는 신호 뒤에 하던 요청을 기다리는 시간. 데스크톱은 5초 뒤에 강제로 끝내므로 그보다 짧아야
/// 플러그인 끝내기 같은 뒷정리가 돈다.
const DRAIN: Duration = Duration::from_secs(2);

/// Ctrl-C · SIGTERM 에 정상 종료. 이벤트 흐름(`/agent/events`)은 스스로 끝나지 않아 [`DRAIN`] 까지만 기다린다.
pub async fn serve(router: Router, listener: TcpListener) -> std::io::Result<()> {
    serve_until(router, listener, shutdown_signal()).await
}

async fn serve_until(
    router: Router,
    listener: TcpListener,
    signal: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    tracing::info!(addr = %listener.local_addr()?, "listening");
    let (ending, mut ended) = tokio::sync::watch::channel(false);
    let served = axum::serve(listener, router).with_graceful_shutdown(async move {
        signal.await;
        ending.send_replace(true);
    });
    tokio::select! {
        r = served => r,
        () = async {
            // 신호 없이 서버가 먼저 끝나면 위의 갈래가 고른다
            if ended.wait_for(|e| *e).await.is_err() {
                std::future::pending::<()>().await;
            }
            tokio::time::sleep(DRAIN).await;
        } => Ok(()),
    }
}

async fn shutdown_signal() {
    tting_task_manager_platform::shutdown_signal().await;
    tracing::info!("shutting down");
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// 데스크톱이 열어 둔 이벤트 흐름이 종료를 붙잡지 않는다. 붙잡으면 유예 뒤 강제로 끝나 뒷정리가 돌지 않는다.
    #[tokio::test]
    async fn an_open_event_stream_does_not_hold_the_shutdown() {
        let listener = bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let router = events_route(EventBus::new());
        let server = tokio::spawn(serve_until(router, listener, async {
            let _ = stopped.await;
        }));
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(b"GET /agent/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut head = [0; 12];
        s.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"HTTP/1.1 200");
        stop.send(()).unwrap();
        let ended = tokio::time::timeout(DRAIN * 2, server).await;
        assert!(ended.expect("ends in time").unwrap().is_ok());
    }
}
