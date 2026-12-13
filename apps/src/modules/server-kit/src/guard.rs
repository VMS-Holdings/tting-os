//! 로컬 요청 CSRF / DNS Rebinding 방어. 루프백 `Host` 와 (있다면) 루프백·데스크톱 `Origin` 만 통과.

use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];
/// 데스크톱(Tauri) 웹뷰 Origin. 렌더러는 서버를 직접 부르지 않지만 개발 모드 플러그인 프레임이 쓴다.
const DESKTOP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

fn host_ok(host: &str) -> bool {
    let h = if host.starts_with('[') {
        host.split(']')
            .next()
            .map(|s| format!("{s}]"))
            .unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default().to_string()
    };
    LOOPBACK_HOSTS.contains(&h.as_str())
}

fn origin_ok(origin: &str) -> bool {
    if DESKTOP_ORIGINS.contains(&origin) {
        return true;
    }
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    rest.is_some_and(host_ok)
}

fn is_local_request(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !host_ok(host) {
        return false;
    }
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true,
        Some("null") => false,
        Some(o) => origin_ok(o),
    }
}

/// `axum::middleware::from_fn(local_only)` 로 `/mcp` · `/agent/*` · `/api/v1/*` 앞에 붙인다.
pub async fn local_only(req: Request, next: Next) -> Response {
    if !is_local_request(req.headers()) {
        return (StatusCode::FORBIDDEN, "local requests only").into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn h(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut m = HeaderMap::new();
        m.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        if let Some(o) = origin {
            m.insert(header::ORIGIN, HeaderValue::from_str(o).unwrap());
        }
        m
    }

    #[test]
    fn loopback_passes() {
        assert!(is_local_request(&h("127.0.0.1:7890", None)));
        assert!(is_local_request(&h(
            "localhost:7890",
            Some("http://localhost:5273")
        )));
        assert!(is_local_request(&h("[::1]:7890", None)));
        assert!(is_local_request(&h(
            "127.0.0.1:7890",
            Some("tauri://localhost")
        )));
    }

    #[test]
    fn rebinding_and_browser_blocked() {
        assert!(!is_local_request(&h("evil.example:7890", None)));
        assert!(!is_local_request(&h(
            "127.0.0.1:7890",
            Some("https://evil.example")
        )));
        assert!(!is_local_request(&h("127.0.0.1:7890", Some("null"))));
        assert!(!is_local_request(&h("127.0.0.1.evil.example", None)));
    }
}
