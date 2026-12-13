//! 시험용 가짜 경계: 녹화한 JSON 을 URL 조각으로 돌려준다.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};

use crate::env::{Body, Exchange, Http, Secrets};

/// `(method, url 조각, 응답)` 중 처음 맞는 것. 부른 URL 은 `calls` 에 남는다.
#[derive(Default)]
pub struct FakeHttp {
    pub routes: Vec<(String, String, Value)>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeHttp {
    pub fn route(mut self, method: &str, contains: &str, v: Value) -> Self {
        self.routes.push((method.into(), contains.into(), v));
        self
    }
}

#[async_trait]
impl Http for FakeHttp {
    async fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Value> {
        self.answer(method, url, headers, body)
    }

    /// 응답이 JSON 문자열이면 그 글 그대로.
    async fn request_text(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<String> {
        Ok(match self.answer(method, url, headers, body)? {
            Value::String(s) => s,
            v => v.to_string(),
        })
    }

    /// 응답이 `{"__status", "__headers", "__body"}` 이면 그 모양 그대로, 아니면 200 · 본문.
    async fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange> {
        let v = self.answer(method, url, headers, body)?;
        let text = |v: &Value| match v {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        let Some(status) = v.get("__status").and_then(Value::as_u64) else {
            return Ok(Exchange {
                status: 200,
                headers: vec![],
                body: text(&v),
            });
        };
        Ok(Exchange {
            status: status as u16,
            headers: v
                .get("__headers")
                .and_then(Value::as_object)
                .map(|h| {
                    h.iter()
                        .map(|(k, v)| (k.to_ascii_lowercase(), text(v)))
                        .collect()
                })
                .unwrap_or_default(),
            body: v.get("__body").map(text).unwrap_or_default(),
        })
    }
}

impl FakeHttp {
    fn answer(
        &self,
        method: &str,
        url: &str,
        _headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Value> {
        let b = match &body {
            Some(Body::Json(v)) => v.to_string(),
            Some(Body::Form(f)) => format!("{f:?}"),
            Some(Body::Xml(x)) => x.clone(),
            None => String::new(),
        };
        self.calls
            .lock()
            .expect("lock")
            .push(format!("{method} {url} {b}"));
        self.routes
            .iter()
            .find(|(m, c, _)| m == method && (url.contains(c.as_str()) || b.contains(c.as_str())))
            .map(|(_, _, v)| v.clone())
            .ok_or_else(|| AppError::unavailable(format!("fake: no route {method} {url}")))
    }
}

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

/// `tests/fixtures/<name>.json` 읽기.
pub fn fixture(dir: &Path, name: &str) -> Value {
    let p = dir.join(format!("{name}.json"));
    serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("fixture {}", p.display())),
    )
    .expect("fixture json")
}
