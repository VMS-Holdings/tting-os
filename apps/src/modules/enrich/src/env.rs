//! 보강 바깥 경계: 모델 러너 · 앱 MCP `remember`. 시험은 가짜를 끼운다.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_config::{Config, Paths};
use tting_os_db::sqlx::PgPool;
use tting_os_mcp::McpClient;
use tting_os_skills::Skills;

#[async_trait]
pub trait ModelRunner: Send + Sync {
    /// (결과 JSON, 비용 USD)
    async fn run(
        &self,
        model: &str,
        system: &str,
        input: &str,
        schema: &Value,
    ) -> AppResult<(Value, f64)>;
}

pub struct LiveModel {
    pub timeout: Duration,
}

#[async_trait]
impl ModelRunner for LiveModel {
    async fn run(
        &self,
        model: &str,
        system: &str,
        input: &str,
        schema: &Value,
    ) -> AppResult<(Value, f64)> {
        let out = tting_os_model::run_json(tting_os_model::ModelCall {
            model,
            system,
            input,
            schema,
            timeout: self.timeout,
        })
        .await?;
        Ok((out.value, out.cost_usd))
    }
}

/// 앱 서버 MCP — memory 가 app 에 쓰는 유일한 길 (`remember`).
#[async_trait]
pub trait AppMcp: Send + Sync {
    /// 성공 시 응답 JSON. 서버가 꺼져 있으면 `Unavailable`.
    async fn remember(&self, args: Value) -> AppResult<Value>;
}

pub struct LiveAppMcp(McpClient);

impl Default for LiveAppMcp {
    fn default() -> Self {
        Self(McpClient::new(
            &tting_os_base::ports::app_base_url(),
            Duration::from_secs(30),
        ))
    }
}

#[async_trait]
impl AppMcp for LiveAppMcp {
    async fn remember(&self, args: Value) -> AppResult<Value> {
        self.0.call_tool("remember", args).await
    }
}

#[derive(Clone)]
pub struct EnrichEnv {
    pub pool: PgPool,
    pub config: Config,
    pub paths: Paths,
    pub skills: Skills,
    pub model: Arc<dyn ModelRunner>,
    pub app: Arc<dyn AppMcp>,
}

impl EnrichEnv {
    pub fn system(&self, skill: &str) -> AppResult<String> {
        Ok(self
            .skills
            .require_section(&format!("enrich/{skill}"), "system")?
            .to_string())
    }
}
