//! 모아 둔 메시지 · 메일 가운데 나에게 온 것: 나를 부른 메시지와 사람이 보낸 메일 · Notion 알림 메일. memory 쪽이 읽어 할 일 쪽에 준다.

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_db::Store;
use tting_task_manager_store::items::{self, Item};
use tting_task_manager_store::notices;

use super::{Comment, Known, Work, called_since, is_open};

const CALLS_MAX: i64 = 300;
const REPLIES_MAX: i64 = 100;
const TITLE_CHARS: usize = 120;

/// `account` 로 나에게 온 최근 글과 `known` 의 지금 상태. 보강이 이미 닫은 요청은 새로 내지 않는다.
pub async fn mine(store: &Store, account: &str, known: &[Known]) -> AppResult<Vec<Work>> {
    let Some(me) = items::me_person(store).await? else {
        return Ok(vec![]);
    };
    let keep: Vec<String> = known.iter().map(|k| k.id.clone()).collect();
    let calls = items::calls_to(store, account, &me.id, called_since(), keep, CALLS_MAX).await?;
    let mut out = Vec::new();
    for m in calls {
        let k = known.iter().find(|k| k.id == m.source_id);
        let ask = items::find_by_source(store, "agent", &format!("ask:{}", m.id)).await?;
        let status = ask.as_ref().and_then(|a| a.status.clone());
        let status = status.unwrap_or_else(|| "todo".into());
        if !is_open(&status) && k.is_none() {
            continue;
        }
        let comments = match k {
            Some(k) => replies(store, &m, k).await?,
            None => vec![],
        };
        let writer = items::author_of(store, &m.id).await?.and_then(|p| p.title);
        let from = writer.or_else(|| {
            let from = ["/from/name", "/from/email"];
            let found = from.iter().find_map(|p| m.meta.pointer(p)?.as_str());
            found.map(str::to_string)
        });
        let first_line = m.body.as_deref().and_then(|b| b.trim().lines().next());
        let title = ask.as_ref().and_then(|a| a.title.clone());
        let title = title.or(m.title.clone()).or(first_line.map(str::to_string));
        let mail = (m.kind == "mail")
            .then(|| json!({"kind": "mail", "key": m.id, "title": m.title, "from": from}));
        out.push(Work {
            title: clip_line(&title.unwrap_or_default(), TITLE_CHARS),
            url: m.url.clone().filter(|u| u.starts_with("http")),
            source_status: status.clone(),
            status,
            due: ask.and_then(|a| a.due),
            judge: true,
            digest: notices::is_digest(&m),
            from,
            thread: m.meta_str("thread_key").map(str::to_string),
            created_at: m.created_at,
            updated_at: comments
                .iter()
                .map(|c| c.at)
                .max()
                .max(k.and_then(|k| k.updated_at))
                .max(m.created_at),
            origin: mail,
            comments,
            body: m.body,
            id: m.source_id,
            ..Default::default()
        });
    }
    Ok(out)
}

/// 마지막으로 본 글 뒤의 글. 늦게 모은 글도 빠지지 않게 읽은 때가 아니라 글의 시각으로 가른다.
async fn replies(store: &Store, first: &Item, k: &Known) -> AppResult<Vec<Comment>> {
    let Some(thread) = first.meta.get("thread_key").and_then(Value::as_str) else {
        return Ok(vec![]);
    };
    let since = k.updated_at.unwrap_or(k.seen_at);
    let found = items::thread_messages_after(store, thread, since, REPLIES_MAX).await?;
    let mut out = Vec::new();
    for m in found.into_iter().filter(|m| m.id != first.id) {
        let (Some(at), Some(body)) = (m.created_at, m.body) else {
            continue;
        };
        out.push(Comment {
            author: items::author_of(store, &m.id).await?.and_then(|p| p.title),
            id: m.source_id,
            body,
            at,
        });
    }
    Ok(out)
}
