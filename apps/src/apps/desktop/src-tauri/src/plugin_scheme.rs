//! `tting-task-manager-plugin://<id>/<path>` — 플러그인 정적 UI. 플러그인마다 출처가 따로라 앱 렌더러 · 서버 RPC 에 닿지 못한다.
//! Windows WebView2 는 `http://tting-task-manager-plugin.localhost/<id>/<path>` 를 열고, wry 가 `tting-task-manager-plugin://localhost/<id>/<path>` 로 바꿔 넘긴다.

use std::path::{Component, Path, PathBuf};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder};

use crate::rpc::Api;

pub(crate) const SCHEME: &str = "tting-task-manager-plugin";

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
    let path = uri.path().trim_start_matches('/');
    let (id, rest) = if host == "localhost" {
        let (id, rest) = path.split_once('/').unwrap_or((path, ""));
        (id.to_string(), rest.to_string())
    } else {
        (host.to_string(), path.to_string())
    };
    let id_ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    id_ok.then_some((id, rest))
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
        let u: tauri::http::Uri = "tting-task-manager-plugin://hello/index.html"
            .parse()
            .unwrap();
        assert_eq!(split(&u), Some(("hello".into(), "index.html".into())));
        let u: tauri::http::Uri = "tting-task-manager-plugin://localhost/hello/a/b.js?v=0.1.1"
            .parse()
            .unwrap();
        assert_eq!(split(&u), Some(("hello".into(), "a/b.js".into())));
        let u: tauri::http::Uri = "tting-task-manager-plugin://Evil/x".parse().unwrap();
        assert_eq!(split(&u), None);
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
