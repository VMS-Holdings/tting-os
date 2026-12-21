//! 고른 Notion 데이터베이스에서 내가 담당자인 항목과 Notion 알림([`notion_notices`]). 속성은 종류로 찾고, 같은 종류가 여럿이면 이름을 본다.
//! 담당자 속성이 없는 데이터베이스는 모든 항목을 내 일로 본다.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Session;

use super::{Event, Reader, Work, gone, is_open, notion_notices, priority_by_name, status_by_name};
use crate::common::{parse_time, ptr_str};
use crate::env::Body;
use crate::notion::{API, fetched_text, headers, pick};

const PAGES_MAX: usize = 5;

static ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://(?:[a-z0-9-]+\.)?notion\.(?:so|com|site)/(?:[^?#]*[/-])?([0-9a-f]{32})(?:[?#].*)?$")
        .expect("notion link")
});
static STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<data-source-state>\s*(\{.*?\})\s*</data-source-state>")
        .expect("notion schema")
});
static PROPERTIES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<properties>\s*(\{.*?\})\s*</properties>").expect("notion properties")
});

pub(super) fn link_id(url: &str) -> Option<String> {
    let url = url.trim().to_lowercase();
    ID.captures(&url).map(|c| c[1].to_string())
}

fn dashed(hex: &str) -> String {
    let h = hex.replace('-', "");
    if h.len() != 32 || !h.is_ascii() {
        return hex.to_string();
    }
    let cut = [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]];
    cut.join("-")
}

/// 데이터베이스에서 일에 쓰는 속성 이름.
#[derive(Debug, Default, PartialEq)]
struct Shape {
    title: String,
    owner: Option<String>,
    state: Option<State>,
    due: Option<String>,
    priority: Option<String>,
}

#[derive(Debug, PartialEq)]
enum State {
    /// 상태 속성과 선택지마다의 할 일 상태
    Status(String, HashMap<String, &'static str>),
    Select(String),
    Checkbox(String),
}

/// 속성 하나: 이름 · 종류 · (상태 속성이면) 갈래마다의 선택지.
struct Prop {
    name: String,
    kind: String,
    groups: Vec<(String, Vec<String>)>,
}

fn choose(props: &[Prop], kinds: &[&str], names: &[&str]) -> Option<String> {
    let same: Vec<&Prop> = props
        .iter()
        .filter(|p| kinds.contains(&p.kind.as_str()))
        .collect();
    let named = same.iter().find(|p| {
        let n = p.name.to_lowercase();
        names.iter().any(|w| n.contains(w))
    });
    named.or(same.first()).map(|p| p.name.clone())
}

fn shape(props: &[Prop]) -> Shape {
    let named = |kind: &str, names: &[&str]| {
        props.iter().find(|p| {
            let n = p.name.to_lowercase();
            p.kind == kind && names.iter().any(|w| n.contains(w))
        })
    };
    let group = |g: &str| match g.to_lowercase().replace(['-', '_', ' '], "").as_str() {
        "complete" => "done",
        "inprogress" => "in_progress",
        _ => "todo",
    };
    let status = choose(
        props,
        &["status"],
        &["status", "상태", "ステータス", "状态"],
    );
    let state = if let Some(name) = status {
        let p = props.iter().find(|p| p.name == name);
        let options = p
            .into_iter()
            .flat_map(|p| &p.groups)
            .flat_map(|(g, names)| {
                names.iter().map(move |n| {
                    let by_name = status_by_name(n);
                    let by_group = group(g);
                    let finer = match by_group {
                        "done" => by_name == "canceled",
                        "in_progress" => by_name == "in_review",
                        _ => by_name == "backlog",
                    };
                    (n.clone(), if finer { by_name } else { by_group })
                })
            });
        Some(State::Status(name, options.collect()))
    } else if let Some(p) = named(
        "select",
        &["status", "상태", "state", "진행", "ステータス", "状态"],
    ) {
        Some(State::Select(p.name.clone()))
    } else {
        choose(
            props,
            &["checkbox"],
            &["done", "complete", "완료", "끝", "完了", "完成"],
        )
        .map(State::Checkbox)
    };
    let due = ["due", "deadline", "마감", "기한", "期限", "締切", "截止"];
    let priority = ["priority", "우선", "중요", "優先", "优先"];
    Shape {
        title: choose(props, &["title"], &[]).unwrap_or_default(),
        owner: choose(
            props,
            &["person", "people"],
            &["assign", "owner", "담당", "책임", "担当", "负责"],
        ),
        state,
        due: choose(props, &["date"], &due),
        priority: named("select", &priority).map(|p| p.name.clone()),
    }
}

/// 값은 이름 → 평문으로 편 것을 받는다 (날짜는 시작일, 체크박스는 `true` · `false`).
fn work(shape: &Shape, id: String, url: Option<String>, v: &BTreeMap<String, String>) -> Work {
    let get = |name: &str| v.get(name).map(String::as_str).filter(|s| !s.is_empty());
    let (status, source_status) = match &shape.state {
        Some(State::Status(name, options)) => {
            let now = get(name).unwrap_or_default();
            (*options.get(now).unwrap_or(&"todo"), now)
        }
        Some(State::Select(name)) => {
            let now = get(name).unwrap_or_default();
            (status_by_name(now), now)
        }
        Some(State::Checkbox(name)) if get(name) == Some("true") => ("done", "checked"),
        Some(State::Checkbox(_)) => ("todo", "unchecked"),
        None => ("todo", ""),
    };
    let due = shape.due.as_deref().and_then(get);
    Work {
        id,
        title: get(&shape.title).unwrap_or("Untitled").into(),
        url,
        status: status.into(),
        source_status: source_status.into(),
        due: due.and_then(|d| d.get(..10)?.parse().ok()),
        priority: shape
            .priority
            .as_deref()
            .and_then(get)
            .and_then(priority_by_name),
        ..Default::default()
    }
}

fn no_state(name: &str) -> AppError {
    AppError::invalid(format!("Notion {name}: no status or checkbox property")).keyed(
        "server.error.task_notion_no_status",
        "name",
        name,
    )
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    if r.acc.extra_str("mcp_url").is_none() {
        return read_rest(r).await;
    }
    let mut out = match r.links().is_empty() {
        true => vec![],
        false => read_mcp(r).await?,
    };
    let mut notices = notion_notices::read(r).await?;
    // 이미 할 일로 들어온 항목의 담당자 지정은 따로 알릴 것이 없다
    notices.retain(|n| {
        let page = n.id.split('#').next();
        n.event != Some(Event::Assigned) || !out.iter().any(|w| Some(w.id.as_str()) == page)
    });
    out.append(&mut notices);
    Ok(out)
}

/// MCP 가 준 데이터 소스 하나: 이름 · 주소 · 속성.
struct Source {
    name: String,
    url: String,
    shape: Shape,
}

fn sources(text: &str) -> Vec<Source> {
    let parsed = STATE
        .captures_iter(text)
        .filter_map(|c| serde_json::from_str::<Value>(&c[1]).ok());
    parsed
        .filter_map(|v| {
            let props: Vec<Prop> = v
                .get("schema")?
                .as_object()?
                .iter()
                .map(|(name, p)| {
                    let groups = p.get("groups").and_then(Value::as_object);
                    let names = |o: &Value| {
                        let list = o.as_array().into_iter().flatten();
                        list.filter_map(|x| ptr_str(x, "/name").map(str::to_string))
                            .collect()
                    };
                    Prop {
                        name: name.clone(),
                        kind: ptr_str(p, "/type").unwrap_or_default().into(),
                        groups: groups
                            .into_iter()
                            .flatten()
                            .map(|(g, o)| (g.clone(), names(o)))
                            .collect(),
                    }
                })
                .collect();
            Some(Source {
                name: ptr_str(&v, "/name").unwrap_or_default().into(),
                url: ptr_str(&v, "/url")?.into(),
                shape: shape(&props),
            })
        })
        .collect()
}

/// 행 · 페이지의 속성 값을 편다. `date:<이름>:start` 는 이름으로 줄인다.
fn flat(v: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, x) in v.as_object().into_iter().flatten() {
        let text = match x {
            Value::String(s) if s == "__YES__" => "true".into(),
            Value::String(s) => s.clone(),
            Value::Null => continue,
            x => x.to_string(),
        };
        let key = k
            .strip_prefix("date:")
            .and_then(|k| k.strip_suffix(":start"));
        out.insert(key.unwrap_or(k).to_string(), text);
    }
    out
}

pub(super) fn page_id(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?.trim_end_matches('/');
    let tail: String = path.chars().filter(|c| *c != '-').collect();
    let hex = tail.get(tail.len().checked_sub(32)?..)?;
    let ok = hex.chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| dashed(hex))
}

/// 열린 내 항목만 거르는 조건. 걸 조건이 없으면 `None`.
fn open_filter(shape: &Shape) -> Option<Value> {
    let mut all = Vec::new();
    if let Some(o) = &shape.owner {
        all.push(
            json!({"type": "property", "property": o, "propertyType": "person",
            "operator": "person_contains", "value": {"type": "relative", "value": "me"}}),
        );
    }
    match &shape.state {
        Some(State::Status(name, _)) => {
            all.push(
                json!({"type": "property", "property": name, "propertyType": "status",
                "operator": "status_is_not", "value": {"type": "is_group", "value": "complete"}}),
            );
        }
        Some(State::Checkbox(name)) => {
            all.push(
                json!({"type": "property", "property": name, "propertyType": "checkbox",
                "operator": "checkbox_is", "value": {"type": "exact", "value": false}}),
            );
        }
        _ => {}
    }
    (!all.is_empty()).then(|| json!({"type": "group", "operator": "and", "filters": all}))
}

async fn rows(s: &mut Session<'_>, tool: &str, src: &Source) -> AppResult<Vec<Work>> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES_MAX {
        let mut data = json!({"mode": "rows", "data_source_url": src.url, "limit": 100});
        if let Some(f) = open_filter(&src.shape) {
            data["filter"] = f;
        }
        if let Some(c) = &cursor {
            data["start_cursor"] = json!(c);
        }
        let v = s.call(tool, json!({"data": data})).await?;
        let list = v.get("results").and_then(Value::as_array);
        let list = list.ok_or_else(|| AppError::unavailable("Notion: no rows"))?;
        out.extend(list.iter().filter_map(|row| {
            let url = ptr_str(row, "/url")?;
            Some(work(
                &src.shape,
                page_id(url)?,
                Some(url.into()),
                &flat(row),
            ))
        }));
        cursor = ptr_str(&v, "/next_cursor").map(str::to_string);
        if cursor.is_none() || v.get("has_more").and_then(Value::as_bool) != Some(true) {
            break;
        }
    }
    Ok(out)
}

async fn read_mcp(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let mut s = r.acc.mcp(r.http, r.tokens).await?;
    let tools = s.tools().await?;
    let need = |names: &[&'static str]| {
        pick(&tools, names)
            .ok_or_else(|| AppError::unavailable(format!("Notion MCP has no {} tool", names[0])))
    };
    let fetch = need(&["notion-fetch", "fetch"])?;
    let query = need(&[
        "notion-query-data-sources",
        "query-data-sources",
        "query_data_sources",
    ])?;
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for id in r.links().iter().filter_map(|l| link_id(l)) {
        let found = sources(&fetched_text(&s.call(fetch, json!({"id": id})).await?));
        let name = found.first().map(|f| f.name.clone()).unwrap_or_default();
        let usable: Vec<Source> = found
            .into_iter()
            .filter(|f| f.shape.state.is_some())
            .collect();
        if usable.is_empty() {
            return Err(no_state(&name));
        }
        for src in &usable {
            out.extend(rows(&mut s, query, src).await?);
        }
        seen.extend(usable);
    }
    out.retain(|w| is_open(&w.status) || r.known.iter().any(|k| k.id == w.id));
    for k in r.missing(&out).into_iter().filter(|k| !k.judge) {
        let Some(v) = gone(s.call(fetch, json!({"id": k.id})).await)? else {
            continue;
        };
        let text = fetched_text(&v);
        let props = PROPERTIES.captures(&text);
        let props = props.and_then(|c| serde_json::from_str::<Value>(&c[1]).ok());
        let (Some(props), Some(src)) = (props, seen.iter().find(|f| text.contains(&f.url))) else {
            continue;
        };
        let w = work(&src.shape, k.id.clone(), k.url.clone(), &flat(&props));
        if !is_open(&w.status) || owned(&src.shape, &flat(&props), r.my_id().as_deref()) {
            out.push(w);
        }
    }
    Ok(out)
}

fn owned(shape: &Shape, v: &BTreeMap<String, String>, me: Option<&str>) -> bool {
    match (&shape.owner, me) {
        (Some(o), Some(me)) => v.get(o).is_some_and(|x| x.contains(me)),
        _ => true,
    }
}

/// REST 속성 정의 → [`Prop`].
fn rest_props(db: &Value) -> Vec<Prop> {
    let all = db.get("properties").and_then(Value::as_object);
    all.into_iter()
        .flatten()
        .map(|(name, p)| {
            let list = |path: &str| {
                let a = p.pointer(path).and_then(Value::as_array);
                a.cloned().unwrap_or_default()
            };
            let options: HashMap<String, String> = list("/status/options")
                .iter()
                .filter_map(|o| Some((ptr_str(o, "/id")?.into(), ptr_str(o, "/name")?.into())))
                .collect();
            let ids = |g: &Value| {
                let a = g.get("option_ids").and_then(Value::as_array);
                a.into_iter()
                    .flatten()
                    .filter_map(|i| options.get(i.as_str()?).cloned())
                    .collect()
            };
            Prop {
                name: name.clone(),
                kind: ptr_str(p, "/type").unwrap_or_default().into(),
                groups: list("/status/groups")
                    .iter()
                    .map(|g| (ptr_str(g, "/name").unwrap_or_default().into(), ids(g)))
                    .collect(),
            }
        })
        .collect()
}

fn rest_values(page: &Value) -> BTreeMap<String, String> {
    let all = page.get("properties").and_then(Value::as_object);
    all.into_iter()
        .flatten()
        .filter_map(|(name, p)| {
            let text = match ptr_str(p, "/type")? {
                "title" => {
                    let a = p.get("title").and_then(Value::as_array)?;
                    a.iter().filter_map(|t| ptr_str(t, "/plain_text")).collect()
                }
                "status" => ptr_str(p, "/status/name")?.to_string(),
                "select" => ptr_str(p, "/select/name")?.to_string(),
                "date" => ptr_str(p, "/date/start")?.to_string(),
                "checkbox" => p.get("checkbox")?.as_bool()?.to_string(),
                "people" => p.get("people")?.to_string(),
                _ => return None,
            };
            Some((name.clone(), text))
        })
        .collect()
}

async fn read_rest(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let headers = headers(&r.tokens.access_token(&r.acc.name, None).await?);
    let call = |method: &'static str, path: String, body: Option<Value>| {
        let headers = &headers;
        async move {
            let url = format!("{API}{path}");
            r.http
                .request(method, &url, headers, body.map(Body::Json))
                .await
        }
    };
    let me = r.me.and_then(|p| p.notion.clone());
    let mut out = Vec::new();
    let mut seen: HashMap<String, Shape> = HashMap::new();
    for id in r.links().iter().filter_map(|l| link_id(l)) {
        let db = call("GET", format!("databases/{id}"), None).await?;
        let shape = shape(&rest_props(&db));
        let name = ptr_str(&db, "/title/0/plain_text").unwrap_or_default();
        if shape.state.is_none() {
            return Err(no_state(name));
        }
        if shape.owner.is_some() && me.is_none() {
            return Err(AppError::invalid("Notion: my user id is not set")
                .with_key("server.error.task_notion_no_me", Default::default()));
        }
        let mut cursor: Option<String> = None;
        for _ in 0..PAGES_MAX {
            let mut body = json!({"page_size": 100, "sorts": [{"timestamp": "last_edited_time", "direction": "descending"}]});
            if let (Some(o), Some(me)) = (&shape.owner, &me) {
                body["filter"] = json!({"property": o, "people": {"contains": me}});
            }
            if let Some(c) = &cursor {
                body["start_cursor"] = json!(c);
            }
            let v = call("POST", format!("databases/{id}/query"), Some(body)).await?;
            let list = v.get("results").and_then(Value::as_array);
            let list = list.ok_or_else(|| AppError::unavailable("Notion: no rows"))?;
            out.extend(list.iter().filter_map(|p| rest_work(&shape, p)));
            cursor = ptr_str(&v, "/next_cursor").map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        seen.insert(id, shape);
    }
    out.retain(|w| is_open(&w.status) || r.known.iter().any(|k| k.id == w.id));
    for k in r.missing(&out) {
        let Some(p) = gone(call("GET", format!("pages/{}", k.id), None).await)? else {
            continue;
        };
        let parent = ptr_str(&p, "/parent/database_id").map(|d| d.replace('-', ""));
        let Some(shape) = parent.and_then(|d| seen.get(&d)) else {
            continue;
        };
        let mine = owned(shape, &rest_values(&p), me.as_deref());
        out.extend(rest_work(shape, &p).filter(|w| mine || !is_open(&w.status)));
    }
    Ok(out)
}

fn rest_work(shape: &Shape, page: &Value) -> Option<Work> {
    let id = ptr_str(page, "/id")?.to_string();
    let url = ptr_str(page, "/url").map(str::to_string);
    let mut w = work(shape, id, url, &rest_values(page));
    w.updated_at = parse_time(ptr_str(page, "/last_edited_time"));
    if page.get("archived").and_then(Value::as_bool) == Some(true) {
        w.status = "canceled".into();
    }
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_schema_of_each_data_source() {
        let text = r#"<data-sources><data-source url="collection://a"><data-source-state>
{"name":"할 일","schema":{"이름":{"type":"title"},"작성자":{"type":"person"},"담당자":{"type":"person"},
"상태":{"type":"status","groups":{"to_do":[{"name":"시작 전"},{"name":"백로그"}],"in_progress":[{"name":"진행 중"},{"name":"검토"}],"complete":[{"name":"완료"},{"name":"취소"}]}},
"생성일":{"type":"date"},"마감일":{"type":"date"},"우선순위":{"type":"select"}},"url":"collection://a"}
</data-source-state></data-source><data-source url="collection://b"><data-source-state>{"name":"미분류","schema":{"Name":{"type":"title"}},"url":"collection://b"}</data-source-state></data-source></data-sources>"#;
        let found = sources(text);
        assert_eq!(found.len(), 2);
        let s = &found[0].shape;
        assert_eq!(s.title, "이름");
        assert_eq!(s.owner.as_deref(), Some("담당자"));
        assert_eq!(s.due.as_deref(), Some("마감일"));
        assert_eq!(s.priority.as_deref(), Some("우선순위"));
        assert!(found[1].shape.state.is_none());
        let row = json!({"이름": "시안 확인", "상태": "검토", "date:마감일:start": "2026-12-20", "우선순위": "높음",
            "url": "https://app.notion.com/p/41a9afa079ae80f0aea0d75e9d78c0d0"});
        let url = ptr_str(&row, "/url").unwrap();
        let w = work(s, page_id(url).unwrap(), Some(url.into()), &flat(&row));
        assert_eq!(w.id, "41a9afa0-79ae-80f0-aea0-d75e9d78c0d0");
        assert_eq!(w.title, "시안 확인");
        assert_eq!(w.status, "in_review");
        assert_eq!(w.due, chrono::NaiveDate::from_ymd_opt(2026, 12, 20));
        assert_eq!(w.priority.as_deref(), Some("high"));
        for (now, want) in [
            ("완료", "done"),
            ("취소", "canceled"),
            ("백로그", "backlog"),
            ("시작 전", "todo"),
        ] {
            let row = json!({"이름": "x", "상태": now});
            assert_eq!(work(s, "1".into(), None, &flat(&row)).status, want, "{now}");
        }
    }

    #[test]
    fn links() {
        let id = "3809afa079ae80e18231f255763d2742";
        for url in [
            format!("https://www.notion.so/acme/Tasks-{id}?v=1"),
            format!("https://app.notion.com/p/{id}?pvs=204"),
            format!("https://acme.notion.site/{id}"),
        ] {
            assert_eq!(link_id(&url).as_deref(), Some(id), "{url}");
        }
        assert!(link_id("https://evil.com/notion.so/3809afa079ae80e18231f255763d2742").is_none());
    }
}
