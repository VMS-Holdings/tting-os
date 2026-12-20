//! 앱 서버 `/agent/call` 을 부르는 클라이언트. 봉투(`{ok, value | error}`)를 풀어 `AppError` 로 되살린다.

use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use crate::LANG_HEADER;

pub const CALL_PATH: &str = "/agent/call";
/// 앱 서버 RPC 중 가장 긴 것(대화 한 턴 기다리기)보다 조금 길게.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(125);
const OFFLINE_KEY: &str = "common.state.server_offline";
const TIMED_OUT_KEY: &str = "common.state.timed_out";

#[derive(Clone)]
pub struct AgentClient {
    http: reqwest::Client,
    url: String,
    path: String,
    keys: &'static [&'static str],
    screen: Option<String>,
}

impl AgentClient {
    pub fn new(base: &str, timeout: Duration) -> Self {
        Self {
            http: crate::loopback_client(Some(timeout)),
            url: join(base, CALL_PATH),
            path: CALL_PATH.into(),
            keys: &[],
            screen: None,
        }
    }

    pub fn path(mut self, path: &str) -> Self {
        let base = self.base().to_string();
        self.url = join(&base, path);
        self.path = path.into();
        self
    }

    /// 오류 봉투에서 되살릴 번역 키. 목록에 없는 키는 버리고 원문만 남긴다.
    pub fn keys(mut self, keys: &'static [&'static str]) -> Self {
        self.keys = keys;
        self
    }

    /// 화면이 누른 요청임을 보이는 값([`crate::SCREEN_HEADER`]).
    pub fn screen(mut self, token: &str) -> Self {
        self.screen = Some(token.to_string());
        self
    }

    pub fn set_base(&mut self, base: &str) {
        self.url = join(base, &self.path);
    }

    pub fn base(&self) -> &str {
        self.url.strip_suffix(&self.path).unwrap_or(&self.url)
    }

    /// 요청 몸을 그대로 보내고 응답 JSON 을 그대로 돌려준다 (배치 `{calls}` · 봉투를 화면에 넘길 때).
    pub async fn post(&self, lang: Option<&str>, body: &Value) -> Result<Value, reqwest::Error> {
        let mut req = self.http.post(&self.url).json(body);
        if let Some(l) = lang {
            req = req.header(LANG_HEADER, l);
        }
        if let Some(t) = &self.screen {
            req = req.header(crate::SCREEN_HEADER, t);
        }
        req.send().await?.json().await
    }

    /// 서버가 꺼져 있으면(접속 거절) `None`. 꺼졌을 때 다른 길로 갈 호출자가 쓴다.
    pub async fn call_if_up(&self, method: &str, args: Value) -> AppResult<Option<Value>> {
        let body = json!({ "method": method, "args": args });
        match self.post(None, &body).await {
            Ok(v) => open_envelope(v, self.keys).map(Some),
            Err(e) if e.is_connect() => Ok(None),
            Err(e) => Err(send_error(self.base(), &e)),
        }
    }

    pub async fn call(&self, lang: Option<&str>, method: &str, args: Value) -> AppResult<Value> {
        let body = json!({ "method": method, "args": args });
        let v = self
            .post(lang, &body)
            .await
            .map_err(|e| send_error(self.base(), &e))?;
        open_envelope(v, self.keys)
    }
}

/// 보낸 뒤 시간이 넘은 것은 서버가 아직 일하는 중일 수 있어 꺼짐과 나눈다.
pub fn send_error(base: &str, e: &reqwest::Error) -> AppError {
    if e.is_timeout() {
        AppError::unavailable(format!("request timed out ({base}): {e}"))
            .with_key(TIMED_OUT_KEY, Default::default())
    } else {
        AppError::unavailable(format!("server offline ({base}): {e}"))
            .with_key(OFFLINE_KEY, Default::default())
    }
}

pub fn open_envelope(v: Value, keys: &'static [&'static str]) -> AppResult<Value> {
    if v["ok"] == true {
        return Ok(v.get("value").cloned().unwrap_or(Value::Null));
    }
    Err(error_from(&v["error"], keys))
}

/// RPC 오류 봉투 `{code, key, vars, message}` → `AppError`. `keys` 안의 키만 되살린다.
pub fn error_from(e: &Value, keys: &'static [&'static str]) -> AppError {
    let msg = e["message"].as_str().unwrap_or("error").to_string();
    let err = match e["code"].as_str().unwrap_or_default() {
        "invalid" => AppError::invalid(msg),
        "not_found" => AppError::not_found(msg),
        "conflict" => AppError::conflict(msg),
        "forbidden" => AppError::forbidden(msg),
        "unavailable" => AppError::unavailable(msg),
        _ => AppError::internal(msg),
    };
    let key = e["key"].as_str().unwrap_or_default();
    match keys.iter().find(|k| **k == key) {
        Some(k) => err.with_key(k, e["vars"].as_object().cloned().unwrap_or_default()),
        None => err,
    }
}

fn join(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::{Rpc, rpc_route};

    #[test]
    fn restores_listed_keys_only() {
        const KEYS: &[&str] = &["server.error.a"];
        let e = error_from(
            &json!({"code": "forbidden", "key": "server.error.a", "vars": {"x": 1}, "message": "m"}),
            KEYS,
        );
        assert_eq!(
            (e.code(), e.key(), e.text()),
            ("forbidden", Some("server.error.a"), "m")
        );
        assert_eq!(e.vars()["x"], 1);
        let other = error_from(&json!({"code": "boom", "key": "server.error.b"}), KEYS);
        assert_eq!((other.code(), other.key()), ("internal", None));
    }

    #[tokio::test]
    async fn calls_rpc_and_reports_offline() {
        let mut rpc = Rpc::new();
        rpc.typed("echo", |v: Value| async move { Ok(v) });
        rpc.typed("slow", |_: Value| async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok::<Value, AppError>(Value::Null)
        });
        rpc.typed("fail", |_: Value| async move {
            Err::<Value, _>(AppError::not_found("nope"))
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = rpc_route(Arc::new(rpc));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });

        let c = AgentClient::new(&base, Duration::from_secs(5));
        assert_eq!(c.base(), base);
        let v = c.call(Some("ko"), "echo", json!({"a": 1})).await.unwrap();
        assert_eq!(v["a"], 1);
        let e = c.call(None, "fail", json!({})).await.unwrap_err();
        assert_eq!((e.code(), e.text()), ("not_found", "not found: nope"));

        // Windows 는 닫힌 포트에 연결을 두 번 더 시도해 거절을 2초쯤 뒤에 알린다
        let down = AgentClient::new("http://127.0.0.1:9", Duration::from_secs(10));
        let e = down.call(None, "echo", json!({})).await.unwrap_err();
        assert_eq!((e.code(), e.key()), ("unavailable", Some(OFFLINE_KEY)));

        let slow = AgentClient::new(&base, Duration::from_millis(200));
        let e = slow.call(None, "slow", json!({})).await.unwrap_err();
        assert_eq!((e.code(), e.key()), ("unavailable", Some(TIMED_OUT_KEY)));
    }
}
