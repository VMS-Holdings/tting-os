//! `tting-task-manager-page://file/<파일 id>`(Windows 는 `http://tting-task-manager-page.localhost/<파일 id>`): 대화가 만든 HTML 을 스크립트까지 돌려 보이는 곳.
//! 앱 화면의 CSP 는 문서 안 스크립트를 막으므로 출처를 따로 두고, 이 문서의 CSP 가 네트워크와 앱을 막는다.

use tauri::http::{Request, Response, StatusCode, Uri, header};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder};

use crate::rpc::Api;

pub(crate) const SCHEME: &str = "tting-task-manager-page";

/// 차트 라이브러리는 받아 오되 글 · 그림을 밖으로 내보낼 길은 두지 않는다.
const CSP: &str = "default-src 'none'; \
     script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' https://cdn.jsdelivr.net https://cdnjs.cloudflare.com https://unpkg.com; \
     style-src 'unsafe-inline' https://cdn.jsdelivr.net https://cdnjs.cloudflare.com https://unpkg.com; \
     img-src data: blob:; font-src data:; media-src data: blob:; connect-src data: blob:; \
     form-action 'none'; base-uri 'none'; frame-src 'none'; object-src 'none'; webrtc 'block'; sandbox allow-scripts";

/// CSP 의 `webrtc` 를 모르는 WebKit 에서도 연결을 열지 못하게 한다.
const NO_WEBRTC: &str = "<script>for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'WebTransport']) delete window[k]</script>";

pub(crate) fn handle<R: tauri::Runtime>(
    ctx: UriSchemeContext<'_, R>,
    req: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let api = ctx.app_handle().state::<Api>().inner().clone();
    tauri::async_runtime::spawn(async move {
        responder.respond(serve(&api, req.uri()).await);
    });
}

fn file_id(uri: &Uri) -> Option<&str> {
    let id = uri.path().trim_start_matches('/');
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then_some(id)
}

async fn serve(api: &Api, uri: &Uri) -> Response<Vec<u8>> {
    let Some(id) = file_id(uri) else {
        return reply(StatusCode::NOT_FOUND, Vec::new());
    };
    let env = api.call("chat.file", serde_json::json!({ "id": id })).await;
    let v = &env["value"];
    match (v["file"]["kind"].as_str(), v["text"].as_str()) {
        (Some("html"), Some(text)) => reply(StatusCode::OK, sealed(text).into_bytes()),
        _ => reply(StatusCode::NOT_FOUND, Vec::new()),
    }
}

/// 문서의 첫 스크립트보다 먼저 돌게 넣는다. doctype 앞에 두면 옛 방식으로 그려진다.
fn sealed(html: &str) -> String {
    let start = html.len()
        - html
            .trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
            .len();
    let doctype = html.as_bytes()[start..]
        .get(..9)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"<!doctype"));
    let at = match html[start..].find('>') {
        Some(end) if doctype => start + end + 1,
        _ => start,
    };
    format!("{}{NO_WEBRTC}{}", &html[..at], &html[at..])
}

fn reply(status: StatusCode, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_SECURITY_POLICY, CSP)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(body)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_id_is_served() {
        let id = |u: &str| file_id(&u.parse().unwrap()).map(str::to_owned);
        let some = Some("01MABDN5V8KBMJ95BAEAX8XT7M".to_owned());
        assert_eq!(
            id("tting-task-manager-page://file/01MABDN5V8KBMJ95BAEAX8XT7M"),
            some
        );
        assert_eq!(
            id("http://tting-task-manager-page.localhost/01MABDN5V8KBMJ95BAEAX8XT7M"),
            some
        );
        assert_eq!(id("tting-task-manager-page://file/../x"), None);
        assert_eq!(id("tting-task-manager-page://file/"), None);
    }

    #[test]
    fn the_guard_runs_first_and_keeps_the_doctype_in_front() {
        let page = "\n<!DOCTYPE html><html><script>x</script>";
        assert_eq!(
            sealed(page),
            format!("\n<!DOCTYPE html>{NO_WEBRTC}<html><script>x</script>")
        );
        assert_eq!(sealed("<p>한글</p>"), format!("{NO_WEBRTC}<p>한글</p>"));
        assert_eq!(sealed("한"), format!("{NO_WEBRTC}한"));
    }

    #[test]
    fn the_page_cannot_reach_out() {
        let r = reply(StatusCode::OK, b"<p>x".to_vec());
        let csp = r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        for closed in [
            "default-src 'none'",
            "connect-src data: blob:",
            "form-action 'none'",
            "sandbox allow-scripts",
        ] {
            assert!(csp.contains(closed), "{csp}");
        }
        assert!(!csp.contains("allow-same-origin"));
    }
}
