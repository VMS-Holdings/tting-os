//! 나에게 배정된 GitHub 이슈 · PR, 나에게 온 리뷰 요청, 나를 부른 글. 등록한 프로젝트 저장소가 아니어도 읽는다.
//! 배정된 것은 바로 할 일이고, 리뷰 요청과 나를 부른 글은 할 일인지 판정한다.

use chrono::{Duration, SecondsFormat};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

use super::{Comment, Reader, Work, called_since, closed_or_todo, gone, issue_of};
use crate::common::{parse_time, ptr_str, query};
use crate::github::{api_base, headers};

const PAGE: usize = 100;
const PAGES_MAX: usize = 5;
const LAG_MINUTES: i64 = 10;
#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    Assigned,
    Review,
    Called,
}

/// 사용자 토큰의 검색은 이슈와 PR 을 나눠 물어야 한다.
const SEARCHES: [(&str, Why); 5] = [
    ("is:issue assignee:@me", Why::Assigned),
    ("is:pr assignee:@me", Why::Assigned),
    ("is:pr review-requested:@me", Why::Review),
    ("is:issue mentions:@me", Why::Called),
    ("is:pr mentions:@me", Why::Called),
];

/// `None` 이면 이슈 모양이 아니다.
fn work(v: &Value, why: Why) -> Option<Work> {
    let repo = ptr_str(v, "/repository_url")?.split("/repos/").nth(1)?;
    let number = v.get("number").and_then(Value::as_i64)?;
    let closed = ptr_str(v, "/state") == Some("closed");
    let pr = v.get("pull_request");
    let merged = ptr_str(v, "/pull_request/merged_at").is_some();
    let draft = v.get("draft").and_then(Value::as_bool) == Some(true);
    let dropped = !merged && (pr.is_some() || ptr_str(v, "/state_reason") == Some("not_planned"));
    let status = match (closed, pr.is_some() && why == Why::Assigned) {
        (true, _) if dropped => "canceled",
        (true, _) => "done",
        (false, true) if draft => "in_progress",
        (false, true) => "in_review",
        (false, false) => "todo",
    };
    let state = if merged {
        "merged"
    } else {
        ptr_str(v, "/state").unwrap_or("open")
    };
    Some(Work {
        id: format!("{repo}#{number}"),
        title: ptr_str(v, "/title")?.into(),
        body: ptr_str(v, "/body")
            .filter(|b| !b.is_empty())
            .map(str::to_string),
        url: ptr_str(v, "/html_url").map(str::to_string),
        status: status.into(),
        source_status: state.into(),
        review: why == Why::Review,
        judge: why != Why::Assigned,
        from: ptr_str(v, "/user/login").map(str::to_string),
        created_at: parse_time(ptr_str(v, "/created_at")),
        updated_at: parse_time(ptr_str(v, "/updated_at")),
        ..Default::default()
    })
}

/// 남이 최근에 나를 부른 글인가.
fn calls(v: &Value, me: Option<&str>) -> bool {
    let text = ptr_str(v, "/body").unwrap_or_default().to_lowercase();
    let name = format!("@{}", me.unwrap_or_default()).to_lowercase();
    ptr_str(v, "/user/login") != me
        && parse_time(ptr_str(v, "/created_at")) > Some(called_since())
        && text.contains(&name)
}

fn called(issue: &Work, v: &Value, id: String) -> Work {
    Work {
        body: ptr_str(v, "/body").map(str::to_string),
        url: ptr_str(v, "/html_url").map(str::to_string),
        from: ptr_str(v, "/user/login").map(str::to_string),
        created_at: parse_time(ptr_str(v, "/created_at")),
        updated_at: parse_time(ptr_str(v, "/created_at")),
        status: "todo".into(),
        thread: Some(issue.id.clone()),
        id,
        ..issue.clone()
    }
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let token = r.tokens.access_token(&r.acc.name, None).await?;
    let headers = headers(&token);
    let get = |path: String| {
        let url = format!("{}/{path}", api_base());
        let headers = &headers;
        async move { r.http.request("GET", &url, headers, None).await }
    };
    let mut out: Vec<Work> = Vec::new();
    let mut calling: Vec<Value> = Vec::new();
    let recent = called_since().format("%Y-%m-%d");
    for (what, why) in SEARCHES {
        let q = match why {
            Why::Called => format!("is:open archived:false {what} updated:>={recent}"),
            _ => format!("is:open archived:false {what}"),
        };
        for page in 1..=PAGES_MAX {
            let (per, at) = (PAGE.to_string(), page.to_string());
            let args = query(&[("q", &q), ("per_page", &per), ("page", &at)]);
            let v = get(format!("search/issues?{args}")).await?;
            let items = v.get("items").and_then(Value::as_array);
            let items = items.ok_or_else(|| AppError::unavailable("GitHub: no search result"))?;
            for i in items {
                match work(i, why) {
                    Some(w) if out.iter().any(|o| o.id == w.id) => {}
                    Some(_) if why == Why::Called && calling.contains(i) => {}
                    Some(_) if why == Why::Called => calling.push(i.clone()),
                    Some(w) => out.push(w),
                    None => {}
                }
            }
            if items.len() < PAGE {
                break;
            }
        }
    }
    let lost = r.missing(&out);
    let me = match lost.is_empty() && calling.is_empty() {
        true => None,
        false => ptr_str(&get("user".into()).await?, "/login").map(str::to_string),
    };
    let has_me = |v: &Value, path: &str| {
        let list = v.pointer(path).and_then(Value::as_array);
        let mut names = list.into_iter().flatten().map(|u| ptr_str(u, "/login"));
        names.any(|n| n == me.as_deref())
    };
    for k in lost {
        // 나를 부른 글의 id 뒤에는 글의 자리가 붙는다. 리뷰 요청은 PR 그대로다
        let id = match k.judge && !k.review {
            true => issue_of(&k.id),
            false => &k.id,
        };
        let Some((repo, number)) = id.split_once('#') else {
            continue;
        };
        let Some(v) = gone(get(format!("repos/{repo}/issues/{number}")).await)? else {
            continue;
        };
        let why = match (k.review, k.judge) {
            (true, _) => Why::Review,
            (_, true) => Why::Called,
            _ => Why::Assigned,
        };
        let Some(mut w) = work(&v, why) else {
            continue;
        };
        // 검색 색인이 늦을 수 있어, 빠진 것은 원문에서 아직 내 일인지 다시 본다
        let closed = ptr_str(&v, "/state") == Some("closed");
        if k.review {
            if !closed {
                let asked = get(format!("repos/{repo}/pulls/{number}/requested_reviewers")).await?;
                if !has_me(&asked, "/users") {
                    w.status = "done".into();
                }
            }
        } else if k.judge {
            w = Work::still(k, closed_or_todo(&w), &w.source_status);
        } else if !closed && !has_me(&v, "/assignees") {
            continue;
        }
        out.push(w);
    }
    for i in &calling {
        // 마지막으로 읽은 뒤로 그대로인 글타래는 다시 읽지 않는다. 검색 색인은 조금 늦다
        let updated = parse_time(ptr_str(i, "/updated_at"));
        let read = r.last_read.map(|t| t - Duration::minutes(LAG_MINUTES));
        let Some(issue) = work(i, Why::Called).filter(|_| read.is_none() || updated > read) else {
            continue;
        };
        let Some((repo, number)) = issue.id.split_once('#') else {
            continue;
        };
        let stamp = called_since().to_rfc3339_opts(SecondsFormat::Secs, true);
        let args = query(&[("since", &stamp), ("per_page", "100")]);
        let v = get(format!("repos/{repo}/issues/{number}/comments?{args}")).await?;
        let comments = v.as_array().into_iter().flatten().map(|c| {
            let id = c.get("id").map(|id| format!("issuecomment-{id}"));
            (c, id.unwrap_or_default())
        });
        for (c, anchor) in std::iter::once((i, "body".to_string())).chain(comments) {
            let id = format!("{}#{anchor}", issue.id);
            if calls(c, me.as_deref()) && !r.known.iter().any(|k| k.id == id) {
                out.push(called(&issue, c, id));
            }
        }
    }
    for w in &mut out {
        let (Some(since), Some((repo, number))) = (r.comments_since(w), w.id.split_once('#'))
        else {
            continue;
        };
        let stamp = since.to_rfc3339_opts(SecondsFormat::Secs, true);
        let args = query(&[("since", &stamp), ("per_page", "100")]);
        let v = get(format!("repos/{repo}/issues/{number}/comments?{args}")).await?;
        w.comments = v
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some(Comment {
                    id: c.get("id")?.to_string(),
                    author: ptr_str(c, "/user/login").map(str::to_string),
                    body: ptr_str(c, "/body")?.into(),
                    at: parse_time(ptr_str(c, "/created_at"))?,
                })
            })
            .filter(|c| c.at > since)
            .collect();
    }
    Ok(out)
}
