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

/// memory 서버: 이 프로세스의 `changed` · `notice` 를 앱 서버로 보낸다. 앱 서버가 꺼져 있으면 버린다.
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
            let args = json!({"kind": ev.kind, "data": ev.data});
            match app.call_if_up(RELAY_METHOD, args).await {
                Ok(Some(_)) => {}
                Ok(None) => tracing::debug!(kind = %ev.kind, "app server down, event dropped"),
                Err(e) => tracing::warn!(kind = %ev.kind, error = %e, "event relay failed"),
            }
        }
    });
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
