//! memory 서버가 낸 `changed` · `notice` 를 앱 서버 버스로 넘긴다. 데스크톱은 앱 서버의 이벤트만 구독한다.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use tting_os_base::AppError;
use tting_os_server_kit::{AgentClient, INTERNAL_PATH, Rpc};

use crate::Ctx;

const RELAY_METHOD: &str = "events.relay";
const RELAYED: [&str; 2] = ["changed", "notice"];
const RELAY_TIMEOUT: Duration = Duration::from_secs(5);
/// 알림은 앱 서버가 켜질 때까지 이만큼 다시 보낸다(memory 서버가 먼저 켜져 저장소 알림을 낼 때).
const NOTICE_RETRY: Duration = Duration::from_secs(2);
const NOTICE_TRIES: u32 = 30;

#[derive(Deserialize)]
struct RelayArgs {
    kind: String,
    data: Value,
}

/// 앱 서버 내부 RPC: memory 서버가 넘긴 이벤트를 다시 낸다.
pub fn relay_rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, RELAY_METHOD, |c, a: RelayArgs| async move {
        if !RELAYED.contains(&a.kind.as_str()) {
            return Err(AppError::invalid(format!(
                "event kind not relayed: {}",
                a.kind
            )));
        }
        c.events.relay(&a.kind, a.data);
        Ok(json!({"ok": true}))
    });
    r
}

/// memory 서버: 이 프로세스의 `changed` · `notice` 를 앱 서버로 보낸다. 저장소 알림을 놓치지 않게
/// `spawn_store_loops` 보다 먼저 부른다.
pub fn spawn_relay(ctx: &Arc<Ctx>) {
    let mut rx = ctx.events.subscribe();
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let mut app =
            AgentClient::new(&ctx.config().ports.app_url(), RELAY_TIMEOUT).path(INTERNAL_PATH);
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(RecvError::Lagged(n)) => {
                    tracing::warn!(skipped = n, "event relay lagged");
                    continue;
                }
                Err(RecvError::Closed) => return,
            };
            if !RELAYED.contains(&ev.kind.as_str()) {
                continue;
            }
            // 포트를 바꾸면 설정을 다시 읽은 뒤 새 주소로 보낸다.
            app.set_base(&ctx.config().ports.app_url());
            deliver(&app, &ev.kind, &ev.data, NOTICE_RETRY).await;
        }
    });
}

/// `changed` 는 화면이 붙을 때 다시 읽으므로 한 번만 보낸다. 알림은 앱 서버가 켜질 때까지 다시 보낸다.
async fn deliver(app: &AgentClient, kind: &str, data: &Value, retry: Duration) {
    let tries = if kind == "notice" { NOTICE_TRIES } else { 1 };
    for left in (0..tries).rev() {
        match app
            .call_if_up(RELAY_METHOD, json!({"kind": kind, "data": data}))
            .await
        {
            Ok(Some(_)) => return,
            Ok(None) if left > 0 => tokio::time::sleep(retry).await,
            Ok(None) => tracing::debug!(kind, "app server down, event dropped"),
            Err(e) => {
                tracing::warn!(kind, error = %e, "event relay failed");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(dir: &tempfile::TempDir) -> Arc<Ctx> {
        let paths = tting_os_config::Paths::at(dir.path(), dir.path());
        Ctx::for_test(paths, Default::default(), Default::default())
    }

    #[tokio::test]
    async fn relayed_changed_reaches_this_bus() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&dir);
        let mut rx = ctx.events.subscribe();
        let rpc = relay_rpc(ctx.clone());
        let v = rpc
            .call_envelope(
                RELAY_METHOD,
                json!({"kind": "changed", "data": {"scope": "memory", "count": 2}}),
            )
            .await;
        assert_eq!(v["ok"], true);
        let ev = rx.recv().await.unwrap();
        assert_eq!(
            (ev.kind.as_str(), &ev.data["scope"]),
            ("changed", &json!("memory"))
        );
    }

    #[tokio::test]
    async fn notice_waits_for_the_app_server() {
        let dir = tempfile::tempdir().unwrap();
        let app_ctx = ctx(&dir);
        let mut rx = app_ctx.events.subscribe();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let router = tting_os_server_kit::internal_route(Arc::new(relay_rpc(app_ctx.clone())));
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let l = tokio::net::TcpListener::bind(("127.0.0.1", port))
                .await
                .unwrap();
            axum::serve(l, router).await.unwrap();
        });
        let app = AgentClient::new(&format!("http://127.0.0.1:{port}"), RELAY_TIMEOUT)
            .path(INTERNAL_PATH);
        let data = json!({"key": "server.notice.storage_corrupt", "vars": {"file": "memory.sqlite"}, "level": "error"});
        deliver(&app, "notice", &data, Duration::from_millis(100)).await;
        let ev = rx.recv().await.unwrap();
        assert_eq!(
            (ev.kind.as_str(), &ev.data["vars"]["file"]),
            ("notice", &json!("memory.sqlite"))
        );
    }

    #[tokio::test]
    async fn other_kinds_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&dir);
        let rpc = relay_rpc(ctx.clone());
        let v = rpc
            .call_envelope(RELAY_METHOD, json!({"kind": "chat", "data": {}}))
            .await;
        assert_eq!(v["ok"], false);
    }
}
