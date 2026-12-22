//! 내 일 읽기(Task MCP): 계정 하나에서 나에게 걸린 일의 지금 모습. 쓰기는 하지 않는다.
//! 커서 없이 열린 일을 매번 다 읽어, 한 회차를 놓쳐도 다음 회차에 맞는다.
//! 배정된 것은 바로 할 일이고, 나를 부른 글과 리뷰 요청(`judge`)은 할 일인지 앱이 판정한다.

mod figma;
mod figma_files;
mod github;
pub mod inbox;
mod jira;
mod linear;
mod notion;
mod notion_notices;
mod trello;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_accounts::providers::task_source;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, Person};
use tting_task_manager_db::Store;

use crate::env::{Account, Http, Tokens};

/// 메신저 · 메일은 모아 둔 글을 memory 에서 읽는다 ([`inbox`]).
const INBOX: [&str; 6] = ["slack", "imap", "gmail", "outlook", "kakaotalk", "teams"];
/// 나를 부른 글과 리뷰 요청은 이만큼 지난 것까지 받는다.
const CALLED_DAYS: i64 = 14;

/// 나에게 걸린 일 하나.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Work {
    /// 할 일의 `source_id`. 수집한 원문과 같은 값을 쓴다.
    pub id: String,
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
    /// 할 일 상태로 옮긴 값
    pub status: String,
    /// 원본이 부르는 상태 이름
    pub source_status: String,
    pub due: Option<NaiveDate>,
    pub priority: Option<String>,
    /// 나에게 온 리뷰 요청
    #[serde(default)]
    pub review: bool,
    /// 무슨 일을 알리는 글인가 (Notion)
    #[serde(default)]
    pub event: Option<Event>,
    /// 나에게 왔지만 할 일인지는 모른다
    #[serde(default)]
    pub judge: bool,
    /// 여러 변경을 모은 알림. 판정하지 않고 받은 것에만 둔다
    #[serde(default)]
    pub digest: bool,
    /// 원본에서 상태만 다시 읽었다. 나머지 칸은 지난번 그대로다
    #[serde(default)]
    pub status_only: bool,
    /// 보낸 이
    pub from: Option<String>,
    /// 같은 대화끼리 같은 값
    pub thread: Option<String>,
    /// 앱에서 열 수 있는 원문 (메일). 할 일의 `meta.origin` 이 된다.
    pub origin: Option<Value>,
    /// 원본에서 만든 시각. 할 일의 `created_at` 이 되고, 원본이 주지 않으면 가져온 때가 된다.
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    /// 지난번에 읽은 뒤 달린 댓글
    #[serde(default)]
    pub comments: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// 사람 칸(담당자 · 참석자 …)에 들어감
    Assigned,
    Mentioned,
    Commented,
    Edited,
}

impl Work {
    fn still(k: &Known, status: &str, source_status: &str) -> Self {
        Self {
            id: k.id.clone(),
            status: status.into(),
            source_status: source_status.into(),
            judge: true,
            status_only: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub author: Option<String>,
    pub body: String,
    pub at: DateTime<Utc>,
}

/// 이미 할 일로 만든, 지난번에 열려 있던 일.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    pub url: Option<String>,
    #[serde(default)]
    pub review: bool,
    #[serde(default)]
    pub judge: bool,
    pub updated_at: Option<DateTime<Utc>>,
    /// 댓글을 여기까지 읽었다
    pub seen_at: DateTime<Utc>,
}

pub(crate) struct Reader<'a> {
    pub http: &'a dyn Http,
    pub tokens: &'a dyn Tokens,
    pub acc: &'a Account,
    pub cfg: &'a Config,
    /// 모아 둔 글. 아직 열지 못했으면 없다
    pub store: Option<&'a Store>,
    /// 명부의 나
    pub me: Option<&'a Person>,
    pub known: &'a [Known],
    /// 이 계정을 마지막으로 다 읽은 때
    pub last_read: Option<DateTime<Utc>>,
}

impl Reader<'_> {
    /// 열린 목록에 없는, 전에 열려 있던 일.
    fn missing<'k>(&'k self, open: &[Work]) -> Vec<&'k Known> {
        self.known
            .iter()
            .filter(|k| !open.iter().any(|w| w.id == k.id))
            .collect()
    }

    /// 전에 읽은 뒤로 원본이 바뀐 일의 기준 시각. 처음 보는 일의 옛 댓글은 읽지 않는다.
    fn comments_since(&self, w: &Work) -> Option<DateTime<Utc>> {
        let k = self.known.iter().find(|k| k.id == w.id)?;
        (w.updated_at > k.updated_at).then_some(k.seen_at)
    }

    /// 연결한 사람의 id (`<워크스페이스>:<사람>` 이면 뒤쪽).
    fn my_id(&self) -> Option<String> {
        let id = self.identity("id")?;
        id.rsplit(':').next().map(str::to_string)
    }

    fn identity(&self, key: &str) -> Option<String> {
        self.acc
            .extra
            .get("identity")?
            .get(key)?
            .as_str()
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    }

    /// 사용자가 고른 데이터베이스 · 파일 링크.
    fn links(&self) -> Vec<String> {
        self.acc.extra_list(LINKS)
    }
}

/// 설정 `accounts.<계정>.task_links`.
pub const LINKS: &str = "task_links";

/// 판정할 것을 받는 기간의 시작. 이보다 오래 그대로인 것은 새로 받지 않는다.
pub fn called_since() -> DateTime<Utc> {
    Utc::now() - Duration::days(CALLED_DAYS)
}

/// Task MCP 로 쓸 수 있는 소스인가.
pub fn supports(source: &str) -> bool {
    task_source(source)
}

/// memory 가 모아 둔 글에서 읽는 소스인가.
pub fn is_inbox(source: &str) -> bool {
    INBOX.contains(&source)
}

/// 나를 부른 글이 달린 이슈 (`T-1#comment-…` → `T-1`, `acme/app#3#issuecomment-…` → `acme/app#3`).
fn issue_of(id: &str) -> &str {
    id.rsplit_once('#').map_or(id, |(issue, _)| issue)
}

/// 부른 글의 할 일은 그 이슈가 끝날 때 같이 끝난다.
fn closed_or_todo(issue: &Work) -> &str {
    match is_open(&issue.status) {
        true => "todo",
        false => &issue.status,
    }
}

/// 할 일인지 판정해야 하는 것도 오는 소스인가.
pub fn judges(source: &str) -> bool {
    is_inbox(source) || matches!(source, "linear" | "github" | "figma" | "notion")
}

/// 스스로 찾아 보고 있는 파일 수. 파일을 찾아야 하는 소스가 아니거나 아직 읽지 않았으면 없다.
pub fn files(source: &str, account: &str) -> Option<usize> {
    (source == "figma").then(|| figma_files::watched(account))?
}

/// 사용자가 지금 읽으라고 했다. 쉬엄쉬엄 읽는 소스도 다음 회차에 바로 읽는다.
pub async fn hurry(source: &str, account: &str) {
    if source == "notion" {
        notion_notices::hurry(account).await;
    }
}

/// `source` 가 읽을 수 있는 링크인가.
pub fn accepts_link(source: &str, url: &str) -> bool {
    match source {
        "notion" => notion::link_id(url).is_some(),
        "figma" => tting_task_manager_figma::place_of(url).is_some(),
        _ => false,
    }
}

/// 열린 내 일 전부와, `known` 가운데 더는 열려 있지 않은 것의 지금 상태.
/// `known` 인데 답에 없으면 원본에서 지워졌거나 내 일이 아니게 된 것이다. 다 읽지 못하면 오류다.
pub async fn read(
    http: &dyn Http,
    tokens: &dyn Tokens,
    cfg: &Config,
    store: Option<&Store>,
    acc: &Account,
    known: &[Known],
    last_read: Option<DateTime<Utc>>,
) -> AppResult<Vec<Work>> {
    let r = Reader {
        http,
        tokens,
        acc,
        cfg,
        store,
        me: cfg.me(),
        known,
        last_read,
    };
    match acc.source.as_str() {
        "linear" => linear::read(&r).await,
        "jira" => jira::read(&r).await,
        "github" => github::read(&r).await,
        "notion" => notion::read(&r).await,
        "figma" => figma::read(&r).await,
        "trello" => trello::read(&r).await,
        s => Err(AppError::invalid(format!("{s}: not a task source"))),
    }
}

/// 원본에서 지워진 것은 `None`, 나머지 실패는 그대로 오류.
fn gone(r: AppResult<Value>) -> AppResult<Option<Value>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            let t = e.text().to_lowercase();
            let missing = ["not found", "404", "could not find", "does not exist"];
            if missing.iter().any(|m| t.contains(m)) {
                Ok(None)
            } else {
                Err(e)
            }
        }
    }
}

/// 상태 이름으로 할 일 상태를 짐작한다 (상태 갈래를 주지 않는 원본: Trello 목록 · Notion 선택).
fn status_by_name(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["cancel", "취소", "보류", "キャンセル", "取消"]) {
        "canceled"
    } else if has(&["not started", "시작 전", "未着手", "未开始"]) {
        "todo"
    } else if has(&["done", "complete", "closed", "완료", "끝", "完了", "完成"]) {
        "done"
    } else if has(&["review", "검토", "리뷰", "レビュー", "审核"]) {
        "in_review"
    } else if has(&["progress", "doing", "진행", "작업 중", "進行", "进行"]) {
        "in_progress"
    } else if has(&["backlog", "백로그", "나중", "someday", "idea"]) {
        "backlog"
    } else {
        "todo"
    }
}

fn priority_by_name(name: &str) -> Option<String> {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let level = if has(&[
        "urgent", "highest", "critical", "긴급", "p0", "緊急", "紧急",
    ]) {
        "urgent"
    } else if has(&["high", "높음", "p1", "高"]) {
        "high"
    } else if has(&["medium", "normal", "보통", "중간", "p2", "中"]) {
        "medium"
    } else if has(&["low", "낮음", "p3", "低"]) {
        "low"
    } else {
        return None;
    };
    Some(level.into())
}

fn is_open(status: &str) -> bool {
    !matches!(status, "done" | "canceled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_to_states() {
        for (name, want) in [
            ("Not started", "todo"),
            ("시작 전", "todo"),
            ("Doing", "in_progress"),
            ("진행 중", "in_progress"),
            ("In review", "in_review"),
            ("완료", "done"),
            ("Canceled", "canceled"),
            ("Ideas", "backlog"),
            ("이번 주", "todo"),
        ] {
            assert_eq!(status_by_name(name), want, "{name}");
        }
        assert_eq!(priority_by_name("High 🔥").as_deref(), Some("high"));
        assert_eq!(priority_by_name("-"), None);
    }

    #[test]
    fn missing_is_not_a_failure() {
        assert!(
            gone(Err(AppError::unavailable("404: Not Found")))
                .unwrap()
                .is_none()
        );
        assert!(gone(Err(AppError::unavailable("timeout"))).is_err());
        assert!(gone(Err(AppError::forbidden("login expired"))).is_err());
    }

    #[test]
    fn sources() {
        for s in [
            "linear",
            "jira",
            "github",
            "notion",
            "figma",
            "trello",
            "slack",
            "imap",
            "gmail",
            "outlook",
            "kakaotalk",
            "teams",
        ] {
            assert!(supports(s), "{s}");
        }
        for s in ["gcal", "caldav", "ics", "smtp", "outlook_calendar", ""] {
            assert!(!supports(s), "{s}");
        }
        assert!(accepts_link(
            "figma",
            "https://www.figma.com/design/AbCdEfGhIjKlMnOpQrStUv/Home?node-id=1-2"
        ));
        assert!(!accepts_link("figma", "https://www.figma.com/files/team/1"));
        assert!(accepts_link(
            "notion",
            "https://app.notion.com/p/3809afa079ae80e18231f255763d2742?v=1"
        ));
        assert!(!accepts_link("notion", "https://notion.so/home"));
    }
}
