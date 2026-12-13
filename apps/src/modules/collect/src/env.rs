//! 수집기 바깥 경계: HTTP · 토큰. 시험은 가짜(`fake`)를 끼운다.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};
use tting_os_config::{AccountConfig, Config};
use tting_os_db::sqlx::PgPool;
use tting_os_secrets::{SecretKey, SecretStore, SecretString};

#[derive(Debug, Clone)]
pub enum Body {
    Json(Value),
    Form(Vec<(String, String)>),
    /// WebDAV 요청 본문 (`application/xml`).
    Xml(String),
}

#[async_trait]
pub trait Http: Send + Sync {
    /// JSON 응답.
    async fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Value>;
    /// 글 응답 그대로 (CalDAV 의 XML · iCalendar).
    async fn request_text(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<String>;
    /// 상태 · 헤더 · 본문 그대로. 4xx · 5xx 도 오류로 바꾸지 않는다 (MCP 세션 · OAuth 찾기).
    async fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange>;
}

#[derive(Debug, Clone, Default)]
pub struct Exchange {
    pub status: u16,
    /// 헤더 이름은 소문자.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Exchange {
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// 계정 토큰 (키 저장소 `accounts/<계정>/*`, 05 §1).
#[async_trait]
pub trait Secrets: Send + Sync {
    async fn get(&self, account: &str) -> Option<String>;
    /// OAuth 갱신 결과 저장. 갱신은 수집기만, 처음 저장은 계정 연결(accounts)이 한다.
    async fn set(&self, account: &str, value: &str) -> AppResult<()>;
    /// 키체인 항목을 지운다. 없으면 그대로 성공.
    async fn delete(&self, account: &str) -> AppResult<()>;
}

pub struct LiveHttp(reqwest::Client);

impl Default for LiveHttp {
    fn default() -> Self {
        Self(
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("http client"),
        )
    }
}

#[async_trait]
impl Http for LiveHttp {
    async fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Value> {
        let text = self.request_text(method, url, headers, body).await?;
        serde_json::from_str(&text).map_err(|e| AppError::internal(format!("not JSON: {e}")))
    }

    async fn request_text(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<String> {
        let r = self.exchange(method, url, headers, body).await?;
        if r.status == 401 || r.status == 403 {
            return Err(AppError::forbidden(format!(
                "{}: {}",
                r.status,
                tting_os_scrub::scrubbed_line(&r.body, 200)
            )));
        }
        if !r.ok() {
            return Err(AppError::unavailable(format!(
                "{}: {}",
                r.status,
                tting_os_scrub::scrubbed_line(&r.body, 200)
            )));
        }
        Ok(r.body)
    }

    async fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange> {
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(AppError::internal)?;
        let mut rb = self.0.request(m, url);
        for (k, v) in headers {
            rb = rb.header(k, v);
        }
        rb = match body {
            Some(Body::Json(v)) => rb.json(&v),
            Some(Body::Form(f)) => rb.form(&f),
            Some(Body::Xml(x)) => rb
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(x),
            None => rb,
        };
        let resp = rb.send().await.map_err(|e| {
            AppError::unavailable(tting_os_scrub::scrubbed_line(&e.to_string(), 300))
        })?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_string(), v.to_str().ok()?.to_string())))
            .collect();
        let body = resp.text().await.map_err(AppError::internal)?;
        Ok(Exchange {
            status,
            headers,
            body,
        })
    }
}

/// 키 저장소의 계정 항목 (05 §1). OAuth 묶음(`accounts/<계정>/oauth`)이 있으면 그 JSON, 없으면 `accounts/<계정>/token`.
pub struct LiveSecrets {
    pub store: Arc<dyn SecretStore>,
}

fn secret_key(account: &str, kind: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&format!(
        "accounts/{}/{kind}",
        account.trim().to_ascii_lowercase()
    ))
}

#[async_trait]
impl Secrets for LiveSecrets {
    async fn get(&self, account: &str) -> Option<String> {
        for kind in ["oauth", "token"] {
            let k = secret_key(account, kind).ok()?;
            if let Ok(Some(v)) = self.store.get(&k).await
                && !v.is_empty()
            {
                return Some(v.expose().to_string());
            }
        }
        None
    }

    async fn set(&self, account: &str, value: &str) -> AppResult<()> {
        let k = secret_key(account, "oauth")?;
        self.store.set(&k, SecretString::new(value)).await
    }

    async fn delete(&self, account: &str) -> AppResult<()> {
        for kind in ["oauth", "token"] {
            self.store.delete(&secret_key(account, kind)?).await?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct CollectEnv {
    pub pool: PgPool,
    pub config: Config,
    pub http: Arc<dyn Http>,
    pub secrets: Arc<dyn Secrets>,
}

/// 계정 하나 (`<vault>_<source>`).
#[derive(Debug, Clone)]
pub struct Account {
    pub name: String,
    pub source: String,
    pub vault: Option<String>,
    pub collect_from: Option<DateTime<Utc>>,
    pub channels: Vec<String>,
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Account {
    pub fn from_config(name: &str, a: &AccountConfig) -> Self {
        Self {
            name: name.into(),
            source: a.source.clone(),
            vault: a.vault.clone(),
            collect_from: tting_os_store::parse_collect_from(a.collect_from.as_deref()),
            channels: a.channels.clone(),
            extra: a.extra.clone(),
        }
    }

    pub fn extra_str(&self, key: &str) -> Option<String> {
        self.extra
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }

    pub fn extra_list(&self, key: &str) -> Vec<String> {
        match self.extra.get(key) {
            Some(serde_yaml::Value::Sequence(s)) => s
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            Some(serde_yaml::Value::String(s)) => vec![s.clone()],
            _ => vec![],
        }
    }

    /// collect_from 이전이면 false.
    pub fn allows(&self, at: DateTime<Utc>) -> bool {
        self.collect_from.is_none_or(|f| at >= f)
    }
}

/// 계정 한 번 수집 결과.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub account: String,
    pub source: String,
    /// `ok` | `skipped` | `error`
    pub status: String,
    pub note: Option<String>,
    pub counts: BTreeMap<String, i64>,
}

impl Report {
    pub fn new(a: &Account) -> Self {
        Self {
            account: a.name.clone(),
            source: a.source.clone(),
            status: "ok".into(),
            ..Default::default()
        }
    }
    pub fn bump(&mut self, key: &str) {
        *self.counts.entry(key.to_string()).or_default() += 1;
    }
    pub fn add(&mut self, key: &str, n: i64) {
        *self.counts.entry(key.to_string()).or_default() += n;
    }
}
