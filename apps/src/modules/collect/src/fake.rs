//! 시험용 가짜 경계: 녹화한 JSON 을 URL 조각으로 돌려준다.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};

use std::sync::Arc;

use crate::env::{Secrets, Tokens};
pub use tting_os_accounts::fake::FakeHttp;

#[derive(Default)]
pub struct FakeSecrets {
    pub values: Mutex<BTreeMap<String, String>>,
}

impl FakeSecrets {
    pub fn with(account: &str, v: &str) -> Self {
        let s = Self::default();
        s.values
            .lock()
            .expect("lock")
            .insert(account.into(), v.into());
        s
    }
}

#[async_trait]
impl Secrets for FakeSecrets {
    async fn get(&self, account: &str) -> Option<String> {
        self.values.lock().expect("lock").get(account).cloned()
    }
    async fn set(&self, account: &str, value: &str) -> AppResult<()> {
        self.values
            .lock()
            .expect("lock")
            .insert(account.into(), value.into());
        Ok(())
    }
    async fn delete(&self, account: &str) -> AppResult<()> {
        self.values.lock().expect("lock").remove(account);
        Ok(())
    }
}

/// 키 저장소 값을 그대로 내주는 토큰 (갱신하지 않는다). 부른 계정은 `calls` 에 남는다.
pub struct FakeTokens {
    pub secrets: Arc<dyn Secrets>,
    pub calls: Mutex<Vec<(String, Option<String>)>>,
}

impl FakeTokens {
    pub fn new(secrets: Arc<dyn Secrets>) -> Self {
        Self {
            secrets,
            calls: Mutex::default(),
        }
    }
}

#[async_trait]
impl Tokens for FakeTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        self.calls
            .lock()
            .expect("lock")
            .push((account.into(), resource.map(str::to_string)));
        let raw = self
            .secrets
            .get(account)
            .await
            .ok_or_else(|| AppError::unavailable(crate::missing_token_note(account)))?;
        Ok(serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v["access_token"].as_str().map(str::to_string))
            .unwrap_or(raw))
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
