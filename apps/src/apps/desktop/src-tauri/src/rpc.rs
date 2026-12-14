//! 앱 서버 RPC — 데스크톱의 유일한 HTTP 클라이언트. 요청마다 화면 언어를 헤더로 싣는다.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

/// 설정 파일의 포트 (개발 덮어쓰기는 `TTING_OS_APP_PORT`).
pub fn ports() -> (u16, u16) {
    let paths = tting_os_config::Paths::from_env();
    let c = tting_os_config::load(&paths).unwrap_or_default();
    (
        tting_os_base::ports::env_port("TTING_OS_APP_PORT", c.ports.app),
        tting_os_base::ports::env_port("TTING_OS_MEMORY_PORT", c.ports.memory),
    )
}

pub fn bases() -> (String, String) {
    let host = tting_os_base::ports::HOST;
    let (app, mem) = ports();
    (
        format!("http://{host}:{app}"),
        format!("http://{host}:{mem}"),
    )
}

#[derive(Clone)]
pub struct Api {
    client: reqwest::Client,
    base: Arc<RwLock<String>>,
    lang: Arc<RwLock<String>>,
}

impl Api {
    pub fn new(lang: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(125))
            .no_proxy()
            .build()
            .expect("http client");
        Self {
            client,
            base: Arc::new(RwLock::new(bases().0)),
            lang: Arc::new(RwLock::new(lang)),
        }
    }

    pub fn base(&self) -> String {
        self.base.read().expect("base").clone()
    }

    /// 포트를 바꾼 뒤 다시 읽는다.
    pub fn refresh_base(&self) {
        *self.base.write().expect("base") = bases().0;
    }

    pub fn lang(&self) -> String {
        self.lang.read().expect("lang").clone()
    }

    pub fn set_lang(&self, lang: &str) {
        *self.lang.write().expect("lang") = lang.to_string();
    }

    /// 단건 호출. 전송 실패도 봉투(`ok:false`)로 돌려준다.
    pub async fn call(&self, method: &str, args: Value) -> Value {
        let body = json!({ "method": method, "args": args });
        match self.post(body).await {
            Ok(v) => v,
            Err(e) => unavailable(&e),
        }
    }

    pub async fn batch(&self, calls: Vec<Call>) -> Value {
        let n = calls.len();
        let body = json!({ "calls": calls.iter().map(|c| json!({"method": c.method, "args": c.args})).collect::<Vec<_>>() });
        match self.post(body).await {
            Ok(v) if v.get("results").is_some() => v,
            Ok(v) => json!({ "results": vec![unavailable(&format!("bad response: {v}")); n] }),
            Err(e) => json!({ "results": vec![unavailable(&e); n] }),
        }
    }

    async fn post(&self, body: Value) -> Result<Value, String> {
        let res = self
            .client
            .post(format!("{}/agent/call", self.base()))
            .header("x-tting-os-lang", self.lang())
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("app server unreachable: {e}"))?;
        res.json::<Value>()
            .await
            .map_err(|e| format!("bad response: {e}"))
    }
}

fn unavailable(msg: &str) -> Value {
    json!({ "ok": false, "error": { "code": "unavailable", "key": "common.state.server_offline", "message": msg } })
}

#[derive(Debug, Clone, Deserialize)]
pub struct Call {
    pub method: String,
    #[serde(default)]
    pub args: Value,
}
