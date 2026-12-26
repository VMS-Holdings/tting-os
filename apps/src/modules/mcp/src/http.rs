//! Streamable HTTP. `POST` + `application/json` 만 받는다 (그 밖은 415).
//! 서버 측 SSE 스트림은 열지 않고 응답을 JSON 한 번으로 돌려준다.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;

use crate::{SESSION_HEADER, ToolCtx, ToolRegistry, new_session};

#[derive(Clone)]
struct McpState {
    registry: Arc<ToolRegistry>,
}

pub fn mcp_router(registry: Arc<ToolRegistry>) -> Router {
    Router::new()
        .route("/", post(handle).get(method_not_allowed).delete(ok_delete))
        .with_state(McpState { registry })
}

/// 켜고 끌 때마다 달라지는 서버를 이름으로 찾는다.
pub type FindServer = Arc<dyn Fn(&str) -> Option<Arc<ToolRegistry>> + Send + Sync>;

/// `/{이름}` 마다 서버 하나. 없는 이름이면 404.
pub fn mcp_router_by(find: FindServer) -> Router {
    let route = post(handle_by).get(method_not_allowed).delete(ok_delete);
    Router::new().route("/{name}", route).with_state(find)
}

async fn handle_by(
    State(find): State<FindServer>,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match find(&name) {
        Some(registry) => handle(State(McpState { registry }), headers, body).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn method_not_allowed() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

async fn ok_delete() -> StatusCode {
    StatusCode::OK
}

async fn handle(State(st): State<McpState>, headers: HeaderMap, body: Bytes) -> Response {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ct.starts_with("application/json") {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let msg: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = serde_json::json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}});
            return (StatusCode::BAD_REQUEST, Json(err)).into_response();
        }
    };
    let mut ctx = ToolCtx::default();
    for (k, v) in &headers {
        if let Ok(v) = v.to_str()
            && (k.as_str().starts_with("x-tting-task-manager-") || k.as_str() == SESSION_HEADER)
        {
            ctx.headers.insert(k.as_str().to_string(), v.to_string());
        }
    }
    ctx.session_id = ctx.headers.get("x-tting-task-manager-session").cloned();
    let session = new_session(&msg);
    match st.registry.handle(msg, ctx).await {
        Some(resp) => match session {
            Some(id) => ([(SESSION_HEADER, id)], Json(resp)).into_response(),
            None => Json(resp).into_response(),
        },
        None => StatusCode::ACCEPTED.into_response(),
    }
}
