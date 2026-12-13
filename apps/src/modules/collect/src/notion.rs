//! Notion: search 로 최근 고친 문서. `meeting_notes` DB 의 문서는 본문까지 받아 E3 대상(meta.meeting).
//! 계정에 `mcp_url` 이 있으면 Notion MCP(계정 연결의 OAuth 로그인)로 **새로 만든 문서**를 모은다
//! — 최근 고친 순 정렬은 Notion Business 요금제에서만 되고, 만든 날짜 필터는 모든 요금제에서 된다.

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::NewItem;
use tting_os_store::{items, ops};

use crate::Collector;
use crate::common::{parse_time, ptr_str, record_link_refs, save};
use crate::env::{Account, Body, CollectEnv, Report};
use crate::mcp;
use crate::oauth::{RefreshStyle, access_token};

pub const API: &str = "https://api.notion.com/v1/";
pub const TOKEN_URL: &str = "https://api.notion.com/v1/oauth/token";
const VERSION: &str = "2022-06-28";
pub const MCP_URL: &str = "https://mcp.notion.com/mcp";
/// MCP 검색 한 번에 받는 최대 문서 수.
const MCP_PAGE: u32 = 50;

pub struct Notion;

fn norm_id(s: &str) -> String {
    s.replace('-', "").to_lowercase()
}

/// 페이지 제목 (type=title 속성).
pub fn page_title(page: &Value) -> String {
    page.get("properties")
        .and_then(Value::as_object)
        .and_then(|props| {
            props
                .values()
                .find(|p| p.get("type").and_then(Value::as_str) == Some("title"))
        })
        .and_then(|p| p.get("title").and_then(Value::as_array))
        .map(|rt| {
            rt.iter()
                .filter_map(|t| t.get("plain_text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// 블록 목록 → 평문.
pub fn blocks_text(blocks: &Value) -> String {
    let mut out = Vec::new();
    for b in blocks
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(t) = b.get("type").and_then(Value::as_str) else {
            continue;
        };
        let text: String = b
            .pointer(&format!("/{t}/rich_text"))
            .and_then(Value::as_array)
            .map(|rt| {
                rt.iter()
                    .filter_map(|x| x.get("plain_text").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        if !text.is_empty() {
            out.push(
                if t.starts_with("bulleted") || t.starts_with("to_do") || t.starts_with("numbered")
                {
                    format!("- {text}")
                } else {
                    text
                },
            );
        }
    }
    out.join("\n")
}

#[async_trait]
impl Collector for Notion {
    fn source(&self) -> &'static str {
        "notion"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        if acc.extra_str("mcp_url").is_some() {
            return collect_mcp(env, acc, rep).await;
        }
        let pool = &env.pool;
        let token = access_token(env, &acc.name, TOKEN_URL, RefreshStyle::JsonBasic).await?;
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("Notion-Version".to_string(), VERSION.to_string()),
        ];
        let meeting_dbs: Vec<String> = acc
            .extra_list("meeting_notes")
            .iter()
            .map(|s| norm_id(s))
            .collect();
        let sub =
            ops::ensure_subscription(pool, &acc.name, "notion", "account", &acc.name, None).await?;
        let now = Utc::now();
        let since = ops::get_cursor(pool, &sub.id)
            .await?
            .and_then(|c| parse_time(Some(&c)))
            .or(acc.collect_from)
            .unwrap_or_else(|| now - Duration::days(14));
        let mut latest = since;
        let mut start: Option<String> = None;
        'pages: for _ in 0..10 {
            let mut body = json!({"filter": {"property": "object", "value": "page"}, "sort": {"direction": "descending", "timestamp": "last_edited_time"}, "page_size": 100});
            if let Some(c) = &start {
                body["start_cursor"] = json!(c);
            }
            let v = env
                .http
                .request(
                    "POST",
                    &format!("{API}search"),
                    &headers,
                    Some(Body::Json(body)),
                )
                .await?;
            for page in v
                .get("results")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let edited =
                    parse_time(page.get("last_edited_time").and_then(Value::as_str)).unwrap_or(now);
                if edited <= since {
                    break 'pages;
                }
                latest = latest.max(edited);
                let id = page
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let parent_db = ptr_str(&page, "/parent/database_id").map(norm_id);
                let meeting = parent_db.as_ref().is_some_and(|d| meeting_dbs.contains(d));
                let text = if meeting {
                    match env
                        .http
                        .request(
                            "GET",
                            &format!("{API}blocks/{id}/children?page_size=100"),
                            &headers,
                            None,
                        )
                        .await
                    {
                        Ok(b) => Some(blocks_text(&b)),
                        Err(e) => {
                            tracing::debug!(error = %e, "notion 블록 실패");
                            None
                        }
                    }
                } else {
                    None
                };
                let actor = match ptr_str(&page, "/last_edited_by/id") {
                    Some(u) => items::person_for(pool, "notion", u).await?,
                    None => None,
                };
                let item = save(
                    pool,
                    acc,
                    rep,
                    NewItem {
                        kind: "doc".into(),
                        title: Some(page_title(&page)),
                        body: text.clone(),
                        source: "notion".into(),
                        source_id: id.clone(),
                        account: Some(acc.name.clone()),
                        url: page.get("url").and_then(Value::as_str).map(str::to_string),
                        tags: if meeting { vec!["meeting".into()] } else { vec![] },
                        meta: json!({"meeting": meeting, "database_id": parent_db, "thread_key": format!("notion:{id}")}),
                        created_at: parse_time(page.get("created_time").and_then(Value::as_str)),
                        updated_at: Some(edited),
                        ..Default::default()
                    },
                    actor.as_deref(),
                    "edit",
                    edited,
                )
                .await?;
                if meeting {
                    rep.bump("meeting_notes");
                }
                if let Some(t) = &text {
                    record_link_refs(pool, &item, t, rep).await?;
                }
            }
            if v.get("has_more").and_then(Value::as_bool) != Some(true) {
                break;
            }
            start = v
                .get("next_cursor")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        ops::set_sync(pool, &sub.id, Some(&latest.to_rfc3339()), "ok", None).await?;
        Ok(())
    }
}

fn pick<'a>(tools: &[String], names: &[&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|n| tools.iter().any(|t| t == n))
}

/// 회의록인가: 상위 경로에 회의록 · meeting 이 있거나, 부모 데이터 소스가 `meeting_notes` 에 있다.
pub fn is_meeting(hit: &Value, meeting_ids: &[String]) -> bool {
    let path = hit.get("path").and_then(Value::as_str).unwrap_or("");
    let lower = path.to_lowercase();
    let parent = hit
        .get("parent_data_source_url")
        .and_then(Value::as_str)
        .map(|u| norm_id(u.trim_start_matches("collection://")));
    lower.contains("회의록")
        || lower.contains("meeting")
        || parent.is_some_and(|p| meeting_ids.contains(&p))
}

/// MCP `notion-fetch` 결과 → 본문 글.
fn fetched_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string()),
    }
}

async fn collect_mcp(env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
    let pool = &env.pool;
    let meeting_ids: Vec<String> = acc
        .extra_list("meeting_notes")
        .iter()
        .map(|s| norm_id(s))
        .collect();
    let sub =
        ops::ensure_subscription(pool, &acc.name, "notion", "account", &acc.name, None).await?;
    let now = Utc::now();
    let since = ops::get_cursor(pool, &sub.id)
        .await?
        .and_then(|c| parse_time(Some(&c)))
        .or(acc.collect_from)
        .unwrap_or_else(|| now - Duration::days(14));
    let mut s = mcp::connect(env, acc).await?;
    let tools = s.tools().await?;
    let search = pick(&tools, &["notion-search", "search"]).ok_or_else(|| {
        AppError::unavailable(format!(
            "Notion MCP has no search tool (tools: {})",
            tools.join(", ")
        ))
    })?;
    let fetch = pick(&tools, &["notion-fetch", "fetch"]);
    // 날짜 단위 필터라 하루 앞부터 받는다 (이미 받은 것은 그대로 둔다).
    let start = (since - Duration::days(1)).format("%Y-%m-%d").to_string();
    let v = s
        .call(
            search,
            json!({
                "query": "",
                "filters": {"created_date_range": {"start_date": start}},
                "page_size": MCP_PAGE,
                "max_highlight_length": 0,
            }),
        )
        .await?;
    let mut latest = since;
    for hit in v
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        if hit.get("type").and_then(Value::as_str) != Some("page") {
            continue;
        }
        let Some(id) = hit.get("id").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let created = parse_time(hit.get("timestamp").and_then(Value::as_str)).unwrap_or(now);
        latest = latest.max(created);
        let meeting = is_meeting(&hit, &meeting_ids);
        let text = match (meeting, fetch) {
            (true, Some(f)) => match s.call(f, json!({"id": id})).await {
                Ok(b) => Some(fetched_text(&b)),
                Err(e) => {
                    tracing::debug!(error = %e, "notion 본문 실패");
                    None
                }
            },
            _ => None,
        };
        let url = hit
            .get("url")
            .and_then(Value::as_str)
            .map(|u| u.split('?').next().unwrap_or(u).to_string());
        let item = save(
            pool,
            acc,
            rep,
            NewItem {
                kind: "doc".into(),
                title: hit.get("title").and_then(Value::as_str).map(str::to_string),
                body: text.clone(),
                source: "notion".into(),
                source_id: id.clone(),
                account: Some(acc.name.clone()),
                url,
                tags: if meeting { vec!["meeting".into()] } else { vec![] },
                meta: json!({"meeting": meeting, "path": hit.get("path"), "data_source": hit.get("parent_data_source_url"), "thread_key": format!("notion:{id}")}),
                created_at: Some(created),
                updated_at: Some(created),
                ..Default::default()
            },
            None,
            "create",
            created,
        )
        .await?;
        if meeting {
            rep.bump("meeting_notes");
        }
        if let Some(t) = &text {
            record_link_refs(pool, &item, t, rep).await?;
        }
    }
    ops::set_sync(pool, &sub.id, Some(&latest.to_rfc3339()), "ok", None).await?;
    Ok(())
}
