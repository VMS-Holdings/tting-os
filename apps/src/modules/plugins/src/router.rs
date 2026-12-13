//! `GET|HEAD /plugins/{id}/{*path}` → 플러그인 `page`. 정적 UI 는 앱 서버가 아니라 데스크톱 커스텀 프로토콜이 낸다 (b02 §6-1).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::range::{ByteRange, base64_decode, parse};
use crate::service::PluginService;

pub const PLUGIN_PAGE_CSP: &str = "default-src 'none'; img-src https: data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn router(svc: Arc<PluginService>) -> Router {
    Router::new()
        .route("/plugins/{id}", any(root))
        .route("/plugins/{id}/", any(root))
        .route("/plugins/{id}/{*path}", any(handle))
        .with_state(svc)
}

async fn root(
    State(s): State<Arc<PluginService>>,
    UrlPath(id): UrlPath<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    serve(s, id, String::new(), method, headers).await
}

async fn handle(
    State(s): State<Arc<PluginService>>,
    UrlPath((id, path)): UrlPath<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    serve(s, id, path, method, headers).await
}

fn secure(h: &mut HeaderMap) {
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

fn plain(status: StatusCode, msg: &str) -> Response {
    let mut r = (status, msg.to_string()).into_response();
    secure(r.headers_mut());
    r
}

async fn serve(
    s: Arc<PluginService>,
    id: String,
    path: String,
    method: Method,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        let mut r = plain(StatusCode::METHOD_NOT_ALLOWED, "GET and HEAD only");
        r.headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return r;
    }
    let head = method == Method::HEAD;
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let page_path = format!("/{path}");
    let page = match s
        .page(&id, &page_path, method.as_str(), range.as_deref())
        .await
    {
        Ok(Some(p)) => p,
        Ok(None) => return plain(StatusCode::NOT_FOUND, "not found"),
        Err(e) => {
            return plain(
                StatusCode::from_u16(e.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                &e.to_string(),
            );
        }
    };
    page_response(&page, range.as_deref(), head).await
}

async fn page_response(page: &Value, range: Option<&str>, head: bool) -> Response {
    let status = StatusCode::from_u16(page["status"].as_u64().unwrap_or(200) as u16)
        .unwrap_or(StatusCode::OK);
    if let Some(html) = page["html"].as_str() {
        let csp = page["csp"]
            .as_str()
            .filter(|c| !c.is_empty())
            .unwrap_or(PLUGIN_PAGE_CSP)
            .to_string();
        let mut r = Response::new(if head {
            Body::empty()
        } else {
            Body::from(html.to_string())
        });
        *r.status_mut() = status;
        let h = r.headers_mut();
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        if let Ok(v) = HeaderValue::from_str(&csp) {
            h.insert(header::CONTENT_SECURITY_POLICY, v);
        }
        h.insert(header::CONTENT_LENGTH, HeaderValue::from(html.len()));
        secure(h);
        return r;
    }
    let ct = page["content_type"]
        .as_str()
        .unwrap_or("application/octet-stream")
        .to_string();
    if let Some(f) = page["file"].as_str() {
        let p = PathBuf::from(f);
        if !p.is_absolute() || !p.is_file() {
            return plain(StatusCode::NOT_FOUND, "not found");
        }
        if status != StatusCode::OK {
            return plain(status, "");
        }
        return file_response(&p, &ct, range, head, true).await;
    }
    if let Some(b) = page["body_base64"].as_str() {
        let Some(bytes) = base64_decode(b) else {
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "bad body_base64");
        };
        let len = bytes.len();
        let mut r = Response::new(if head {
            Body::empty()
        } else {
            Body::from(bytes)
        });
        *r.status_mut() = status;
        let h = r.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&ct) {
            h.insert(header::CONTENT_TYPE, v);
        }
        h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(PLUGIN_PAGE_CSP),
        );
        secure(h);
        return r;
    }
    plain(StatusCode::INTERNAL_SERVER_ERROR, "unknown page response")
}

/// 파일 (Range 206 / 416).
async fn file_response(
    path: &Path,
    ct: &str,
    range: Option<&str>,
    head: bool,
    csp: bool,
) -> Response {
    let Ok(mut f) = tokio::fs::File::open(path).await else {
        return plain(StatusCode::NOT_FOUND, "not found");
    };
    let len = f.metadata().await.map(|m| m.len()).unwrap_or(0);
    let (status, start, end) = match parse(range, len) {
        ByteRange::Full => (StatusCode::OK, 0, len.saturating_sub(1)),
        ByteRange::Part(s, e) => (StatusCode::PARTIAL_CONTENT, s, e),
        ByteRange::Unsatisfiable => {
            let mut r = plain(StatusCode::RANGE_NOT_SATISFIABLE, "");
            r.headers_mut().insert(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{len}")).unwrap(),
            );
            r.headers_mut()
                .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            return r;
        }
    };
    let n = if len == 0 { 0 } else { end - start + 1 };
    let body = if head || n == 0 {
        Body::empty()
    } else {
        if f.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "seek");
        }
        Body::from_stream(tokio_util::io::ReaderStream::new(f.take(n)))
    };
    let mut r = Response::new(body);
    *r.status_mut() = status;
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(ct) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(n));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if status == StatusCode::PARTIAL_CONTENT {
        h.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {start}-{end}/{len}")).unwrap(),
        );
    }
    if csp {
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(PLUGIN_PAGE_CSP),
        );
    }
    secure(h);
    r
}
