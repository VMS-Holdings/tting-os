//! 볼 Figma 파일 찾기. 토큰으로 내 파일 목록을 받을 길이 없어, 연결한 Slack · Linear 와 모아 둔 글에 적힌
//! 링크에서 찾는다. 찾은 것은 [`FOUND`] 에 두고, 앱을 켜면 처음부터 다시 찾는다.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_figma::{files_in, place_of};
use tting_task_manager_slack as slack;
use tting_task_manager_store::items;

use super::Reader;
use crate::common::{parse_time, ptr_str};
use crate::env::{Account, Body};
use crate::linear::{GRAPHQL, authorization};

const SITE: &str = "figma.com";
/// 링크가 최근에 올라온 파일부터 이만큼 본다.
const RECENT_MAX: usize = 30;
const SLACK_PAGES: u64 = 5;
const ISSUES: usize = 40;
/// 서버와 시계가 어긋나도 빠지지 않게 겹쳐 본다.
const OVERLAP_MINUTES: i64 = 10;
const TEXTS: i64 = 500;

type Links = Vec<(String, DateTime<Utc>)>;
/// 여기까지 찾아봤다. 처음이면 없다
type Since = Option<DateTime<Utc>>;

#[derive(Default)]
struct Found {
    /// 파일마다 링크가 마지막으로 올라온 때
    files: HashMap<String, DateTime<Utc>>,
    /// 계정마다 여기까지 찾아봤다
    searched: HashMap<String, DateTime<Utc>>,
    /// 파일마다 마지막으로 읽어 본 때
    tried: HashMap<String, Instant>,
    /// 열 수 없던 파일
    closed: HashSet<String>,
    /// 지난 회차에 본 파일 수. 열 수 없는 것은 뺀다
    watched: Option<usize>,
}

static FOUND: LazyLock<Mutex<HashMap<String, Found>>> = LazyLock::new(Default::default);

fn with<T>(account: &str, f: impl FnOnce(&mut Found) -> T) -> T {
    let mut all = FOUND.lock().expect("figma files found");
    f(all.entry(account.into()).or_default())
}

pub(super) fn watched(account: &str) -> Option<usize> {
    with(account, |f| f.watched)
}

pub(super) fn set_watched(account: &str, files: &[String]) {
    with(account, |f| {
        let open = files.iter().filter(|k| !f.closed.contains(*k));
        f.watched = Some(open.count());
    });
}

/// `open` 은 열렸는가. 한도에 걸리는 등 알 수 없으면 `None`.
pub(super) fn tried(account: &str, file: &str, open: Option<bool>) {
    with(account, |f| {
        f.tried.insert(file.into(), Instant::now());
        match open {
            Some(true) => f.closed.remove(file),
            Some(false) => f.closed.insert(file.into()),
            None => false,
        };
    });
}

/// 볼 파일: 사용자가 넣은 것 · 열린 할 일이 있는 것 · 링크가 최근에 올라온 것.
/// 한 회차에 다 읽지 못해도 돌아가며 읽히게, 오래전에 읽은 것부터 낸다.
pub(super) async fn files(r: &Reader<'_>) -> Vec<String> {
    let me = r.acc.name.as_str();
    search(r).await;
    let mut out: Vec<String> = r
        .links()
        .iter()
        .filter_map(|l| Some(place_of(l)?.file))
        .collect();
    let known = r.known.iter().filter_map(|k| k.id.split_once(':'));
    out.extend(known.map(|(file, _)| file.to_string()));
    with(me, |f| {
        let mut recent: Vec<_> = f.files.iter().collect();
        recent.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        out.extend(recent.into_iter().take(RECENT_MAX).map(|(k, _)| k.clone()));
        let mut once = HashSet::new();
        out.retain(|k| once.insert(k.clone()));
        out.sort_by_key(|k| f.tried.get(k).copied());
    });
    out
}

/// 한 곳에서 못 찾아도 나머지에서 찾은 것으로 읽는다.
async fn search(r: &Reader<'_>) {
    let me = r.acc.name.as_str();
    for (name, a) in &r.cfg.accounts {
        let since = with(me, |f| f.searched.get(name).copied());
        let until = Utc::now() - Duration::minutes(OVERLAP_MINUTES);
        let acc = Account::from_config(name, a);
        let links = match a.source.as_str() {
            slack::SOURCE => in_slack(r, name, since).await,
            "linear" => in_linear(r, &acc, since).await,
            _ => continue,
        };
        match links {
            Ok(links) => {
                keep(me, links);
                with(me, |f| f.searched.insert(name.clone(), until));
            }
            Err(e) => tracing::debug!(account = %name, error = %e, "figma links not searched"),
        }
    }
    if let Some(store) = r.store {
        match items::texts_with(store, SITE, TEXTS).await {
            Ok(texts) => keep(
                me,
                texts.iter().flat_map(|(t, at)| linked(t, *at)).collect(),
            ),
            Err(e) => tracing::debug!(error = %e, "figma links not searched in memory"),
        }
    }
}

fn linked(text: &str, at: DateTime<Utc>) -> Links {
    files_in(text).map(|f| (f, at)).collect()
}

fn keep(account: &str, links: Links) {
    with(account, |f| {
        for (file, at) in links {
            let last = f.files.entry(file).or_insert(at);
            *last = at.max(*last);
        }
    });
}

async fn in_slack(r: &Reader<'_>, account: &str, since: Since) -> AppResult<Links> {
    let api = slack::Api {
        http: r.http,
        tokens: r.tokens,
        account,
    };
    let mut out = Links::new();
    // 한 번 다 찾은 뒤에는 새 글만 본다
    for page in 1..=if since.is_none() { SLACK_PAGES } else { 1 } {
        let ask = [
            ("query", SITE.to_string()),
            ("sort", "timestamp".into()),
            ("count", "100".into()),
            ("page", page.to_string()),
        ];
        let v = api.call("search.messages", &ask).await?;
        let found = v["messages"]["matches"].as_array();
        for m in found.into_iter().flatten() {
            if let Some(at) = m["ts"].as_str().and_then(slack::ts_time) {
                out.extend(linked(&m.to_string(), at));
            }
        }
        if page >= v["messages"]["paging"]["pages"].as_u64().unwrap_or(1) {
            break;
        }
    }
    Ok(out)
}

async fn in_linear(r: &Reader<'_>, acc: &Account, since: Since) -> AppResult<Links> {
    let row = |v: &Value| {
        Some(linked(
            &v.to_string(),
            parse_time(ptr_str(v, "/updatedAt"))?,
        ))
    };
    let no_list = || AppError::unavailable("Linear: no issue list");
    let mut out = Links::new();
    if acc.extra_str("mcp_url").is_some() {
        let mut s = acc.mcp(r.http, r.tokens).await?;
        let ask = json!({"query": SITE, "limit": ISSUES, "fields": ["updatedAt"]});
        let v = s.call("list_issues", ask).await?;
        for i in v["issues"].as_array().ok_or_else(no_list)? {
            let changed = parse_time(ptr_str(i, "/updatedAt")) > since;
            // 목록의 본문은 앞부분만 온다
            if let Some(id) = ptr_str(i, "/id").filter(|_| changed) {
                let v = s.call("get_issue", json!({"id": id})).await?;
                out.extend(row(&v).into_iter().flatten());
            }
        }
        return Ok(out);
    }
    let auth = authorization(acc, r.tokens.access_token(&acc.name, None).await?);
    let query = "query($n: Int, $site: String) {
        issues(first: $n, orderBy: updatedAt, filter: {description: {contains: $site}}) { nodes { description updatedAt } }
        attachments(first: $n, orderBy: updatedAt, filter: {url: {contains: $site}}) { nodes { url updatedAt } } }";
    let body = json!({"query": query, "variables": {"n": ISSUES, "site": SITE}});
    let headers = [("Authorization".to_string(), auth)];
    let v = r
        .http
        .request("POST", GRAPHQL, &headers, Some(Body::Json(body)))
        .await?;
    for k in ["issues", "attachments"] {
        let rows = v["data"][k]["nodes"].as_array().ok_or_else(no_list)?;
        out.extend(rows.iter().filter_map(row).flatten());
    }
    Ok(out)
}
