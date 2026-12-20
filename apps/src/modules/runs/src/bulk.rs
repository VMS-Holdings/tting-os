//! 여러 할 일에 같은 명세로 Run 을 한 번에 맡긴다 (`runs.start_many`).

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, ListFilter};
use tting_task_manager_base::refs::{parse_ref, to_ref};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;

use crate::model::NewRun;
use crate::service::service;

const LIMIT_DEFAULT: i64 = 20;
const LIMIT_MAX: i64 = 50;

#[derive(Debug, Deserialize)]
pub struct StartManyArgs {
    pub status: Option<String>,
    pub topic: Option<String>,
    pub q: Option<String>,
    /// 주면 필터 대신 이 할 일들
    pub refs: Option<Vec<String>>,
    pub note: String,
    pub role: Option<String>,
    pub model: Option<String>,
    pub limit: Option<i64>,
    /// 필터로 고를 때의 workspace (비우면 첫 workspace).
    pub workspace: Option<String>,
}

/// `{ started: [{ref, run}], skipped: [{ref, reason}] }` — 한 할 일이 실패해도 나머지는 맡긴다.
pub async fn start_many(ctx: &Arc<Ctx>, a: StartManyArgs) -> AppResult<Value> {
    if a.note.trim().is_empty() {
        return Err(AppError::invalid("note (the work spec) is empty"));
    }
    let role = a.role.filter(|r| !r.is_empty());
    if let Some(r) = &role {
        crate::rules::check_role(&ctx.config(), r)?;
    }
    let model = a.model.filter(|m| !m.is_empty());
    let limit = a.limit.unwrap_or(LIMIT_DEFAULT).clamp(1, LIMIT_MAX);
    let pool = ctx.app_sqlite()?;
    let ids: Vec<String> = match a.refs.filter(|r| !r.is_empty()) {
        Some(refs) => refs
            .iter()
            .take(limit as usize)
            .map(|r| parse_ref(r))
            .collect::<AppResult<_>>()?,
        None => tasks::list(
            pool,
            &ListFilter {
                kind: Some("task".into()),
                status: Some(
                    a.status
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "open".into()),
                ),
                topic: a.topic.filter(|t| !t.trim().is_empty()),
                q: a.q.filter(|q| !q.trim().is_empty()),
                limit: Some(limit),
                requests: None,
                workspace: Some(
                    a.workspace
                        .filter(|w| !w.trim().is_empty())
                        .unwrap_or_else(|| ctx.config().default_workspace().to_string()),
                ),
                project: None,
            },
        )
        .await?
        .into_iter()
        .map(|t| t.id)
        .collect(),
    };
    let svc = service(ctx);
    let (mut started, mut skipped) = (Vec::new(), Vec::new());
    for id in ids {
        let r = svc
            .request(NewRun {
                task_id: id.clone(),
                note: a.note.clone(),
                role: role.clone(),
                model: model.clone(),
                origin: "app".into(),
                ..Default::default()
            })
            .await;
        match r {
            Ok(run) => started.push(json!({"ref": to_ref(&id), "run": run.id})),
            Err(e) => skipped.push(json!({"ref": to_ref(&id), "reason": e.to_string()})),
        }
    }
    Ok(json!({"started": started, "skipped": skipped}))
}
