//! 바깥 HTTP 경계. 수집기 · 계정 연결이 같이 쓰고, 시험은 [`crate::fake::FakeHttp`] 나 로컬 가짜 서버를 쓴다.

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};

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
    /// 상태 · 헤더 · 본문 그대로. 4xx · 5xx 도 오류로 바꾸지 않는다.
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

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

pub struct LiveHttp(reqwest::Client);

impl Default for LiveHttp {
    fn default() -> Self {
        Self(
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none())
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
        let line = || tting_os_scrub::scrubbed_line(&r.body, 200);
        if r.status == 401 || r.status == 403 {
            return Err(AppError::forbidden(format!("{}: {}", r.status, line())));
        }
        if !r.ok() {
            return Err(AppError::unavailable(format!("{}: {}", r.status, line())));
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
