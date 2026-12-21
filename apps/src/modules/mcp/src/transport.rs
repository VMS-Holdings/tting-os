//! 바깥 HTTP 경계. 원격 MCP · 계정 연결 · 수집기가 같이 쓰고, 시험은 `fake::FakeHttp` 나 로컬 가짜 서버를 쓴다.

use async_trait::async_trait;
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

#[derive(Debug, Clone)]
pub enum Body {
    Json(Value),
    Form(Vec<(String, String)>),
    /// XML · iCalendar 같은 글 본문과 그 `Content-Type`.
    Text {
        content_type: &'static str,
        text: String,
    },
}

#[async_trait]
pub trait Http: Send + Sync {
    async fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Value>;
    /// 상태 · 헤더 · 본문 그대로. 4xx · 5xx 도 오류로 바꾸지 않는다.
    async fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange>;
    /// 그림 같은 파일 하나. 로그인 헤더를 싣지 않는다.
    async fn bytes(&self, url: &str) -> AppResult<Vec<u8>>;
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
        let r = self.exchange(method, url, headers, body).await?;
        let line = || tting_task_manager_scrub::scrubbed_line(&r.body, 200);
        if r.status == 401 || r.status == 403 {
            return Err(AppError::forbidden(format!("{}: {}", r.status, line())));
        }
        if !r.ok() {
            return Err(AppError::unavailable(format!("{}: {}", r.status, line())));
        }
        serde_json::from_str(&r.body).map_err(|e| AppError::internal(format!("not JSON: {e}")))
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
            Some(Body::Text { content_type, text }) => {
                rb.header("Content-Type", content_type).body(text)
            }
            None => rb,
        };
        let resp = rb.send().await.map_err(|e| {
            AppError::unavailable(tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300))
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

    async fn bytes(&self, url: &str) -> AppResult<Vec<u8>> {
        // 받는 주소가 서명을 담고 있을 수 있어 오류에 적지 않는다
        let failed = |e: reqwest::Error| AppError::unavailable(e.without_url().to_string());
        let r = self.0.get(url).send().await.map_err(failed)?;
        if !r.status().is_success() {
            return Err(AppError::unavailable(format!("download: {}", r.status())));
        }
        Ok(r.bytes().await.map_err(failed)?.to_vec())
    }
}
