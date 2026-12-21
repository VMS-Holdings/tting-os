//! Notion 알림. Notion MCP 에는 알림함을 읽는 도구가 없어 알림이 생기는 일을 직접 찾는다: 사람 칸에 내가
//! 들어감 · 본문과 댓글에서 나를 부름 · 내 문서의 댓글과 내 댓글의 답글 · 내가 보는 문서를 다른 사람이 고침.
//! 볼 곳은 묻지 않는다. 내가 만든 문서 · 최근에 본 문서와 그 데이터베이스를 본다.
//! 문서가 많으면 돌아가며 본다. 어디까지 봤는지는 [`SEEN`] 에 남고, 앱을 켜면 처음부터 다시 본다.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use futures::future::join_all;
use regex::{Captures, Regex};
use serde_json::{Value, json};
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::time::{day_range, kst_date};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Session;

use super::notion::page_id;
use super::{Comment, Event, Known, Reader, Work, called_since};
use crate::common::{parse_time, ptr_str};
use crate::notion::pick;

/// 다음에 찾을 때까지. 아직 못 본 문서가 남아 있으면 기다리지 않는다.
const EVERY_MINUTES: i64 = 5;
const NAMES_HOURS: i64 = 24;
const PAGES_A_ROUND: usize = 40;
/// 회차마다 먼저 보는 최근 문서
const FRESH: usize = 10;
const LANES: usize = 4;
const ROUND_SECS: u64 = 90;
const DATABASES_MAX: usize = 12;
/// 처음 보는 문서의 고친 내용을 거슬러 읽는 날. 한 번에 받을 수 있는 가장 긴 범위다.
const EDIT_DAYS: i64 = 7;
const WINDOWS_MAX: usize = 4;
const TEXT_CHARS: usize = 2_000;
const CONTEXT_CHARS: usize = 200;
const EDITS_SHOWN: usize = 12;
const EDIT_CHARS: usize = 160;

static USER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"user://([0-9A-Za-z-]+)").expect("notion user"));
static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"<mention[a-z-]*\s+url="user://([0-9A-Za-z-]+)[^"]*"\s*(?:/>|>([^<]*)</mention[a-z-]*>)"#,
    )
    .expect("notion mention")
});
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?[A-Za-z][^<>]*>").expect("notion tag"));
static ESCAPED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\([\\*~`$\[\]<>{}|^_#])").expect("notion escape"));
/// 줄 앞의 목록 · 제목 표시
static BULLET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[-*]\s+(?:\[[ xX]\]\s+)?|#{1,6}\s+|\d+\.\s+|>\s+)").expect("notion bullet")
});
static DISCUSSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<discussion((?:\s[\w-]+="[^"]*")*)\s*>(.*?)</discussion>"#)
        .expect("notion discussion")
});
static COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<comment((?:\s[\w-]+="[^"]*")*)\s*>(.*?)</comment>"#).expect("notion comment")
});
static ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"([\w-]+)="([^"]*)""#).expect("notion attribute"));

/// 어디까지 봤나. 계정과 로그인한 사람마다 하나.
#[derive(Default)]
struct Seen {
    next_at: Option<DateTime<Utc>>,
    names: HashMap<String, String>,
    named_at: Option<DateTime<Utc>>,
    /// 사람 칸에 내가 들어 있는 문서
    joined: HashMap<String, Page>,
    /// 데이터 소스 → 데이터베이스. 하나를 읽으면 그 데이터베이스의 데이터 소스가 모두 온다.
    parents: HashMap<String, String>,
    /// 데이터베이스 · 문서마다 여기까지 읽었다
    read: HashMap<String, DateTime<Utc>>,
}

static SEEN: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<Seen>>>>> =
    LazyLock::new(Default::default);

fn seen_of(account: &str, me: &str) -> Arc<tokio::sync::Mutex<Seen>> {
    let mut all = SEEN.lock().expect("notion seen");
    all.entry(format!("{account}/{me}")).or_default().clone()
}

/// 사용자가 「지금 읽기」를 눌렀다. 다음 회차는 기다리지 않는다.
pub(super) async fn hurry(account: &str) {
    let mine: Vec<_> = {
        let all = SEEN.lock().expect("notion seen");
        let of = format!("{account}/");
        let mine = all.iter().filter(|(k, _)| k.starts_with(&of));
        mine.map(|(_, s)| s.clone()).collect()
    };
    for s in mine {
        s.lock().await.next_at = None;
    }
}

#[derive(Debug, Clone, Default)]
struct Page {
    id: String,
    title: String,
    url: String,
    /// 이 문서가 든 데이터 소스
    source: Option<String>,
    database: bool,
    /// 내가 만들었거나 사람 칸에 내가 있다
    mine: bool,
    /// 할 일로 만든 댓글의 답글만 본다
    replies_only: bool,
    /// 마지막으로 고친 때. 모르면 읽어 봐야 안다.
    edited: Option<DateTime<Utc>>,
}

struct Tools {
    list: Option<&'static str>,
    search: Option<&'static str>,
    changes: Option<&'static str>,
    comments: Option<&'static str>,
    users: Option<&'static str>,
}

impl Tools {
    fn of(all: &[String]) -> Self {
        Self {
            list: pick(all, &["notion-list-pages", "list-pages"]),
            search: pick(all, &["notion-search", "search"]),
            changes: pick(all, &["notion-get-version-changes", "get-version-changes"]),
            comments: pick(all, &["notion-get-comments", "get-comments"]),
            users: pick(all, &["notion-get-users", "get-users"]),
        }
    }
}

fn limited(e: &AppError) -> bool {
    // 문서 id 에도 429 가 들어 있을 수 있어 상태 코드 자리만 본다
    let t = e.text().to_lowercase();
    t.starts_with("mcp 429") || t.contains("rate limit") || t.contains("rate_limit")
}

/// 볼 수 없는 문서 하나 때문에 나머지를 못 읽으면 안 된다. 로그인이 끊긴 것과 한도만 오류다.
async fn ask(s: &mut Session<'_>, tool: &str, args: Value) -> AppResult<Option<Value>> {
    match s.call(tool, args).await {
        Ok(v) => Ok(Some(v)),
        Err(e) if matches!(e, AppError::Forbidden(_)) || limited(&e) => Err(e),
        Err(e) => {
            tracing::debug!(tool, error = %e, "notion notices: skipped");
            Ok(None)
        }
    }
}

fn results(v: &Value) -> impl Iterator<Item = &Value> {
    let list = v.get("results").and_then(Value::as_array);
    list.into_iter().flatten()
}

fn page(v: &Value) -> Option<Page> {
    let url = ptr_str(v, "/url")?.split('?').next()?;
    Some(Page {
        id: page_id(url)?,
        title: plain(ptr_str(v, "/title").unwrap_or_default(), &HashMap::new()),
        url: url.into(),
        source: ptr_str(v, "/parent_data_source_url").map(str::to_string),
        database: ptr_str(v, "/type") == Some("database"),
        ..Default::default()
    })
}

/// 최근에 본 것이 먼저, 그다음 공유받은 것 · 즐겨찾기 · 내가 만든 것.
async fn pages(s: &mut Session<'_>, tools: &Tools, seen: &Seen) -> AppResult<Vec<Page>> {
    let mut out: Vec<Page> = Vec::new();
    if let Some(tool) = tools.list {
        for source in ["recent", "shared", "favorites"] {
            let args = json!({"source": source, "limit": 100});
            let found = ask(s, tool, args).await?.unwrap_or_default();
            out.extend(results(&found).filter_map(page));
        }
    }
    if let Some(tool) = tools.search {
        let args = json!({"query": "", "filters": {"created_by_user_ids": ["me"]}, "page_size": 50, "max_highlight_length": 0});
        let found = ask(s, tool, args).await?.unwrap_or_default();
        out.extend(results(&found).filter_map(|v| {
            Some(Page {
                mine: true,
                edited: parse_time(ptr_str(v, "/timestamp")),
                ..page(v)?
            })
        }));
    }
    out.extend(seen.joined.values().cloned());
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut unique: Vec<Page> = Vec::new();
    for p in out {
        match at.get(&p.id) {
            Some(&i) => {
                unique[i].mine |= p.mine;
                unique[i].edited = unique[i].edited.or(p.edited);
            }
            None => {
                at.insert(p.id.clone(), unique.len());
                unique.push(p);
            }
        }
    }
    Ok(unique)
}

async fn names(s: &mut Session<'_>, tool: &str) -> AppResult<HashMap<String, String>> {
    let mut out = HashMap::new();
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let mut args = json!({"page_size": 100});
        if let Some(c) = &cursor {
            args["start_cursor"] = json!(c);
        }
        let Some(v) = ask(s, tool, args).await? else {
            break;
        };
        out.extend(
            results(&v)
                .filter_map(|u| Some((ptr_str(u, "/id")?.into(), ptr_str(u, "/name")?.into()))),
        );
        cursor = ptr_str(&v, "/next_cursor").map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    Ok(out)
}

/// 바뀐 칸이나 블록 하나. 나만 고친 것은 내지 않는다.
#[derive(Debug)]
struct Change {
    page: Option<String>,
    title: String,
    source: Option<String>,
    block: bool,
    before: Value,
    after: Value,
    /// 나 말고 고친 사람들
    by: Vec<String>,
    first: DateTime<Utc>,
    last: DateTime<Utc>,
}

/// 사람 이름을 붙이고 표시를 걷어 낸 글.
fn plain(s: &str, names: &HashMap<String, String>) -> String {
    let s = MENTION.replace_all(s, |c: &Captures| {
        let shown = c.get(2).map(|m| m.as_str()).filter(|n| !n.is_empty());
        let name = shown.or(names.get(&c[1]).map(String::as_str));
        format!("@{}", name.unwrap_or("?"))
    });
    let s = s.replace("<br />", "\n").replace("<br/>", "\n");
    let s = TAG.replace_all(&s.replace("<br>", "\n"), "").into_owned();
    let s = ESCAPED.replace_all(&s, "$1").into_owned();
    // 표의 줄긋기와 빈 줄
    let ruled = |l: &&str| !l.contains('|') || l.chars().any(|c| !"|-: \t".contains(c));
    let lines: Vec<&str> = s.lines().filter(ruled).collect();
    unescape(&lines.join("\n")).trim().to_string()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn change(v: &Value, me: &str, authors: &HashMap<String, String>) -> Option<Change> {
    let mine = format!("user://{me}");
    let by = v.get("contributors").and_then(Value::as_array)?;
    let others = by.iter().filter(|c| ptr_str(c, "/author") != Some(&mine));
    let mut who: Vec<String> = Vec::new();
    for c in others {
        let author = ptr_str(c, "/author").and_then(|a| authors.get(a).cloned());
        let name = author.or_else(|| ptr_str(c, "/source_name").map(str::to_string));
        let name = name.unwrap_or_else(|| "Notion".into());
        if !who.contains(&name) {
            who.push(name);
        }
    }
    if who.is_empty() {
        return None;
    }
    let last = parse_time(ptr_str(v, "/last_edit_time"))?;
    Some(Change {
        page: ptr_str(v, "/url").and_then(page_id),
        title: plain(
            ptr_str(v, "/title").unwrap_or_default(),
            &Default::default(),
        ),
        source: ptr_str(v, "/data_source_url").map(str::to_string),
        block: ptr_str(v, "/type") == Some("block"),
        before: v.get("before").cloned().unwrap_or_default(),
        after: v.get("after").cloned().unwrap_or_default(),
        by: who,
        first: parse_time(ptr_str(v, "/first_edit_time")).unwrap_or(last),
        last,
    })
}

/// `page` 를 `since` 뒤에 다른 사람이 바꾼 것과 그 주소. 한 번에 다 오지 않으면 앞쪽을 이어서 받는다.
async fn changes(
    s: &mut Session<'_>,
    tool: &str,
    page: &str,
    since: DateTime<Utc>,
    me: &str,
) -> AppResult<Option<(String, Vec<Change>)>> {
    let mut out = Vec::new();
    let mut url = None;
    let mut end: Option<DateTime<Utc>> = None;
    for _ in 0..WINDOWS_MAX {
        let mut args =
            json!({"page": page, "start_time": since.to_rfc3339_opts(SecondsFormat::Secs, true)});
        if let Some(e) = end {
            args["end_time"] = json!(e.to_rfc3339_opts(SecondsFormat::Millis, true));
        }
        let Some(v) = ask(s, tool, args).await? else {
            break;
        };
        let Some(list) = v.get("changes").and_then(Value::as_array) else {
            break;
        };
        url = url.or(ptr_str(&v, "/url").map(str::to_string));
        let authors = v.get("authors").and_then(Value::as_array);
        let authors: HashMap<String, String> = authors
            .into_iter()
            .flatten()
            .filter_map(|a| Some((ptr_str(a, "/url")?.into(), ptr_str(a, "/name")?.into())))
            .collect();
        out.extend(list.iter().filter_map(|c| change(c, me, &authors)));
        match parse_time(ptr_str(&v, "/older_changes_end_time")) {
            Some(t) if t - since > Duration::minutes(1) && end.is_none_or(|e| t < e) => {
                end = Some(t);
            }
            _ => break,
        }
    }
    Ok(url.map(|u| (u, out)))
}

fn text_of(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// 속성 값: 사람은 이름으로, 목록은 쉼표로.
fn value_text(v: &Value, names: &HashMap<String, String>) -> String {
    let text = text_of(v);
    if text.contains("user://") {
        let who = USER.captures_iter(&text);
        let who = who.map(|c| names.get(&c[1]).map_or("?", String::as_str));
        return who.collect::<Vec<_>>().join(", ");
    }
    match serde_json::from_str::<Vec<String>>(&text) {
        Ok(list) => list.join(", "),
        Err(_) => plain(&text, names),
    }
}

/// 내가 새로 들어간 사람 칸: `담당자 (김하나, 나)`.
fn joined(c: &Change, me: &str, names: &HashMap<String, String>) -> Option<String> {
    let mine = format!("user://{me}");
    let has = |v: Option<&Value>| v.is_some_and(|v| text_of(v).contains(&mine));
    let after = c.after.as_object().filter(|_| !c.block)?;
    let fields = after
        .iter()
        .filter(|(k, v)| has(Some(v)) && !has(c.before.get(k.as_str())));
    let lines: Vec<String> = fields
        .map(|(k, v)| format!("{k} ({})", value_text(v, names)))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn notice(id: String, p: &Page, event: Event, body: String, from: &[String]) -> Work {
    Work {
        id,
        title: match p.title.is_empty() {
            true => "Untitled".into(),
            false => p.title.clone(),
        },
        body: Some(clip(&body, TEXT_CHARS)),
        url: Some(p.url.clone()),
        status: "todo".into(),
        source_status: "open".into(),
        judge: true,
        event: Some(event),
        from: Some(from.join(", ")).filter(|f| !f.is_empty()),
        ..Default::default()
    }
}

fn between(w: Work, first: DateTime<Utc>, last: DateTime<Utc>) -> Work {
    Work {
        created_at: Some(first),
        updated_at: Some(last),
        ..w
    }
}

/// 고친 것 한 줄. 지운 것은 `- `, 나머지는 `+ `.
fn edit_line(c: &Change, names: &HashMap<String, String>) -> Option<String> {
    let line = |mark: &str, text: &str| {
        let text = clip_line(&BULLET.replace(text, ""), EDIT_CHARS);
        (!text.is_empty()).then(|| format!("{mark} {text}"))
    };
    if c.block {
        let after = plain(&text_of(&c.after), names);
        return line("+", &after).or_else(|| line("-", &plain(&text_of(&c.before), names)));
    }
    let fields = c.after.as_object()?.iter();
    let fields: Vec<String> = fields
        .filter(|(k, v)| {
            !v.is_null() && !matches!(k.as_str(), "url" | "Summary") && !k.ends_with(":is_datetime")
        })
        .map(|(k, v)| {
            let name = k
                .strip_prefix("date:")
                .and_then(|k| k.strip_suffix(":start"));
            format!("{}: {}", name.unwrap_or(k), value_text(v, names))
        })
        .collect();
    line("+", &fields.join(", "))
}

/// 문서 하나를 다른 사람이 고친 것: 본문에서 나를 부른 것과, 날마다 하나로 모은 것.
fn edits(p: &Page, me: &str, list: &[Change], names: &HashMap<String, String>) -> Vec<Work> {
    let mine = format!("user://{me}");
    let mut out = Vec::new();
    let mut days: BTreeMap<_, Vec<&Change>> = BTreeMap::new();
    let mut calls: BTreeMap<_, Vec<&Change>> = BTreeMap::new();
    for c in list {
        days.entry(kst_date(c.last)).or_default().push(c);
        let has = |v: &Value| text_of(v).contains(&mine);
        if c.block && has(&c.after) && !has(&c.before) {
            // 블록에는 id 가 없다. 처음 고친 때는 나중에 더 고쳐도 그대로다
            calls.entry(c.first).or_default().push(c);
        }
    }
    for (first, all) in calls {
        let text = all.iter().map(|c| plain(&text_of(&c.after), names));
        let text = text.collect::<Vec<_>>().join("\n");
        let id = format!("{}#m:{}", p.id, first.timestamp_millis());
        let last = all.iter().map(|c| c.last).max().unwrap_or(first);
        let w = notice(id, p, Event::Mentioned, text, &all[0].by);
        out.push(between(w, first, last));
    }
    for (day, mut all) in days {
        all.sort_by_key(|c| c.last);
        let mut who: Vec<String> = Vec::new();
        for n in all.iter().flat_map(|c| &c.by) {
            if !who.contains(n) {
                who.push(n.clone());
            }
        }
        let lines: Vec<String> = all.iter().filter_map(|c| edit_line(c, names)).collect();
        let (Some(first), Some(last)) = (all.first(), all.last()) else {
            continue;
        };
        if lines.is_empty() {
            continue;
        }
        let mut text = lines[..lines.len().min(EDITS_SHOWN)].join("\n");
        if lines.len() > EDITS_SHOWN {
            text += &format!("\n… +{}", lines.len() - EDITS_SHOWN);
        }
        let w = notice(format!("{}#e:{day}", p.id), p, Event::Edited, text, &who);
        out.push(Work {
            digest: true,
            ..between(w, first.first, last.last)
        });
    }
    out
}

struct Note {
    id: String,
    user: String,
    author: String,
    mine: bool,
    at: DateTime<Utc>,
    url: Option<String>,
    raw: String,
}

struct Discussion {
    id: String,
    context: String,
    notes: Vec<Note>,
}

fn attrs(s: &str) -> HashMap<&str, String> {
    let all = ATTR.captures_iter(s);
    all.filter_map(|c| Some((c.get(1)?.as_str(), unescape(&c[2]))))
        .collect()
}

fn discussions(text: &str, me: &str, names: &HashMap<String, String>) -> Vec<Discussion> {
    let note = |c: Captures<'_>| {
        let raw = c.get(2)?.as_str().to_string();
        let a = attrs(c.get(1)?.as_str());
        let who = a.get("user-url").map(String::as_str).unwrap_or_default();
        let user = USER.captures(who).map(|c| c[1].to_string());
        let user = user.unwrap_or_default();
        let mail = who.rsplit('/').next().and_then(|m| m.split_once('@'));
        let author = names.get(&user).cloned();
        Some(Note {
            id: a.get("id")?.clone(),
            author: author
                .or(mail.map(|(n, _)| n.to_string()))
                .unwrap_or_default(),
            mine: user == me || a.get("by-you").is_some_and(|v| v == "true"),
            user,
            at: parse_time(a.get("datetime").map(String::as_str))?,
            url: a.get("url").cloned(),
            raw,
        })
    };
    let all = DISCUSSION.captures_iter(text);
    all.filter_map(|c| {
        let inside = c.get(2)?.as_str();
        let a = attrs(c.get(1)?.as_str());
        Some(Discussion {
            id: a.get("id")?.rsplit('/').next()?.to_string(),
            context: a.get("text-context").cloned().unwrap_or_default(),
            notes: COMMENT.captures_iter(inside).filter_map(note).collect(),
        })
    })
    .collect()
}

/// 나에게 온 댓글: 나를 불렀거나, 내 문서에 달렸거나, 내가 쓴 뒤에 달린 답글. 내가 이미 답한 것은 뺀다.
fn calls(p: &Page, d: &Discussion, me: &str, names: &HashMap<String, String>) -> Vec<Work> {
    let mine = format!("user://{me}");
    let mut out = Vec::new();
    for (i, n) in d.notes.iter().enumerate() {
        let called = n.raw.contains(&mine);
        let joined = p.mine || d.notes[..i].iter().any(|x| x.mine);
        let answered = d.notes[i..].iter().any(|x| x.mine);
        if n.at < called_since() || answered || !(called || joined) {
            continue;
        }
        let mut text = plain(&n.raw, names);
        let context = plain(&d.context, names);
        if !context.is_empty() {
            text += &format!("\n\n> {}", clip_line(&context, CONTEXT_CHARS));
        }
        let event = match called {
            true => Event::Mentioned,
            false => Event::Commented,
        };
        let id = format!("{}#{}#{}", p.id, d.id, n.id);
        let w = notice(id, p, event, text, std::slice::from_ref(&n.author));
        out.push(Work {
            url: n.url.clone().or(Some(p.url.clone())),
            thread: Some(d.id.clone()),
            ..between(w, n.at, n.at)
        });
    }
    out
}

/// 할 일로 만든 댓글 뒤에 달린 답글.
fn replies(d: &Discussion, first: &str, names: &HashMap<String, String>) -> Vec<Comment> {
    let after = d.notes.iter().skip_while(|n| n.id != first).skip(1);
    let others = after.filter(|n| !n.mine && !n.user.is_empty());
    others
        .map(|n| Comment {
            id: n.id.clone(),
            author: Some(n.author.clone()).filter(|a| !a.is_empty()),
            body: plain(&n.raw, names),
            at: n.at,
        })
        .collect()
}

#[derive(Default)]
struct Found {
    works: Vec<Work>,
    /// 할 일의 원본 id → 새 답글
    replies: HashMap<String, Vec<Comment>>,
}

struct Look<'a> {
    r: &'a Reader<'a>,
    tools: &'a Tools,
    me: &'a str,
    names: &'a HashMap<String, String>,
    now: DateTime<Utc>,
}

impl Look<'_> {
    async fn page(
        &self,
        s: &mut Session<'_>,
        p: &Page,
        read: Option<DateTime<Utc>>,
    ) -> AppResult<Found> {
        let mut out = Found::default();
        if let Some(tool) = self.tools.comments {
            let v = ask(s, tool, json!({"page_id": p.id})).await?;
            let text = v.as_ref().and_then(|v| ptr_str(v, "/text"));
            for d in discussions(text.unwrap_or_default(), self.me, self.names) {
                if !p.replies_only {
                    out.works.extend(calls(p, &d, self.me, self.names));
                }
                for k in self.r.known.iter().filter(|k| k.judge) {
                    let mut parts = k.id.split('#').skip(1);
                    if parts.next() == Some(d.id.as_str())
                        && let Some(first) = parts.next()
                    {
                        let found = replies(&d, first, self.names);
                        out.replies.insert(k.id.clone(), found);
                    }
                }
            }
        }
        if p.replies_only {
            return Ok(out);
        }
        // 하루를 하나로 모으므로 그날 처음부터 읽는다
        let since = match read {
            Some(t) => day_range(kst_date(t)).0,
            None => self.now - Duration::days(EDIT_DAYS),
        };
        // 마지막으로 고친 때는 분까지만 온다
        let still = p
            .edited
            .is_some_and(|e| e + Duration::minutes(1) < read.unwrap_or(since));
        if let Some(tool) = self.tools.changes.filter(|_| !still) {
            let found = changes(s, tool, &p.id, since, self.me).await?;
            let list = found.map(|(_, list)| list).unwrap_or_default();
            out.works.extend(edits(p, self.me, &list, self.names));
        }
        Ok(out)
    }

    /// 한 세션으로 차례로 본다. 한도에 걸리거나 시간이 다 되면 본 데까지만 낸다.
    /// 뒤의 값은 한도에 걸렸는지다.
    async fn lane(
        &self,
        pages: Vec<(Page, Option<DateTime<Utc>>)>,
        until: Instant,
    ) -> AppResult<(Vec<(String, Found)>, bool)> {
        let mut out = Vec::new();
        if pages.is_empty() {
            return Ok((out, false));
        }
        let mut s = self.r.acc.mcp(self.r.http, self.r.tokens).await?;
        for (p, read) in pages {
            if Instant::now() > until {
                break;
            }
            match self.page(&mut s, &p, read).await {
                Ok(f) => out.push((p.id, f)),
                Err(e) if limited(&e) => {
                    tracing::info!(error = %e, "notion notices: rest next time");
                    return Ok((out, true));
                }
                Err(e) => return Err(e),
            }
        }
        Ok((out, false))
    }
}

/// 이번에 볼 문서. 할 일이 걸린 것 · 방금 바뀐 것 → 최근에 본 것 → 본 지 오래된 것(처음 보는 것 먼저).
fn choose(
    pages: &[Page],
    urgent: &HashSet<String>,
    read: &HashMap<String, DateTime<Utc>>,
) -> Vec<(Page, Option<DateTime<Utc>>)> {
    let docs = pages.iter().filter(|p| !p.database).enumerate();
    let mut order: Vec<_> = docs
        .map(|(i, p)| {
            let class = match (urgent.contains(&p.id), i < FRESH) {
                (true, _) => 0,
                (_, true) => 1,
                _ => 2,
            };
            ((class, read.get(&p.id).copied()), p)
        })
        .collect();
    order.sort_by_key(|(k, _)| *k);
    let first = order.into_iter().take(PAGES_A_ROUND);
    first.map(|((_, at), p)| (p.clone(), at)).collect()
}

/// 데이터베이스의 사람 칸에 내가 들어간 것. 바뀐 문서의 id 를 `touched` 에 더한다.
async fn assigned(
    s: &mut Session<'_>,
    tool: &str,
    pages: &[Page],
    seen: &mut Seen,
    me: &str,
    now: DateTime<Utc>,
    touched: &mut HashSet<String>,
) -> AppResult<Vec<Work>> {
    let mut keys: Vec<String> = Vec::new();
    for p in pages {
        let key = p.database.then(|| p.id.clone()).or(p.source.clone());
        if let Some(k) = key.filter(|k| !keys.contains(k)) {
            keys.push(k);
        }
    }
    let mut out = Vec::new();
    let mut done: HashSet<String> = HashSet::new();
    for key in keys {
        let known = seen.parents.get(&key).cloned();
        if known.as_ref().is_some_and(|d| done.contains(d)) || done.contains(&key) {
            continue;
        }
        if done.len() == DATABASES_MAX {
            break;
        }
        let read = known.as_ref().and_then(|d| seen.read.get(d));
        let since = read.map_or_else(called_since, |t| *t - Duration::minutes(5));
        let Some((url, list)) = changes(s, tool, &key, since, me).await? else {
            continue;
        };
        let db = page_id(&url).unwrap_or(key.clone());
        done.insert(db.clone());
        seen.parents.insert(key, db.clone());
        for c in list {
            if let Some(src) = &c.source {
                seen.parents.insert(src.clone(), db.clone());
            }
            let Some(id) = c.page.clone() else {
                continue;
            };
            touched.insert(id.clone());
            let Some(text) = joined(&c, me, &seen.names) else {
                continue;
            };
            let p = Page {
                url: format!("https://app.notion.com/p/{}", id.replace('-', "")),
                title: c.title.clone(),
                source: c.source.clone(),
                mine: true,
                id: id.clone(),
                ..Default::default()
            };
            let w = notice(format!("{id}#people"), &p, Event::Assigned, text, &c.by);
            // 마지막으로 고친 때는 뒤에 상태를 바꾼 때일 수 있다
            out.push(between(w, c.first, c.first));
            seen.joined.insert(id, p);
        }
        seen.read.insert(db, now);
    }
    Ok(out)
}

async fn find(r: &Reader<'_>, me: &str, seen: &mut Seen) -> AppResult<Found> {
    let now = Utc::now();
    if seen.next_at.is_some_and(|t| now < t) {
        return Ok(Found::default());
    }
    let mut s = r.acc.mcp(r.http, r.tokens).await?;
    let tools = Tools::of(&s.tools().await?);
    let stale = seen
        .named_at
        .is_none_or(|t| now - t > Duration::hours(NAMES_HOURS));
    if let Some(tool) = tools.users.filter(|_| stale) {
        seen.names = names(&mut s, tool).await?;
        seen.named_at = Some(now);
    }
    let mut pages = pages(&mut s, &tools, seen).await?;
    // 오래된 할 일의 문서까지 늘 먼저 보면 다른 문서가 밀린다
    let fresh = |k: &&Known| k.updated_at.is_none_or(|t| t >= called_since());
    let judged = r.known.iter().filter(|k| k.judge).filter(fresh);
    let mut urgent: HashSet<String> = HashSet::new();
    for k in judged {
        let id = k.id.split('#').next().unwrap_or(&k.id).to_string();
        if !pages.iter().any(|p| p.id == id) {
            pages.push(Page {
                id: id.clone(),
                replies_only: true,
                ..Default::default()
            });
        }
        urgent.insert(id);
    }
    let mut out = Found::default();
    if let Some(tool) = tools.changes {
        out.works = assigned(&mut s, tool, &pages, seen, me, now, &mut urgent).await?;
        for p in seen.joined.values() {
            match pages.iter_mut().find(|x| x.id == p.id) {
                Some(x) if x.replies_only => *x = p.clone(),
                Some(x) => x.mine = true,
                None => pages.push(p.clone()),
            }
        }
    }
    let mut lanes: Vec<Vec<_>> = vec![Vec::new(); LANES];
    for (i, p) in choose(&pages, &urgent, &seen.read).into_iter().enumerate() {
        lanes[i % LANES].push(p);
    }
    let until = Instant::now() + std::time::Duration::from_secs(ROUND_SECS);
    let look = Look {
        r,
        tools: &tools,
        me,
        names: &seen.names,
        now,
    };
    let found = join_all(lanes.into_iter().map(|l| look.lane(l, until))).await;
    let mut busy = false;
    for lane in found {
        let (read, stopped) = lane?;
        busy |= stopped;
        for (id, f) in read {
            seen.read.insert(id, now);
            out.works.extend(f.works);
            out.replies.extend(f.replies);
        }
    }
    let left = pages
        .iter()
        .any(|p| !p.database && !seen.read.contains_key(&p.id));
    seen.next_at = (busy || !left).then(|| now + Duration::minutes(EVERY_MINUTES));
    Ok(out)
}

/// 새 알림과, 알림에서 만든 할 일의 지금 모습. 오래된 것부터 낸다.
pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let mut found = match r.my_id() {
        Some(me) => {
            let seen = seen_of(&r.acc.name, &me);
            let mut seen = seen.lock().await;
            match find(r, &me, &mut seen).await {
                // 한도에 걸렸다. 다음 회차에 이어서 본다
                Err(e) if limited(&e) => {
                    tracing::info!(error = %e, "notion notices: rest next time");
                    seen.next_at = Some(Utc::now() + Duration::minutes(EVERY_MINUTES));
                    Found::default()
                }
                found => found?,
            }
        }
        None => Found::default(),
    };
    let judged: Vec<_> = r.known.iter().filter(|k| k.judge).collect();
    let mut out = found.works;
    out.retain(|w| !judged.iter().any(|k| k.id == w.id));
    out.sort_by_key(|w| w.updated_at);
    out.extend(judged.into_iter().map(|k| Work {
        comments: found.replies.remove(&k.id).unwrap_or_default(),
        ..Work::still(k, "todo", "open")
    }));
    Ok(out)
}
