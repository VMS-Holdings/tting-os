//! `api.tting.ai` 공개 마켓 표면(로그인 없음) + 공개 MCP(OAuth) 로 [`TtingMarket`] 을 만든다.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Body, Exchange, Http, Session};

use crate::paths;
use crate::port::{
    CloudRun, CloudRunRequest, HomePage, HomeSection, Page, RunStart, RunState, SearchQuery,
    SkuCard, SkuDetail, TtingMarket, WorkflowChoice,
};
use crate::{ACCOUNT, signed_out};

const HOME_SECTION_SIZE: u32 = 12;
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// 이 일에 필요한 스코프(`mcp:write`)가 없는 옛 로그인에 서버가 403 과 함께 주는 코드.
const SCOPE_FORBIDDEN: &str = "OAUTH_SCOPE_FORBIDDEN";

/// 주소 하나가 살아 있는가.
#[derive(Debug, serde::Serialize)]
pub struct Health {
    pub id: &'static str,
    pub url: String,
    pub ok: bool,
    /// 대답의 HTTP 상태. 대답이 없으면 `None`.
    pub status: Option<u16>,
    pub ms: u64,
}

pub struct LiveTting {
    pub api_url: String,
    pub mcp_url: String,
    pub http: Arc<dyn Http>,
    pub tokens: Arc<dyn Tokens>,
}

pub(crate) fn unavailable(why: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("tting: {why}"))
        .with_key("server.error.tting_unavailable", Default::default())
}

pub(crate) fn contract(path: &str, e: impl std::fmt::Display) -> AppError {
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

/// 로그인하지 않았거나 다시 로그인해야 하면 [`signed_out`].
fn account_error(e: AppError) -> AppError {
    match e.key() {
        Some(k) if tting_task_manager_accounts::client::is_account_key(k) => signed_out(),
        _ => e,
    }
}

/// MCP 도구가 업무 거절(`isError`)로 돌려준 코드를 화면 문구로.
fn tool_error(e: AppError) -> AppError {
    let text = e.to_string();
    if matches!(e, AppError::Forbidden(_)) {
        signed_out()
    } else if text.contains("RUN_PACK_EXHAUSTED") {
        AppError::conflict(text)
            .with_key("server.error.market_run_pack_exhausted", Default::default())
    } else if text.contains("AI_CONSENT_REQUIRED") {
        AppError::forbidden(text).with_key(
            "server.error.market_ai_consent_required",
            Default::default(),
        )
    } else if text.contains("SKU_TAKEN_DOWN") {
        AppError::conflict(text).with_key("server.error.market_taken_down", Default::default())
    } else {
        e
    }
}

impl LiveTting {
    /// 로그인 없이 두 주소를 불러 본다. MCP 는 로그인을 요구하는 대답(401 · 405)도 살아 있는 것이다.
    pub async fn check(&self) -> [Health; 2] {
        let api = format!(
            "{}{}",
            self.api_url.trim_end_matches('/'),
            paths::CATEGORIES
        );
        let up = |s: u16| (200..300).contains(&s);
        let (api, mcp) = tokio::join!(
            self.knock("api", &self.api_url, &api, up),
            self.knock("mcp", &self.mcp_url, &self.mcp_url, |s| up(s)
                || matches!(s, 401 | 405)),
        );
        [api, mcp]
    }

    async fn knock(
        &self,
        id: &'static str,
        shown: &str,
        url: &str,
        up: impl Fn(u16) -> bool,
    ) -> Health {
        let start = Instant::now();
        let answer = tokio::time::timeout(CHECK_TIMEOUT, self.http.exchange("GET", url, &[], None));
        let status = answer.await.ok().and_then(Result::ok).map(|r| r.status);
        Health {
            id,
            url: shown.into(),
            ok: status.is_some_and(up),
            status,
            ms: start.elapsed().as_millis() as u64,
        }
    }

    pub(crate) fn url(&self, path: &str, params: &[(&str, String)]) -> AppResult<url::Url> {
        let mut url = url::Url::parse(&format!("{}{path}", self.api_url.trim_end_matches('/')))
            .map_err(|e| AppError::invalid(format!("tting api_url: {e}")))?;
        if !params.is_empty() {
            url.query_pairs_mut().extend_pairs(params);
        }
        Ok(url)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
        lang: &str,
    ) -> AppResult<T> {
        let url = self.url(path, params)?;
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

    pub(crate) async fn token(&self) -> AppResult<String> {
        let token = self.tokens.access_token(ACCOUNT, Some(&self.mcp_url));
        token.await.map_err(account_error)
    }

    /// 로그인의 MCP 토큰을 받는 REST 경로를 부른다. 401 이면 토큰을 한 번 갱신해 다시 부르고, 그래도 401 이거나
    /// 로그인에 이 일의 스코프가 없으면(403 `OAUTH_SCOPE_FORBIDDEN`) 다시 로그인하게 한다.
    pub async fn call(
        &self,
        method: &str,
        path: &str,
        params: &[(&str, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange> {
        let url = self.url(path, params)?;
        let call = async |token: &str| {
            let headers = [
                ("Accept".to_string(), "application/json".to_string()),
                ("Authorization".to_string(), format!("Bearer {token}")),
            ];
            self.http
                .exchange(method, url.as_str(), &headers, body.clone())
                .await
                .map_err(unavailable)
        };
        let mut token = self.token().await?;
        let mut r = call(&token).await?;
        if r.status == 401 {
            let renewed = self.tokens.renew(ACCOUNT, &token).await;
            token = renewed.map_err(account_error)?;
            r = call(&token).await?;
        }
        if r.status == 401 || scope_missing(&r) {
            self.tokens.expire(ACCOUNT, &token).await?;
            return Err(signed_out());
        }
        Ok(r)
    }

    async fn session(&self) -> AppResult<Session<'_>> {
        let token = self.token().await?;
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

fn scope_missing(r: &Exchange) -> bool {
    r.status == 403 && r.json()["code"] == SCOPE_FORBIDDEN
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
