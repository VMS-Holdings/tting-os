//! 서버 → 데스크톱 이벤트 (`GET /agent/events`, SSE). 대화 스트림·Run 상태·알림·변경 통지.

use std::convert::Infallible;
use std::sync::{Arc, OnceLock};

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

/// 알림을 남기고 거르는 쪽 (앱 서버의 알림 저장소). 없으면 알림은 그대로 나간다.
pub trait NoticeSink: Send + Sync {
    /// 알림 하나가 나가기 전. 종류 · id · 보낼 곳을 채워 돌려주고, 꺼 둔 알림이면 `None`.
    fn notice(&self, data: Value) -> Option<Value>;
    /// 답해야 하던 일이 풀렸다 (그 알림은 읽음이 된다).
    fn resolved(&self, subject: &str);
}

/// 바깥에서 받은 알림.
#[derive(Debug, Serialize)]
pub struct ReceivedNotice<'a> {
    /// 같은 `id` 는 한 번만 남는다.
    pub id: &'a str,
    pub key: &'a str,
    pub vars: Value,
    pub route: Value,
    /// 생긴 시각 (RFC3339)
    pub at: &'a str,
    /// 알림 종에만 남기고 OS 알림 · 토스트는 띄우지 않는다.
    pub quiet: bool,
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<ServerEvent>,
    sink: Arc<OnceLock<Arc<dyn NoticeSink>>>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self {
            tx,
            sink: Arc::default(),
        }
    }

    pub fn set_notice_sink(&self, sink: Arc<dyn NoticeSink>) {
        let _ = self.sink.set(sink);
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

    pub fn changed_with(&self, scope: &str, fields: Value) {
        let mut data = json!({ "scope": scope });
        if let (Value::Object(d), Value::Object(f)) = (&mut data, fields) {
            d.extend(f);
        }
        self.emit("changed", data);
    }

    /// 사용자 알림. 글은 받는 쪽이 `key` 를 화면 언어로 번역해 만든다.
    pub fn notice(&self, level: NoticeLevel, key: &str, vars: Value, route: Option<Value>) {
        self.send_notice(None, level, key, vars, route);
    }

    pub fn notice_received(&self, n: &ReceivedNotice<'_>) {
        let mut data = serde_json::to_value(n).unwrap_or(Value::Null);
        data["level"] = json!(NoticeLevel::Info);
        self.emit_notice(data);
    }

    /// 내가 답해야 하는 일의 알림. 그 일이 풀리면 `resolved(subject)` 를 불러 읽음으로 돌린다.
    pub fn notice_about(
        &self,
        subject: &str,
        level: NoticeLevel,
        key: &str,
        vars: Value,
        route: Option<Value>,
    ) {
        self.send_notice(Some(subject), level, key, vars, route);
    }

    /// 다른 프로세스가 낸 이벤트를 이 버스에서 다시 낸다. 알림은 이 프로세스의 sink(설정 · 방해 금지 · 알림 종)를 거친다.
    pub fn relay(&self, kind: &str, data: Value) {
        if kind == "notice" {
            self.emit_notice(data);
        } else {
            self.emit(kind, data);
        }
    }

    pub fn resolved(&self, subject: &str) {
        if let Some(s) = self.sink.get() {
            s.resolved(subject);
        }
    }

    fn send_notice(
        &self,
        subject: Option<&str>,
        level: NoticeLevel,
        key: &str,
        vars: Value,
        route: Option<Value>,
    ) {
        let mut data = json!({ "key": key, "vars": vars, "level": level });
        if let Some(r) = route {
            data["route"] = r;
        }
        if let Some(s) = subject {
            data["subject"] = json!(s);
        }
        self.emit_notice(data);
    }

    fn emit_notice(&self, data: Value) {
        let data = match self.sink.get() {
            Some(sink) => match sink.notice(data) {
                Some(d) => d,
                None => return,
            },
            None => data,
        };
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

    struct Tagging(std::sync::Mutex<Vec<String>>);
    impl NoticeSink for Tagging {
        fn notice(&self, mut data: Value) -> Option<Value> {
            if data["key"] == "muted" {
                return None;
            }
            data["kind"] = json!("approval");
            Some(data)
        }
        fn resolved(&self, subject: &str) {
            self.0.lock().unwrap().push(subject.to_string());
        }
    }

    #[test]
    fn a_sink_tags_or_drops_notices_and_hears_what_is_resolved() {
        let bus = EventBus::new();
        let sink = Arc::new(Tagging(Default::default()));
        bus.set_notice_sink(sink.clone());
        let mut rx = bus.subscribe();
        bus.notice(NoticeLevel::Info, "muted", json!({}), None);
        bus.notice_about("run:R1:waiting", NoticeLevel::Info, "k", json!({}), None);
        let ev = rx.try_recv().unwrap();
        assert_eq!(ev.data["key"], "k");
        assert_eq!(ev.data["kind"], "approval");
        assert_eq!(ev.data["subject"], "run:R1:waiting");
        assert!(rx.try_recv().is_err());
        bus.resolved("run:R1:waiting");
        assert_eq!(*sink.0.lock().unwrap(), ["run:R1:waiting"]);
    }
}
