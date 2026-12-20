//! 내가 멤버인 Trello 카드 (공식 원격 MCP). 카드 응답의 필드 이름은 문서에 없어 아는 이름을 차례로 본다.
//! <https://github.com/atlassian/trello-mcp-server>

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use super::{Reader, Work, gone, is_open, status_by_name};
use crate::common::{parse_time, ptr_str};

const PAGES_MAX: usize = 10;

fn first<'a>(v: &'a Value, paths: &[&str]) -> Option<&'a str> {
    paths
        .iter()
        .find_map(|p| ptr_str(v, p))
        .filter(|s| !s.is_empty())
}

fn flag(v: &Value, paths: &[&str]) -> bool {
    paths
        .iter()
        .any(|p| v.pointer(p) == Some(&Value::Bool(true)))
}

/// 카드 ARI(`ari:cloud:trello::card/…/<카드>`)의 마지막 칸.
fn work(card: &Value) -> Option<Work> {
    let id = first(card, &["/objectId", "/id"])?.rsplit('/').next()?;
    let list = first(card, &["/list/name", "/listName"]).unwrap_or_default();
    let due = first(card, &["/due/date", "/due/dateTime", "/due"]);
    let status = if flag(
        card,
        &[
            "/dueComplete",
            "/due/complete",
            "/complete",
            "/isComplete",
            "/done",
        ],
    ) {
        "done"
    } else if flag(card, &["/closed", "/archived", "/isArchived"]) {
        "canceled"
    } else {
        status_by_name(list)
    };
    Some(Work {
        id: id.into(),
        title: first(card, &["/name", "/title"])?.into(),
        body: first(card, &["/desc", "/description", "/description/text"]).map(str::to_string),
        url: first(card, &["/url", "/shortUrl"]).map(str::to_string),
        status: status.into(),
        source_status: list.into(),
        due: parse_time(due).map(tting_task_manager_base::time::kst_date),
        updated_at: parse_time(first(
            card,
            &["/lastActivityAt", "/dateLastActivity", "/updatedAt"],
        )),
        ..Default::default()
    })
}

/// 카드 목록: `cards` · `results` · `items` 아래거나 배열 그대로.
fn cards(v: &Value) -> AppResult<Vec<&Value>> {
    let list = ["/cards", "/results", "/items", "/cards/nodes", ""]
        .iter()
        .find_map(|p| v.pointer(p).and_then(Value::as_array));
    let list = list.ok_or_else(|| AppError::unavailable("Trello: no card list"))?;
    Ok(list.iter().map(|c| c.get("card").unwrap_or(c)).collect())
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let mut s = r.acc.mcp(r.http, r.tokens).await?;
    let me = s
        .call("trelloReadMember", json!({"action": "get_me"}))
        .await?;
    let name = first(&me, &["/username", "/member/username"]);
    let name = name.ok_or_else(|| AppError::unavailable("Trello: unknown member"))?;
    let mut out: Vec<Work> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES_MAX {
        let mut args =
            json!({"action": "search_cards", "query": format!("member:{name}"), "limit": 100});
        if let Some(c) = &cursor {
            args["cursor"] = json!(c);
        }
        let v = s.call("trelloSearch", args).await?;
        let page = cards(&v)?;
        let read: Vec<Work> = page.iter().filter_map(|c| work(c)).collect();
        if read.len() < page.len() {
            return Err(AppError::unavailable("Trello: unexpected card format"));
        }
        out.extend(read);
        cursor = first(&v, &["/nextCursor", "/pageInfo/endCursor"]).map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    // 끝낸 카드도 검색에 나온다. 새로 들일 것은 열린 것뿐이다.
    out.retain(|w| is_open(&w.status) || r.known.iter().any(|k| k.id == w.id));
    for k in r.missing(&out) {
        let Some(url) = &k.url else { continue };
        let args = json!({"action": "get", "cardIdOrUrl": url});
        let Some(v) = gone(s.call("trelloReadCard", args).await)? else {
            continue;
        };
        // 검색 색인이 늦을 수 있어, 열려 있으면 그대로 내 것으로 둔다
        out.extend(work(v.get("card").unwrap_or(&v)));
    }
    Ok(out)
}
