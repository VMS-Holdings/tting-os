//! 보강 바깥 경계: 모델 러너 · 앱 MCP `remember`. 시험은 가짜를 끼운다.

use std::sync::Arc;

use tting_task_manager_base::AppResult;
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_db::Store;
use tting_task_manager_mcp::ToolCaller;
use tting_task_manager_model::JsonModel;
use tting_task_manager_skills::Skills;

#[derive(Clone)]
pub struct EnrichEnv {
    pub store: Store,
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
    /// 단계의 지침. `{{language}}` 자리에는 앱 언어의 이름이 들어간다.
    pub fn system(&self, skill: &str) -> AppResult<String> {
        self.skills.render(
            &format!("enrich/{skill}"),
            "system",
            &tting_task_manager_skills::slots! {"language" => tting_task_manager_i18n::language_label(&self.lang)},
        )
    }
}
