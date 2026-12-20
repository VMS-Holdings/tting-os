//! Finder 에서 플러그인 보기로 끈 파일. 웹뷰는 경로를 주지 않아 내용(원본 바이트)을 받아
//! 서버가 정한 플러그인 데이터 폴더 자리(`plugins.drop_target`)에 쓴다.

use std::io::Write;

use serde_json::{Value, json};
use tauri::State;
use tauri::ipc::{InvokeBody, Request};

use crate::rpc::Api;

pub(crate) const PLUGIN_HEADER: &str = "x-tting-task-manager-plugin";
pub(crate) const NAME_HEADER: &str = "x-tting-task-manager-name";

/// 헤더 값은 ASCII 만 실을 수 있어 화면이 `encodeURIComponent` 로 보낸다.
fn decode(raw: &str) -> Option<String> {
    url::form_urlencoded::parse(format!("v={raw}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty())
}

fn header(req: &Request<'_>, key: &str) -> Option<String> {
    decode(req.headers().get(key)?.to_str().ok()?)
}

/// 서버가 새로 만든 폴더 안 자리라 이미 있는 파일을 덮지 않는다.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
}

fn refused(code: &str, message: &str) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message } })
}

#[tauri::command]
pub(crate) async fn plugin_drop_file(
    api: State<'_, Api>,
    request: Request<'_>,
) -> Result<Value, ()> {
    let (Some(id), Some(name)) = (
        header(&request, PLUGIN_HEADER),
        header(&request, NAME_HEADER),
    ) else {
        return Ok(refused("invalid", "plugin and name headers are required"));
    };
    let InvokeBody::Raw(bytes) = request.body() else {
        return Ok(refused("invalid", "raw body expected"));
    };
    let env = api
        .call("plugins.drop_target", json!({ "id": id, "name": name }))
        .await;
    let Some(path) = env["value"]["path"].as_str().map(std::path::PathBuf::from) else {
        return Ok(env);
    };
    Ok(match write_new(&path, bytes) {
        Ok(()) => {
            json!({ "ok": true, "value": { "path": path, "name": path.file_name().map(|n| n.to_string_lossy()), "size": bytes.len() } })
        }
        Err(e) => refused("internal", &e.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_names_sent_with_encode_uri_component() {
        assert_eq!(
            decode("%ED%9A%8C%EC%9D%98%EB%A1%9D%20v2.txt").as_deref(),
            Some("회의록 v2.txt")
        );
        assert_eq!(decode("a%2Bb.txt").as_deref(), Some("a+b.txt"));
        assert_eq!(decode(""), None);
    }

    #[test]
    fn never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.txt");
        write_new(&p, b"one").unwrap();
        assert!(write_new(&p, b"two").is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"one");
    }
}
