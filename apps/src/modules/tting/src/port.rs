//! 좁은 포트 (03 §3-1): tting-os 가 실제로 부르는 연산만. 응답 원문의 나머지 칸은 `rest` 로 그대로 지나간다.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tting_os_base::AppResult;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    /// `AGENT` · `SKILL` · `WORKFLOW`
    pub kind: Option<String>,
    pub category: Option<String>,
    /// `LATEST` · `POPULAR`
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Publisher {
    pub id: Option<String>,
    pub display_name: Option<String>,
    pub official: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkuCard {
    pub sku_id: String,
    pub sku_kind: String,
    pub name: String,
    #[serde(default)]
    pub sale_mode: Option<String>,
    pub publisher: Publisher,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub items: Vec<SkuCard>,
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomeSection {
    /// `featured` · `official` · `popular` · `recent`
    pub key: String,
    pub items: Vec<SkuCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomePage {
    pub sections: Vec<HomeSection>,
    pub categories: Vec<Category>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    pub ref_kind: String,
    pub name_hint: String,
    pub required: bool,
    #[serde(default)]
    pub sort_order: Option<i64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Requirement {
    /// tting 응답에는 요구사항 키가 없어 순서로 만든다.
    pub fn key(&self, index: usize) -> String {
        format!("req-{}", self.sort_order.unwrap_or(index as i64))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkuDetail {
    pub sku_id: String,
    pub sku_kind: String,
    pub name: String,
    pub requirements: Vec<Requirement>,
    pub publisher: Publisher,
    #[serde(default)]
    pub sale_mode: Option<String>,
    #[serde(default)]
    pub workflow_name: Option<String>,
    #[serde(default)]
    pub stopped: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl SkuDetail {
    /// 클라우드 실행은 Workflow 상품만 된다 (공개 MCP 의 `run_workflow`).
    pub fn cloud_runnable(&self) -> bool {
        self.sku_kind == "WORKFLOW" && !self.stopped && self.workflow_name.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudRunRequest {
    pub sku_id: String,
    /// 상세의 `workflowName`. 내 tting 워크스페이스에서 같은 이름의 Workflow 를 찾는다.
    pub workflow_name: String,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowChoice {
    pub workflow_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Canceled,
}

impl RunState {
    pub fn parse(s: &str) -> Self {
        match s {
            "QUEUED" => Self::Queued,
            "RUNNING" => Self::Running,
            "SUCCEEDED" => Self::Succeeded,
            "CANCELED" => Self::Canceled,
            _ => Self::Failed,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
        }
    }

    pub fn done(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Canceled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudRun {
    /// tting 의 `historyId`.
    pub run_id: String,
    pub workflow_id: String,
    pub state: RunState,
    pub points: Option<i64>,
    /// 마지막 Agent 단계 출력 (`result.body.value`).
    pub result: Option<Value>,
    /// tting 쪽 산출 파일 참조 (내려받기는 앱 세션 표면이라 여기서 못 한다).
    pub artifacts: Vec<Value>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum RunStart {
    Started(CloudRun),
    /// 같은 이름의 Workflow 가 여럿이다. 하나를 골라 `workflow_id` 로 다시 부른다.
    Choose(Vec<WorkflowChoice>),
    /// 내 tting 워크스페이스에 아직 없다 (사거나 받지 않았다).
    NotOwned,
}

#[async_trait]
pub trait TtingMarket: Send + Sync {
    async fn home(&self, lang: &str) -> AppResult<HomePage>;
    async fn search(&self, q: &SearchQuery, lang: &str) -> AppResult<Page>;
    async fn sku(&self, sku_id: &str, lang: &str) -> AppResult<SkuDetail>;
    async fn run(&self, req: &CloudRunRequest) -> AppResult<RunStart>;
    async fn run_status(&self, workflow_id: &str, run_id: &str) -> AppResult<CloudRun>;
}
