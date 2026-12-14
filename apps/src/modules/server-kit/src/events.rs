//! 서버 → 데스크톱 이벤트 (`GET /agent/events`, SSE). 대화 스트림·Run 상태·알림·변경 통지.

use std::convert::Infallible;

use axum::Router;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use futures::Stream;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
pub struct ServerEvent {
    /// `chat` · `run` · `task` · `notice` · `toast` · `changed` …
    pub kind: String,
    pub data: Value,
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<ServerEvent>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self { tx }
    }

    pub fn emit(&self, kind: &str, data: impl Serialize) {
        let data = serde_json::to_value(data).unwrap_or(Value::Null);
        let _ = self.tx.send(ServerEvent {
            kind: kind.to_string(),
            data,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerEvent> {
        self.tx.subscribe()
    }

    /// 화면이 `scope` 를 구독하는 목록을 다시 읽게 한다.
    pub fn changed(&self, scope: &str) {
        self.changed_with(scope, json!({}));
    }

    /// [`changed`](Self::changed) + 덧붙일 칸 (`{"key": ..}` 처럼 객체로).
    pub fn changed_with(&self, scope: &str, fields: Value) {
        let mut data = json!({ "scope": scope });
        if let (Value::Object(d), Value::Object(f)) = (&mut data, fields) {
            d.extend(f);
        }
        self.emit("changed", data);
    }

    /// 사용자 알림. 글은 받는 쪽이 `key` 를 화면 언어로 번역해 만든다.
    pub fn notice(&self, level: NoticeLevel, key: &str, vars: Value, route: Option<Value>) {
        let mut data = json!({ "key": key, "vars": vars, "level": level });
        if let Some(r) = route {
            data["route"] = r;
        }
        self.emit("notice", data);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeLevel {
    Info,
    Ok,
    Warn,
    Error,
}

pub fn events_route(bus: EventBus) -> Router {
    Router::new()
        .route("/agent/events", get(sse))
        .with_state(bus)
}

async fn sse(State(bus): State<EventBus>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut rx = bus.subscribe();
    let stream = async_stream(move |yield_| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let e = Event::default()
                        .event(ev.kind.clone())
                        .json_data(&ev)
                        .unwrap_or_default();
                    if yield_.send(Ok(e)).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    let e = Event::default().event("lagged").data(n.to_string());
                    if yield_.send(Ok(e)).await.is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// 작은 채널 기반 스트림 (async-stream 크레이트 없이).
fn async_stream<T, F, Fut>(f: F) -> impl Stream<Item = T>
where
    T: Send + 'static,
    F: FnOnce(tokio::sync::mpsc::Sender<T>) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(f(tx));
    futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|v| (v, rx)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_and_notice_shapes() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        bus.changed("tasks");
        bus.changed_with("secrets", json!({"key": "db/password"}));
        bus.notice(
            NoticeLevel::Error,
            "plugins.notice_security_off",
            json!({"id": "hello"}),
            Some(json!({"screen": "plugins"})),
        );
        let a = rx.try_recv().unwrap();
        assert_eq!(
            (a.kind.as_str(), a.data.clone()),
            ("changed", json!({"scope": "tasks"}))
        );
        let b = rx.try_recv().unwrap();
        assert_eq!(b.data, json!({"scope": "secrets", "key": "db/password"}));
        let c = rx.try_recv().unwrap();
        assert_eq!(c.kind, "notice");
        assert_eq!(c.data["level"], "error");
        assert_eq!(c.data["vars"]["id"], "hello");
        assert_eq!(c.data["route"]["screen"], "plugins");
    }
}
