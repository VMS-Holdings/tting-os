//! 최근에 나를 언급한 Figma 댓글. 원격 MCP 는 허용된 앱만 받아 REST 와 개인 토큰으로 읽는다.
//! <https://developers.figma.com/docs/rest-api/comments-endpoints/>

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};

use super::{Comment, Reader, Work, called_since, gone};
use crate::common::{parse_time, ptr_str};

pub(crate) const API: &str = "https://api.figma.com/v1";
const TITLE_CHARS: usize = 120;

static FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^https://(?:www\.)?figma\.com/(?:design|file|board|slides|proto|make)/([0-9A-Za-z]{22,128})(?:/branch/([0-9A-Za-z]{22,128}))?",
    )
    .expect("figma file")
});

pub(super) fn file_key(url: &str) -> Option<String> {
    let c = FILE.captures(url.trim())?;
    c.get(2).or(c.get(1)).map(|m| m.as_str().to_string())
}

fn mentions(message: &str, me: &Me) -> bool {
    message.contains(&format!("@{}", me.handle)) || message.contains(&me.id)
}

struct Me {
    id: String,
    handle: String,
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let (Some(id), Some(handle)) = (r.identity("id"), r.identity("label")) else {
        return Err(AppError::unavailable("Figma: unknown user, reconnect"));
    };
    let me = Me { id, handle };
    let token = r.tokens.access_token(&r.acc.name, None).await?;
    let headers = [("X-Figma-Token".to_string(), token)];
    let mut out = Vec::new();
    for key in r.links().iter().filter_map(|l| file_key(l)) {
        let url = format!("{API}/files/{key}/comments");
        let Some(v) = gone(r.http.request("GET", &url, &headers, None).await)? else {
            continue;
        };
        let all = v.get("comments").and_then(Value::as_array);
        let all = all.ok_or_else(|| AppError::unavailable("Figma: no comment list"))?;
        out.extend(threads(r, &key, all, &me));
    }
    Ok(out)
}

/// 댓글 묶음마다 하나. 풀렸거나 오래된 묶음은 이미 할 일로 만든 것만 낸다.
fn threads(r: &Reader<'_>, file: &str, all: &[Value], me: &Me) -> Vec<Work> {
    let parent = |c: &Value| {
        ptr_str(c, "/parent_id")
            .filter(|p| !p.is_empty())
            .map(str::to_string)
    };
    let text = |c: &Value| {
        ptr_str(c, "/message")
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let by_me = |c: &Value| ptr_str(c, "/user/id") == Some(me.id.as_str());
    let mut out = Vec::new();
    for root in all.iter().filter(|c| parent(c).is_none()) {
        let Some(id) = ptr_str(root, "/id") else {
            continue;
        };
        let mut thread = vec![root];
        thread.extend(all.iter().filter(|c| parent(c).as_deref() == Some(id)));
        let Some(call) = thread.iter().find(|c| !by_me(c) && mentions(&text(c), me)) else {
            continue;
        };
        let resolved = ptr_str(root, "/resolved_at").is_some();
        let key = format!("{file}:{id}");
        let at = |c: &&Value| parse_time(ptr_str(c, "/created_at"));
        let old = resolved || at(call) < Some(called_since());
        if old && !r.known.iter().any(|k| k.id == key) {
            continue;
        }
        let mut w = Work {
            title: clip(&text(call).replace('\n', " "), TITLE_CHARS),
            body: Some(text(call)),
            url: Some(format!("https://www.figma.com/design/{file}?#{id}")),
            status: if resolved { "done" } else { "todo" }.into(),
            source_status: if resolved { "resolved" } else { "open" }.into(),
            judge: true,
            from: ptr_str(call, "/user/handle").map(str::to_string),
            created_at: at(call),
            updated_at: thread.iter().filter_map(at).max(),
            id: key,
            ..Default::default()
        };
        if let Some(since) = r.comments_since(&w) {
            w.comments = thread
                .iter()
                .filter_map(|c| {
                    Some(Comment {
                        id: ptr_str(c, "/id")?.into(),
                        author: ptr_str(c, "/user/handle").map(str::to_string),
                        body: text(c),
                        at: at(c)?,
                    })
                })
                .filter(|c| c.at > since)
                .collect();
        }
        out.push(w);
    }
    out
}
