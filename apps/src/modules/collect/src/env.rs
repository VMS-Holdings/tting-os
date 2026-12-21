//! 수집기 바깥 경계: HTTP · 토큰. 시험은 가짜(`fake`)를 끼운다.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{AccountConfig, Config};
use tting_task_manager_db::Store;
use tting_task_manager_mcp::Session;

pub use tting_task_manager_accounts::client::Tokens;
pub use tting_task_manager_mcp::{Body, Exchange, Http, LiveHttp};

#[derive(Clone)]
pub struct CollectEnv {
    pub store: Store,
    pub config: Config,
    pub http: Arc<dyn Http>,
    /// OAuth · API 키 토큰. 수집기는 갱신하지 않고 이것으로만 받는다.
    pub tokens: Arc<dyn Tokens>,
    pub mailbox: Arc<dyn tting_task_manager_mail::Mailbox>,
    pub feeds: Arc<dyn tting_task_manager_feed::Feeds>,
    pub kakaotalk: Arc<dyn tting_task_manager_kakaotalk::KakaoTalk>,
    pub teams: Arc<dyn tting_task_manager_teams::Teams>,
    pub chats: Arc<dyn tting_task_manager_chats::Chats>,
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
            collect_from: tting_task_manager_store::parse_collect_from(a.collect_from.as_deref()),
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

    /// 계정의 원격 MCP 세션. 토큰은 앱 서버의 단일 갱신자에게 받는다.
    pub async fn mcp<'a>(&self, http: &'a dyn Http, tokens: &dyn Tokens) -> AppResult<Session<'a>> {
        let url = self
            .extra_str("mcp_url")
            .ok_or_else(|| AppError::invalid(format!("{}: no mcp_url", self.name)))?;
        let token = tokens.access_token(&self.name, Some(&url)).await?;
        Session::open(http, &url, &token).await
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
