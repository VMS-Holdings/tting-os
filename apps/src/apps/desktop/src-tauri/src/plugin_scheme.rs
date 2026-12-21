//! `tting-task-manager-plugin://<id>/<path>` — 플러그인 정적 UI. 플러그인마다 출처가 따로라 앱 렌더러 · 서버 RPC 에 닿지 못한다.
//! Windows WebView2 는 `http://tting-task-manager-plugin.<id>.localhost/<path>` 를 열고, wry 가 `tting-task-manager-plugin://<id>.localhost/<path>` 로 바꿔 넘긴다.

use std::path::{Component, Path, PathBuf};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder};

use crate::rpc::Api;

pub(crate) const SCHEME: &str = "tting-task-manager-plugin";

/// Windows 는 이 칸에도 앱을 부르는 다리를 넣는다. Tauri 가 스스로 답하는 명령(`plugin:…`)은 `guard` 를 지나지 않아, `ipc.localhost` 로 가는 길을 여기서 막는다.
const CSP: &str = "connect-src 'self' data: blob: https: wss: \
     http://localhost:* http://127.0.0.1:* ws://localhost:* ws://127.0.0.1:*";

pub(crate) fn handle<R: tauri::Runtime>(
    ctx: UriSchemeContext<'_, R>,
    req: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let api = ctx.app_handle().state::<Api>().inner().clone();
    tauri::async_runtime::spawn(async move {
        responder.respond(serve(&api, &req).await);
    });
}

/// URI → (플러그인 id, 파일 상대 경로).
pub(crate) fn split(uri: &tauri::http::Uri) -> Option<(String, String)> {
    let host = uri.host()?;
    let id = host.strip_suffix(".localhost").unwrap_or(host);
    let id_ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    id_ok.then(|| {
        let path = uri.path().trim_start_matches('/');
        (id.to_string(), path.to_string())
    })
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains('\\') {
        return None;
    }
    let rel = Path::new(rel);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let canon = root.join(rel).canonicalize().ok()?;
    canon
        .starts_with(root.canonicalize().ok()?)
        .then_some(canon)
}

fn content_type(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        _ => "application/octet-stream",
    }
}

fn reply(status: StatusCode, ct: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, ct)
        .header(header::CONTENT_SECURITY_POLICY, CSP)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(body)
        .unwrap_or_default()
}

async fn serve(api: &Api, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let not_found = || reply(StatusCode::NOT_FOUND, "text/plain", b"not found".to_vec());
    let Some((id, rel)) = split(req.uri()) else {
        return not_found();
    };
    let env = api
        .call("plugins.ui_root", serde_json::json!({ "id": id }))
        .await;
    let Some(root) = env["value"]["root"].as_str().map(PathBuf::from) else {
        return not_found();
    };
    let Some(file) = safe_join(&root, &rel).filter(|f| f.is_file()) else {
        return not_found();
    };
    match tokio::fs::read(&file).await {
        Ok(b) => reply(StatusCode::OK, content_type(&file), b),
        Err(_) => not_found(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_both_uri_forms() {
        let split = |u: &str| split(&u.parse().unwrap());
        let found = |id: &str, path: &str| Some((id.to_string(), path.to_string()));
        for os in ["", ".localhost"] {
            assert_eq!(
                split(&format!("{SCHEME}://hello{os}/index.html")),
                found("hello", "index.html")
            );
            assert_eq!(
                split(&format!("{SCHEME}://customer_service{os}/a/b.js?v=0.1.1")),
                found("customer_service", "a/b.js")
            );
            assert_eq!(split(&format!("{SCHEME}://Evil{os}/x")), None);
            assert_eq!(split(&format!("{SCHEME}://a.hello{os}/x")), None);
        }
    }

    /// 스크립트도 같은 답을 받아야 worker 에서 돌아가지 못한다.
    #[test]
    fn a_plugin_screen_cannot_reach_the_bridge() {
        for ct in ["text/html; charset=utf-8", "text/javascript; charset=utf-8"] {
            let r = reply(StatusCode::OK, ct, Vec::new());
            let csp = r.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap();
            let hosts: Vec<&str> = csp.split_whitespace().skip(1).collect();
            assert!(csp.starts_with("connect-src "), "{csp}");
            for open in ["*", "http:", "ipc:", "http://*", "http://*.localhost"] {
                assert!(!hosts.contains(&open), "{open} in {csp}");
            }
        }
    }

    #[test]
    fn refuses_escape() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("index.html"), "x").unwrap();
        assert!(safe_join(d.path(), "").is_some());
        assert!(safe_join(d.path(), "../etc/passwd").is_none());
        assert!(safe_join(d.path(), "/etc/passwd").is_none());
        assert!(safe_join(d.path(), "a\\..\\b").is_none());
    }
}
