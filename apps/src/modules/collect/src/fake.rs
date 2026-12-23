//! 시험용 가짜 경계: 녹화한 JSON 을 URL 조각으로 돌려준다.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::Value;
use tting_task_manager_base::AppResult;

use crate::env::Tokens;
pub use tting_task_manager_mail::fake::FakeMailbox;
pub use tting_task_manager_mcp::fake::FakeHttp;

/// 계정별 저장 값을 그대로 내주는 토큰 (갱신하지 않는다). OAuth 묶음 JSON 이면 `access_token` 만.
/// 부른 계정은 `calls` 에 남는다.
#[derive(Default)]
pub struct FakeTokens {
    pub values: Mutex<BTreeMap<String, String>>,
    pub calls: Mutex<Vec<(String, Option<String>)>>,
}

impl FakeTokens {
    pub fn with(self, account: &str, value: &str) -> Self {
        self.values
            .lock()
            .expect("tokens lock")
            .insert(account.into(), value.into());
        self
    }
}

#[async_trait]
impl Tokens for FakeTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        self.calls
            .lock()
            .expect("calls lock")
            .push((account.into(), resource.map(str::to_string)));
        let raw = self
            .values
            .lock()
            .expect("tokens lock")
            .get(account)
            .cloned()
            .ok_or_else(|| tting_task_manager_accounts::client::not_connected(account))?;
        Ok(serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v["access_token"].as_str().map(str::to_string))
            .unwrap_or(raw))
    }

    async fn secret(&self, account: &str) -> AppResult<tting_task_manager_secrets::SecretString> {
        self.values
            .lock()
            .expect("tokens lock")
            .get(account)
            .map(tting_task_manager_secrets::SecretString::new)
            .ok_or_else(|| tting_task_manager_accounts::client::not_connected(account))
    }
}

/// `tests/fixtures/<name>.json` 읽기.
pub fn fixture(dir: &Path, name: &str) -> Value {
    let p = dir.join(format!("{name}.json"));
    serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("fixture {}", p.display())),
    )
    .expect("fixture json")
}

/// Linear MCP 의 한쪽 이름만 아는 서버를 흉내 낸다: `new_names` 가 `false` 면 새 이름을, `true` 면 옛 이름을
/// 부를 때 「없는 도구」라고 답한다. 다른 응답보다 먼저 맞도록 `http` 의 맨 앞에 둔다.
pub fn linear_knowing(new_names: bool, http: FakeHttp) -> FakeHttp {
    let mut unknown = FakeHttp::default();
    for t in tting_task_manager_accounts::linear::TOOLS {
        let gone = if new_names { t.old } else { t.new };
        let error =
            serde_json::json!({"code": -32602, "message": format!("Tool {gone} not found")});
        let body = serde_json::json!({"jsonrpc": "2.0", "id": 1, "error": error});
        unknown = unknown.route(
            "POST",
            &format!("\"name\":\"{gone}\""),
            serde_json::json!({"__status": 200, "__body": body}),
        );
    }
    unknown.routes.extend(http.routes);
    unknown
}
