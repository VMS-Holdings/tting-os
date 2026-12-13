//! `api.tting.ai` 공개 마켓 표면(로그인 없음) + 공개 MCP(OAuth) 로 [`TtingMarket`] 을 만든다.

use std::sync::Arc;

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tting_os_accounts::client::Tokens;
use tting_os_accounts::http::Http;
use tting_os_accounts::mcp::Session;
use tting_os_base::{AppError, AppResult};

use crate::paths;
use crate::port::{
    CloudRun, CloudRunRequest, HomePage, HomeSection, InstallRecord, Page, RunStart, RunState,
    SearchQuery, SkuCard, SkuDetail, Snapshot, TtingMarket, WorkflowChoice,
};
use crate::{ACCOUNT, signed_out};

const HOME_SECTION_SIZE: u32 = 12;

pub struct LiveTting {
    pub api_url: String,
    pub mcp_url: String,
    pub http: Arc<dyn Http>,
    pub tokens: Arc<dyn Tokens>,
}

fn unavailable(why: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("tting: {why}"))
        .with_key("server.error.tting_unavailable", Default::default())
}

fn contract(path: &str, e: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("tting response {path}: {e}")).keyed(
        "server.error.tting_contract",
        "path",
        path,
    )
}

fn query(q: &SearchQuery) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    for (k, val) in [
        ("q", &q.q),
        ("kind", &q.kind),
        ("category", &q.category),
        ("sort", &q.sort),
        ("cursor", &q.cursor),
    ] {
        if let Some(s) = val.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            v.push((k, s.to_string()));
        }
    }
    if let Some(l) = q.limit {
        v.push(("limit", l.to_string()));
    }
    v
}

/// MCP 도구가 업무 거절(`isError`)로 돌려준 코드를 화면 문구로.
fn tool_error(e: AppError) -> AppError {
    let text = e.to_string();
    match () {
        _ if matches!(e, AppError::Forbidden(_)) => signed_out(),
        _ if text.contains("RUN_PACK_EXHAUSTED") => AppError::conflict(text)
            .with_key("server.error.market_run_pack_exhausted", Default::default()),
        _ if text.contains("AI_CONSENT_REQUIRED") => AppError::forbidden(text).with_key(
            "server.error.market_ai_consent_required",
            Default::default(),
        ),
        _ if text.contains("SKU_TAKEN_DOWN") => {
            AppError::conflict(text).with_key("server.error.market_taken_down", Default::default())
        }
        _ => e,
    }
}

impl LiveTting {
    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
        lang: &str,
    ) -> AppResult<T> {
        let mut url = url::Url::parse(&format!("{}{path}", self.api_url.trim_end_matches('/')))
            .map_err(|e| AppError::invalid(format!("tting api_url: {e}")))?;
        if !params.is_empty() {
            url.query_pairs_mut().extend_pairs(params);
        }
        let headers = [
            ("Accept".to_string(), "application/json".to_string()),
            ("Accept-Language".to_string(), lang.to_string()),
        ];
        let r = self
            .http
            .exchange("GET", url.as_str(), &headers, None)
            .await
            .map_err(unavailable)?;
        if r.status == 404 {
            return Err(AppError::not_found(format!("tting {path}"))
                .with_key("server.error.market_sku_not_found", Default::default()));
        }
        if !r.ok() {
            return Err(unavailable(format!("{path} {}", r.status)));
        }
        serde_json::from_str(&r.body).map_err(|e| contract(path, e))
    }

    async fn session(&self) -> AppResult<Session<'_>> {
        let token = self
            .tokens
            .access_token(ACCOUNT, Some(&self.mcp_url))
            .await?;
        Session::open(self.http.as_ref(), &self.mcp_url, &token)
            .await
            .map_err(tool_error)
    }

    async fn cards(
        &self,
        path: &str,
        params: &[(&str, String)],
        lang: &str,
    ) -> AppResult<Vec<SkuCard>> {
        Ok(self.get::<Page>(path, params, lang).await?.items)
    }
}

#[derive(serde::Deserialize)]
struct Items<T> {
    items: Vec<T>,
}

#[async_trait]
impl TtingMarket for LiveTting {
    async fn home(&self, lang: &str) -> AppResult<HomePage> {
        let limit = ("limit", HOME_SECTION_SIZE.to_string());
        let popular_q = [limit.clone(), ("sort", "POPULAR".to_string())];
        let (featured, official, popular, recent, categories) = tokio::try_join!(
            self.cards(paths::FEATURED, &[], lang),
            self.cards(paths::OFFICIAL_LISTINGS, std::slice::from_ref(&limit), lang),
            self.cards(paths::LISTINGS, &popular_q, lang),
            self.cards(paths::LISTINGS, std::slice::from_ref(&limit), lang),
            self.get::<Items<crate::port::Category>>(paths::CATEGORIES, &[], lang),
        )?;
        let sections = [
            ("featured", featured),
            ("official", official),
            ("popular", popular),
            ("recent", recent),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(key, items)| HomeSection {
            key: key.into(),
            items,
        })
        .collect();
        Ok(HomePage {
            sections,
            categories: categories.items,
        })
    }

    async fn search(&self, q: &SearchQuery, lang: &str) -> AppResult<Page> {
        self.get(paths::LISTINGS, &query(q), lang).await
    }

    async fn sku(&self, sku_id: &str, lang: &str) -> AppResult<SkuDetail> {
        self.get(&paths::listing(sku_id), &[], lang).await
    }

    async fn snapshot(&self, _sku_id: &str, _revision: i64) -> AppResult<Snapshot> {
        Err(
            AppError::unavailable("tting has no snapshot export yet (09 M1)").with_key(
                "server.error.market_snapshot_unavailable",
                Default::default(),
            ),
        )
    }

    async fn record_install(&self, _req: &InstallRecord) -> AppResult<Option<String>> {
        Ok(None)
    }

    async fn run(&self, req: &CloudRunRequest) -> AppResult<RunStart> {
        let mut s = self.session().await?;
        let listed = s
            .call(paths::TOOL_LIST_WORKFLOWS, json!({}))
            .await
            .map_err(tool_error)?;
        let all: Vec<WorkflowChoice> = listed
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some(WorkflowChoice {
                    workflow_id: w.get("workflowId")?.as_str()?.to_string(),
                    name: w.get("name")?.as_str()?.to_string(),
                })
            })
            .collect();
        let target = match &req.workflow_id {
            Some(id) => all.into_iter().find(|w| &w.workflow_id == id),
            None => {
                let mut same: Vec<_> = all
                    .into_iter()
                    .filter(|w| w.name.trim() == req.workflow_name.trim())
                    .collect();
                if same.len() > 1 {
                    return Ok(RunStart::Choose(same));
                }
                same.pop()
            }
        };
        let Some(w) = target else {
            return Ok(RunStart::NotOwned);
        };
        let v = s
            .call(
                paths::TOOL_RUN_WORKFLOW,
                json!({"workflowId": w.workflow_id}),
            )
            .await
            .map_err(tool_error)?;
        let run_id = v
            .get("historyId")
            .and_then(Value::as_str)
            .ok_or_else(|| contract(paths::TOOL_RUN_WORKFLOW, "no historyId"))?;
        Ok(RunStart::Started(CloudRun {
            run_id: run_id.to_string(),
            workflow_id: w.workflow_id,
            state: RunState::parse(v["runState"].as_str().unwrap_or("QUEUED")),
            points: None,
            result: None,
            artifacts: vec![],
            error: None,
        }))
    }

    async fn run_status(&self, workflow_id: &str, run_id: &str) -> AppResult<CloudRun> {
        let mut s = self.session().await?;
        let v = s
            .call(
                paths::TOOL_GET_WORKFLOW_RUN,
                json!({"workflowId": workflow_id, "historyId": run_id}),
            )
            .await
            .map_err(tool_error)?;
        let state = v
            .get("runState")
            .and_then(Value::as_str)
            .ok_or_else(|| contract(paths::TOOL_GET_WORKFLOW_RUN, "no runState"))?;
        let error = ["errorCode", "errorMessage"]
            .iter()
            .filter_map(|k| v.get(*k).and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(": ");
        Ok(CloudRun {
            run_id: run_id.to_string(),
            workflow_id: workflow_id.to_string(),
            state: RunState::parse(state),
            points: v.get("points").and_then(Value::as_i64),
            result: v
                .pointer("/result/body/value")
                .cloned()
                .filter(|r| !r.is_null()),
            artifacts: v
                .get("artifacts")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            error: (!error.is_empty()).then_some(error),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_params_skip_blanks() {
        let q = SearchQuery {
            q: Some("  ".into()),
            kind: Some("WORKFLOW".into()),
            limit: Some(5),
            ..Default::default()
        };
        assert_eq!(
            query(&q),
            vec![("kind", "WORKFLOW".to_string()), ("limit", "5".to_string())]
        );
    }

    #[test]
    fn tool_errors_keyed() {
        let e = tool_error(AppError::unavailable("run_workflow: RUN_PACK_EXHAUSTED"));
        assert_eq!(e.key(), Some("server.error.market_run_pack_exhausted"));
        let e = tool_error(AppError::forbidden("MCP login expired (401)"));
        assert_eq!(e.key(), Some("server.error.tting_signed_out"));
    }
}
