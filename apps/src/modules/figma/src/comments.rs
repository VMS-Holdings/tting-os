//! 파일의 댓글. 답글은 `parent_id` 로 첫 댓글에 달린다.
//! <https://developers.figma.com/docs/rest-api/comments-endpoints/>

use chrono::{DateTime, Utc};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

use crate::api::Api;

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub id: String,
    /// 답글이면 첫 댓글
    pub parent: Option<String>,
    pub by_id: String,
    pub by: String,
    pub text: String,
    pub at: Option<DateTime<Utc>>,
    pub resolved: bool,
    pub node: Option<String>,
}

fn comment(c: &Value) -> Option<Comment> {
    let text = |p: &str| {
        let s = c.pointer(p)?.as_str()?.trim();
        (!s.is_empty()).then(|| s.to_string())
    };
    Some(Comment {
        id: text("/id")?,
        parent: text("/parent_id"),
        by_id: text("/user/id").unwrap_or_default(),
        by: text("/user/handle").unwrap_or_default(),
        text: text("/message").unwrap_or_default(),
        at: text("/created_at")
            .and_then(|t| DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| t.to_utc()),
        resolved: text("/resolved_at").is_some(),
        node: text("/client_meta/node_id"),
    })
}

pub async fn comments(api: &Api<'_>, file: &str) -> AppResult<Vec<Comment>> {
    let v = api.get(&format!("/files/{file}/comments"), &[]).await?;
    let all = v["comments"].as_array();
    let all = all.ok_or_else(|| AppError::unavailable("Figma: no comment list"))?;
    Ok(all.iter().filter_map(comment).collect())
}

/// `root` 와 그 답글, 오래된 것부터.
pub fn thread_of<'c>(all: &'c [Comment], root: &'c Comment) -> Vec<&'c Comment> {
    let mut out = vec![root];
    let mine = |c: &&Comment| c.parent.as_deref() == Some(root.id.as_str());
    out.extend(all.iter().filter(mine));
    out[1..].sort_by_key(|c| c.at);
    out
}
