//! 보강 바깥 경계: 모델 러너 · 앱 MCP `remember`. 시험은 가짜를 끼운다.

use std::sync::Arc;

use tting_os_base::AppResult;
use tting_os_config::{Config, Paths};
use tting_os_db::sqlx::PgPool;
use tting_os_mcp::ToolCaller;
use tting_os_model::JsonModel;
use tting_os_skills::Skills;

#[derive(Clone)]
pub struct EnrichEnv {
    pub pool: PgPool,
    pub config: Config,
    pub paths: Paths,
    pub skills: Skills,
    pub model: Arc<dyn JsonModel>,
    /// 모델이 쓰는 글의 언어(앱 언어).
    pub lang: String,
    /// 앱 서버 MCP — memory 가 app 에 쓰는 유일한 길(`remember`).
    pub app: Arc<dyn ToolCaller>,
}

impl EnrichEnv {
    pub fn system(&self, skill: &str) -> AppResult<String> {
        Ok(self
            .skills
            .require_section(&format!("enrich/{skill}"), "system")?
            .to_string())
    }
}
