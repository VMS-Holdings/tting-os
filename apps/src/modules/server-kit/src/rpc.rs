//! `/agent/call` — 데스크톱의 유일한 서버 진입점. 단건 `{method, args}` 또는 배치 `{calls: [...]}`.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

/// 인자 없는 RPC 의 인자 (`{}` 또는 `null`).
#[derive(Debug, Default, serde::Deserialize)]
pub struct NoArgs {}

type RpcFuture = Pin<Box<dyn Future<Output = AppResult<Value>> + Send>>;
type Handler = Arc<dyn Fn(Value) -> RpcFuture + Send + Sync>;
pub type Translator =
    Arc<dyn Fn(&str, &str, &serde_json::Map<String, Value>) -> String + Send + Sync>;

/// 화면에서 온 RPC 를 부르기 전에 받는다. 돌려준 일은 그 RPC 가 되었을 때만 한다. 인자에는 큰 첨부도 있어 복사하지 않는다.
pub type Observer =
    Arc<dyn Fn(&str, &Value) -> Option<Box<dyn FnOnce() + Send>> + Send + Sync>;

pub const LANG_HEADER: &str = "x-tting-task-manager-lang";

#[derive(Clone, Default)]
pub struct Rpc {
    methods: BTreeMap<String, Handler>,
    translator: Option<Translator>,
    observer: Option<Observer>,
}

impl Rpc {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on<F, Fut>(&mut self, name: &str, f: F) -> &mut Self
    where
        F: Fn(Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AppResult<Value>> + Send + 'static,
    {
        assert!(!self.methods.contains_key(name), "duplicate RPC: {name}");
        self.methods
            .insert(name.to_string(), Arc::new(move |v| Box::pin(f(v))));
        self
    }

    pub fn typed<A, R, F, Fut>(&mut self, name: &str, f: F) -> &mut Self
    where
        A: DeserializeOwned + Send + 'static,
        R: Serialize + Send + 'static,
        F: Fn(A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AppResult<R>> + Send + 'static,
    {
        let f = Arc::new(f);
        self.on(name, move |v| {
            let f = f.clone();
            async move {
                let v = if v.is_null() { json!({}) } else { v };
                let a: A = serde_json::from_value(v)
                    .map_err(|e| AppError::invalid(format!("bad arguments: {e}")))?;
                let r = f(a).await?;
                Ok(serde_json::to_value(r)?)
            }
        })
    }

    /// `typed` + 공유 상태. 핸들러마다 상태를 복제해 넘긴다.
    pub fn handle<S, A, R, F, Fut>(&mut self, state: &S, name: &str, f: F) -> &mut Self
    where
        S: Clone + Send + Sync + 'static,
        A: DeserializeOwned + Send + 'static,
        R: Serialize + Send + 'static,
        F: Fn(S, A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AppResult<R>> + Send + 'static,
    {
        let state = state.clone();
        self.typed(name, move |a| f(state.clone(), a))
    }

    pub fn set_translator(&mut self, t: Translator) -> &mut Self {
        self.translator = Some(t);
        self
    }

    pub fn set_observer(&mut self, o: Observer) -> &mut Self {
        self.observer = Some(o);
        self
    }

    pub fn merge(&mut self, other: Rpc) -> &mut Self {
        for (k, v) in other.methods {
            assert!(!self.methods.contains_key(&k), "duplicate RPC: {k}");
            self.methods.insert(k, v);
        }
        self
    }

    pub fn names(&self) -> Vec<&str> {
        self.methods.keys().map(String::as_str).collect()
    }

    pub async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        let h = self.methods.get(method).ok_or_else(|| {
            AppError::not_found(format!("RPC {method}")).keyed(
                "server.error.unknown_method",
                "method",
                method,
            )
        })?;
        h(args).await
    }

    pub async fn call_envelope(&self, method: &str, args: Value) -> Value {
        self.call_envelope_lang(method, args, None).await
    }

    pub async fn call_envelope_lang(&self, method: &str, args: Value, lang: Option<&str>) -> Value {
        match self.call(method, args).await {
            Ok(v) => json!({"ok": true, "value": v}),
            Err(e) => {
                if matches!(e, AppError::Internal(_)) {
                    tracing::error!(method, error = %e, "rpc failed");
                }
                let mut body = e.body();
                if let (Some(t), Some(key), Some(lang)) = (&self.translator, e.key(), lang) {
                    body.message = t(lang, key, e.vars());
                }
                json!({"ok": false, "error": body})
            }
        }
    }

    /// 화면이 부른 것이면 [`Observer`] 에게도 알린다.
    pub async fn call_observed(&self, method: &str, args: Value, lang: Option<&str>) -> Value {
        let watch = self
            .observer
            .as_ref()
            .filter(|_| crate::screen::require_screen().is_ok())
            .and_then(|o| o(method, &args));
        let v = self.call_envelope_lang(method, args, lang).await;
        if let Some(done) = watch.filter(|_| v["ok"] == true) {
            done();
        }
        v
    }
}

/// 다른 프로세스(CLI · 플러그인 심)용 내부 RPC. 토큰 · 비밀을 내주므로 `/agent/call` 에 두지 않는다.
pub const INTERNAL_PATH: &str = "/internal/call";

/// 첨부 파일 하나(20MB)를 base64 로 싣는 크기.
const BODY_MAX: usize = 30 * 1024 * 1024;

/// 브라우저 · 웹뷰는 `Origin` 을 붙인다. 붙은 요청은 받지 않는다.
pub fn internal_route(rpc: Arc<Rpc>) -> Router {
    Router::new()
        .route(INTERNAL_PATH, post(internal_call))
        .with_state(rpc)
}

async fn internal_call(
    State(rpc): State<Arc<Rpc>>,
    headers: http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if headers.contains_key(http::header::ORIGIN) {
        return (http::StatusCode::FORBIDDEN, "internal only").into_response();
    }
    let m = body["method"].as_str().unwrap_or_default().to_string();
    let a = body.get("args").cloned().unwrap_or(Value::Null);
    Json(rpc.call_envelope(&m, a).await).into_response()
}

pub fn rpc_route(rpc: Arc<Rpc>) -> Router {
    Router::new()
        .route("/agent/call", post(call))
        .layer(DefaultBodyLimit::max(BODY_MAX))
        .with_state(rpc)
}

async fn call(
    State(rpc): State<Arc<Rpc>>,
    headers: http::HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let screen = crate::screen::is_screen(&headers);
    crate::screen::scoped(screen, dispatch(rpc, headers, body)).await
}

async fn dispatch(rpc: Arc<Rpc>, headers: http::HeaderMap, body: Value) -> Json<Value> {
    let lang = headers
        .get(LANG_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(calls) = body.get("calls").and_then(Value::as_array) {
        let futs = calls.iter().map(|c| {
            let m = c
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let a = c.get("args").cloned().unwrap_or(Value::Null);
            let rpc = rpc.clone();
            let lang = lang.clone();
            async move { rpc.call_observed(&m, a, lang.as_deref()).await }
        });
        let results = futures::future::join_all(futs).await;
        return Json(json!({"results": results}));
    }
    let m = body
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let a = body.get("args").cloned().unwrap_or(Value::Null);
    Json(rpc.call_observed(m, a, lang.as_deref()).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Add {
        a: i64,
        b: i64,
    }

    #[tokio::test]
    async fn typed_and_errors() {
        let mut r = Rpc::new();
        r.typed("math.add", |x: Add| async move { Ok(x.a + x.b) });
        assert_eq!(
            r.call("math.add", json!({"a": 1, "b": 2})).await.unwrap(),
            json!(3)
        );
        let bad = r.call_envelope("math.add", json!({"a": "x"})).await;
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["error"]["code"], "invalid");
        let base = Arc::new(10_i64);
        r.handle(&base, "math.base", |b, _: NoArgs| async move { Ok(*b) });
        assert_eq!(r.call("math.base", Value::Null).await.unwrap(), json!(10));
        let missing = r.call_envelope("nope", json!({})).await;
        assert_eq!(missing["error"]["code"], "not_found");
    }
}
