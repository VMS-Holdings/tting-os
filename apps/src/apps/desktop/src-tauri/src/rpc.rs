//! 앱 서버 RPC — 데스크톱의 유일한 HTTP 클라이언트. 요청마다 화면 언어를 헤더로 싣는다.

use std::sync::{Arc, RwLock};

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, ids::new_id};
use tting_task_manager_config::PortSettings;
use tting_task_manager_server_kit::{AgentClient, DEFAULT_TIMEOUT, send_error};

pub(crate) fn ports() -> PortSettings {
    let paths = tting_task_manager_config::Paths::from_env();
    tting_task_manager_config::load(&paths)
        .unwrap_or_default()
        .ports
}

#[derive(Clone)]
pub(crate) struct Api {
    client: Arc<RwLock<AgentClient>>,
    lang: Arc<RwLock<String>>,
    screen: String,
}

impl Api {
    pub(crate) fn new(lang: String) -> Self {
        // ULID 하나에 난수 80비트가 들어 있다.
        let screen = [new_id(), new_id()].concat();
        let client = AgentClient::new(&ports().app_url(), DEFAULT_TIMEOUT).screen(&screen);
        Self {
            client: Arc::new(RwLock::new(client)),
            screen,
            lang: Arc::new(RwLock::new(lang)),
        }
    }

    /// 앱 서버를 띄울 때 표준 입력으로 넘기는 값.
    pub(crate) fn screen(&self) -> &str {
        &self.screen
    }

    fn client(&self) -> AgentClient {
        self.client.read().expect("client lock").clone()
    }

    pub(crate) fn base(&self) -> String {
        self.client().base().to_string()
    }

    /// 포트를 바꾼 뒤 다시 읽는다.
    pub(crate) fn refresh_base(&self) {
        self.client
            .write()
            .expect("client lock")
            .set_base(&ports().app_url());
    }

    pub(crate) fn lang(&self) -> String {
        self.lang.read().expect("lang lock").clone()
    }

    pub(crate) fn set_lang(&self, lang: &str) {
        *self.lang.write().expect("lang lock") = lang.to_string();
    }

    /// 단건 호출. 전송 실패도 봉투(`ok:false`)로 돌려준다.
    pub(crate) async fn call(&self, method: &str, args: Value) -> Value {
        let c = self.client();
        let body = json!({ "method": method, "args": args });
        match c.post(Some(&self.lang()), &body).await {
            Ok(v) => v,
            Err(e) => failed(send_error(c.base(), &e)),
        }
    }

    pub(crate) async fn batch(&self, calls: Vec<Call>) -> Value {
        let c = self.client();
        let n = calls.len();
        let body = json!({ "calls": calls.iter().map(|c| json!({"method": c.method, "args": c.args})).collect::<Vec<_>>() });
        let err = match c.post(Some(&self.lang()), &body).await {
            Ok(v) if v.get("results").is_some() => return v,
            Ok(v) => offline_key(AppError::unavailable(format!("bad response: {v}"))),
            Err(e) => send_error(c.base(), &e),
        };
        json!({ "results": vec![failed(err); n] })
    }
}

fn offline_key(e: AppError) -> AppError {
    e.with_key("common.state.server_offline", Default::default())
}

fn failed(e: AppError) -> Value {
    json!({ "ok": false, "error": e.body() })
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Call {
    method: String,
    #[serde(default)]
    args: Value,
}
