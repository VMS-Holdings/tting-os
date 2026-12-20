//! tting-task-manager 자체에 대한 불만을 tting-task-manager 팀에: `feedback_lookup` 은 공개 저장소의 이슈 · PR 이 어디까지 왔는지
//! (열림 · 고치는 중 · 머지 · 릴리스) 알려 주고, `feedback_report` 는 tting.ai 를 거쳐 팀 Slack 으로 바로 보낸다. 절차는 `app-mcp-instructions`.

use std::sync::{Arc, LazyLock};
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex, ids::new_id, legacy};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, RowExt, Store, exec, first, scalar};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, array_of, enumeration, integer, req, require_str, str_arg,
    string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_scrub::scrub;

use crate::{send, set_state};

pub(crate) const REPO: &str = "VMS-Holdings/tting-task-manager";
/// GitHub 는 저장소 이름을 바꾼 뒤 새 이름을 돌려주지만, 그 전에 쓴 PR 본문과 주소에는 옛 이름이 남아 있다.
const REPO_NAMES: [&str; 2] = [REPO, legacy::APP_REPO];
const TARGET: &str = "tting";
const KIND: &str = "os_feedback";
/// AI 가 잘못 알아들어 쏟아 내지 않게 막는 이 컴퓨터의 하루 상한. 모두 합친 상한(99)은 tting.ai 가 센다.
const DAILY_LIMIT: i64 = 5;
/// 이보다 오래 `sending` 이면 앱이 보내다 꺼진 것으로 보고 다시 보낸다.
const SENDING_STALE: Duration = Duration::minutes(5);
const SEARCH_FIRST: usize = 10;
/// 걸린 PR 을 찾으려고 타임라인을 읽는 열린 이슈 수. 로그인 없는 GitHub API 는 시간당 60번이다.
const LINK_LOOKUPS: usize = 3;
const RELEASE_TAG: &str = "app-v";
const LABELS: [&str; 2] = ["bug", "enhancement"];
/// GitHub 검색이 받는 OR 는 다섯 개까지라 낱말은 여섯까지만.
const OR_WORDS: usize = 6;
const WORD_CHARS: usize = 40;
const TITLE_CHARS: usize = 150;
const BODY_CHARS: usize = 8_000;
const RELATED_MAX: usize = 10;
const EXCERPT_CHARS: usize = 240;
const TIMEOUT: StdDuration = StdDuration::from_secs(20);

static CLIENT: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::http_client(TIMEOUT));

fn github_api() -> String {
    std::env::var("TTING_TASK_MANAGER_GITHUB_API_URL")
        .unwrap_or_else(|_| "https://api.github.com".into())
}

/// 공개 저장소라 토큰 없이 읽는다. GitHub 연결이 있으면 그 토큰으로 상한만 넓힌다.
async fn github_get(path: &str, query: &[(&str, &str)], token: Option<&str>) -> AppResult<Value> {
    let mut rb = CLIENT
        .get(format!("{}/{path}", github_api()))
        .query(query)
        .header("accept", "application/vnd.github+json");
    if let Some(t) = token {
        rb = rb.bearer_auth(t);
    }
    let r = rb
        .send()
        .await
        .map_err(|e| AppError::unavailable(format!("GitHub connection failed: {e}")))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    match status.as_u16() {
        200..=299 => Ok(v),
        403 | 429 => Err(AppError::unavailable(
            "GitHub's request limit is used up for now: try again in a few minutes (connecting GitHub in Settings → Connections raises it)",
        )),
        _ => Err(AppError::unavailable(
            tting_task_manager_scrub::scrubbed_line(
                &format!(
                    "GitHub HTTP {status}: {}",
                    v["message"].as_str().unwrap_or_default()
                ),
                300,
            ),
        )),
    }
}

type Version = [u64; 3];

fn version(s: &str) -> Option<Version> {
    let mut it = s.trim().split('.').map(|p| p.parse::<u64>().ok());
    let v = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(v)
}

fn installed() -> Option<Version> {
    tting_task_manager_base::RELEASE
        .then(|| version(tting_task_manager_base::VERSION))
        .flatten()
}

fn time(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?;
    Some(DateTime::parse_from_rfc3339(s).ok()?.with_timezone(&Utc))
}

#[derive(Debug, Clone)]
struct Release {
    tag: String,
    version: Version,
    at: DateTime<Utc>,
}

/// 앱 릴리스(`app-v*`, 초안 제외)를 오래된 것부터.
fn releases(list: &Value) -> Vec<Release> {
    let mut v: Vec<Release> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["draft"] != true)
        .filter_map(|n| {
            let tag = n["tag_name"].as_str()?;
            Some(Release {
                tag: tag.to_string(),
                version: version(tag.strip_prefix(RELEASE_TAG)?)?,
                at: time(&n["published_at"])?,
            })
        })
        .collect();
    v.sort_by_key(|r| r.at);
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    InProgress,
    Merged,
    Released,
    NotPlanned,
    Closed,
}

#[derive(Debug, Clone, Serialize)]
struct Pr {
    number: i64,
    url: String,
    #[serde(skip)]
    open: bool,
    #[serde(skip)]
    merged_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
struct Hit {
    number: i64,
    kind: &'static str,
    title: String,
    url: String,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr: Option<Pr>,
    #[serde(skip_serializing_if = "Option::is_none")]
    released_in: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    installed_has_fix: Option<bool>,
    excerpt: String,
}

fn is_ours(full_name: &Value) -> bool {
    let name = full_name.as_str().unwrap_or_default();
    REPO_NAMES.iter().any(|r| r.eq_ignore_ascii_case(name))
}

fn is_open_issue(n: &Value) -> bool {
    n.get("pull_request").is_none() && n["state"] == "open"
}

/// 이슈를 닫는 PR: 타임라인의 교차 참조 중 본문에 닫는 낱말(`Closes #N` 등)이 있는 이 저장소의 PR. 그냥 언급한 PR 은 뺀다.
fn closing_prs(number: i64, timeline: &Value) -> Vec<Pr> {
    let re = Regex::new(&format!(
        r"(?i)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\s*:?\s+(?:{repo}#|https://github\.com/{repo}/issues/|#){number}\b",
        repo = format!("(?:{})", REPO_NAMES.map(regex::escape).join("|"))
    ))
    .expect("closing keyword pattern");
    timeline
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["event"] == "cross-referenced")
        .map(|e| &e["source"]["issue"])
        .filter(|s| s.get("pull_request").is_some())
        .filter(|s| is_ours(&s["repository"]["full_name"]))
        .filter(|s| re.is_match(s["body"].as_str().unwrap_or_default()))
        .map(|s| Pr {
            number: s["number"].as_i64().unwrap_or_default(),
            url: s["html_url"].as_str().unwrap_or_default().to_string(),
            open: s["state"] == "open",
            merged_at: time(&s["pull_request"]["merged_at"]),
        })
        .collect()
}

/// 검색 결과 하나가 어디까지 왔나. 고친 때(머지 · 닫힘) 뒤 처음 나온 릴리스에 들어갔다고 본다 — 릴리스는 main 에서만 딴다.
fn classify(
    n: &Value,
    linked: &[Pr],
    releases: &[Release],
    installed: Option<Version>,
) -> Option<Hit> {
    let is_pr = n.get("pull_request").is_some();
    let open_pr = linked.iter().find(|p| p.open);
    let merged_pr = linked
        .iter()
        .filter(|p| p.merged_at.is_some())
        .max_by_key(|p| p.merged_at);
    let (status, link, fixed_at) = match (is_pr, n["state"].as_str().unwrap_or_default()) {
        (true, "open") => (Status::InProgress, None, None),
        (true, _) => match time(&n["pull_request"]["merged_at"]) {
            Some(at) => (Status::Merged, None, Some(at)),
            None => (Status::Closed, None, None),
        },
        (false, "open") => match (open_pr, merged_pr) {
            (Some(p), _) => (Status::InProgress, Some(p.clone()), None),
            (None, Some(p)) => (Status::Merged, Some(p.clone()), p.merged_at),
            _ => (Status::Open, None, None),
        },
        (false, _) => match n["state_reason"].as_str() {
            Some("not_planned") => (Status::NotPlanned, None, None),
            Some("duplicate") => (Status::Closed, None, None),
            _ => (Status::Merged, None, time(&n["closed_at"])),
        },
    };
    let mut hit = Hit {
        number: n["number"].as_i64()?,
        kind: if is_pr { "pr" } else { "issue" },
        title: n["title"].as_str().unwrap_or_default().to_string(),
        url: n["html_url"].as_str().unwrap_or_default().to_string(),
        status,
        pr: link,
        released_in: None,
        installed_has_fix: None,
        excerpt: clip_line(n["body"].as_str().unwrap_or_default(), EXCERPT_CHARS),
    };
    if let Some(at) = fixed_at
        && let Some(r) = releases.iter().find(|r| r.at >= at)
    {
        hit.status = Status::Released;
        hit.released_in = Some(r.tag.clone());
        hit.installed_has_fix = installed.map(|v| v >= r.version);
    }
    Some(hit)
}

/// 검색어에서 `repo:` · `is:` 같은 한정어와 연산자를 뺀다 — 다른 저장소를 뒤지지 못하게.
fn keywords(q: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in q
        .split_whitespace()
        .filter(|w| !w.contains(':') && !["OR", "AND", "NOT"].contains(w))
        .map(|w| w.trim_matches(|c: char| c == '"' || c == '(' || c == ')'))
        .filter(|w| !w.is_empty() && w.chars().count() <= WORD_CHARS)
    {
        if !out.iter().any(|o| o == w) {
            out.push(w.to_string());
        }
    }
    out.truncate(OR_WORDS);
    out
}

/// GitHub 검색은 조사가 붙은 한국어 낱말을 다른 낱말로 본다 — 모든 낱말이 맞는 것 뒤에 하나라도 맞는 것을 잇는다.
fn merged_items<'a>(all: &'a Value, any: &'a Value) -> Vec<&'a Value> {
    let mut seen = std::collections::HashSet::new();
    [all, any]
        .into_iter()
        .flat_map(|d| d["items"].as_array().into_iter().flatten())
        .filter(|n| seen.insert(n["number"].as_i64()))
        .take(SEARCH_FIRST)
        .collect()
}

async fn search(
    repo: &str,
    words: &[String],
    tok: Option<&str>,
) -> AppResult<(Value, Value, Value)> {
    let per_page = SEARCH_FIRST.to_string();
    let q_all = format!("repo:{repo} {}", words.join(" "));
    let q_any = format!("repo:{repo} {}", words.join(" OR "));
    let releases_path = format!("repos/{repo}/releases");
    let all_q = [("q", q_all.as_str()), ("per_page", per_page.as_str())];
    let any_q = [("q", q_any.as_str()), ("per_page", per_page.as_str())];
    tokio::try_join!(
        github_get("search/issues", &all_q, tok),
        github_get("search/issues", &any_q, tok),
        github_get(&releases_path, &[("per_page", "100")], tok),
    )
}

async fn lookup(ctx: &Ctx, query: &str) -> AppResult<ToolOutput> {
    let words = keywords(query);
    if words.is_empty() {
        return Err(AppError::invalid("query needs keywords"));
    }
    let token = tting_task_manager_accounts::source_token(ctx, "github", None)
        .await
        .ok()
        .flatten();
    let tok = token.as_deref();
    // 저장소 이름을 바꾸기 전에는 새 이름으로 찾을 수 없어 옛 이름으로 다시 묻는다.
    let (repo, (all, any, rels)) = match search(REPO, &words, tok).await {
        Ok(found) => (REPO, found),
        Err(e) => match search(legacy::APP_REPO, &words, tok).await {
            Ok(found) => (legacy::APP_REPO, found),
            Err(_) => return Err(e),
        },
    };
    let items = merged_items(&all, &any);
    let mut linked: Vec<Vec<Pr>> = vec![Vec::new(); items.len()];
    for (i, n) in items
        .iter()
        .enumerate()
        .filter(|(_, n)| is_open_issue(n))
        .take(LINK_LOOKUPS)
    {
        let num = n["number"].as_i64().unwrap_or_default();
        let path = format!("repos/{repo}/issues/{num}/timeline");
        match github_get(&path, &[("per_page", "100")], tok).await {
            Ok(t) => linked[i] = closing_prs(num, &t),
            Err(e) => tracing::debug!(issue = num, error = %e, "timeline not read"),
        }
    }
    let releases = releases(&rels);
    let installed = installed();
    let hits: Vec<Hit> = items
        .iter()
        .zip(&linked)
        .filter_map(|(n, l)| classify(n, l, &releases, installed))
        .collect();
    let listed: Vec<String> = hits
        .iter()
        .map(|h| {
            let s = serde_json::to_value(h.status).unwrap_or_default();
            format!("#{} {}", h.number, s.as_str().unwrap_or_default())
        })
        .collect();
    let words = words.join(" ");
    let summary = if hits.is_empty() {
        format!("nothing in {REPO} matches \"{words}\"")
    } else {
        format!("{} matches in {REPO}: {}", hits.len(), listed.join(", "))
    };
    Ok(ToolOutput::new(
        summary,
        json!({
            "repo": REPO,
            "installed": installed.map(|v| format!("{}.{}.{}", v[0], v[1], v[2])),
            "latest_release": releases.last().map(|r| r.tag.clone()),
            "matches": hits,
        }),
    ))
}

enum Claim {
    Sent(Value),
    Send(String),
}

/// 같은 키가 이미 나갔으면 그 결과, 아니면 `sending` 으로 잡는다. 하루 상한을 넘지 않을 때만.
async fn claim(db: &Store, payload: Value, key: String) -> AppResult<Claim> {
    db.write(move |tx| {
        let prior = first(
            tx,
            "SELECT id, state, result, created_at FROM outputs WHERE idempotency_key = ?1",
            [&key],
            |r| {
                Ok((
                    r.get::<_, String>("id")?,
                    r.get::<_, String>("state")?,
                    r.json_opt::<Value>("result")?,
                    r.time("created_at")?,
                ))
            },
        )?;
        if let Some((_, state, Some(result), _)) = &prior
            && state == "sent"
        {
            return Ok(Claim::Sent(result.clone()));
        }
        if let Some((_, state, _, at)) = &prior
            && state == "sending"
            && Utc::now() - *at < SENDING_STALE
        {
            return Err(AppError::conflict("this report is being sent right now"));
        }
        let today: i64 = scalar(
            tx,
            "SELECT count(*) FROM outputs WHERE target = ?1 AND kind = ?2 AND state = 'sent' AND created_at > ?3",
            params![TARGET, KIND, Ms(Utc::now() - Duration::days(1))],
        )?;
        if today >= DAILY_LIMIT {
            return Err(AppError::invalid(format!(
                "{DAILY_LIMIT} reports were already sent from this computer today; the report was not sent"
            )));
        }
        if let Some((id, ..)) = prior {
            exec(
                tx,
                "UPDATE outputs SET state = 'sending', attempts = attempts + 1, payload = ?2, created_at = ?3 WHERE id = ?1",
                params![id, Json(&payload), Ms::now()],
            )?;
            return Ok(Claim::Send(id));
        }
        let id = new_id();
        exec(
            tx,
            "INSERT INTO outputs (id, target, kind, payload, state, idempotency_key, attempts, created_at)
             VALUES (?1, ?2, ?3, ?4, 'sending', ?5, 1, ?6)",
            params![id, TARGET, KIND, Json(&payload), key, Ms::now()],
        )?;
        Ok(Claim::Send(id))
    })
    .await
}

fn build() -> String {
    if tting_task_manager_base::RELEASE {
        tting_task_manager_base::VERSION.to_string()
    } else {
        format!("{}-dev", tting_task_manager_base::VERSION)
    }
}

/// tting.ai 에 보낼 본문과, 같은 것을 한 번만 보내는 키.
fn prepare(a: &Value) -> AppResult<(Value, String)> {
    let body = clip(&scrub(require_str(a, "body")?.trim()), BODY_CHARS);
    let title = clip_line(&scrub(str_arg(a, "title").unwrap_or_default()), TITLE_CHARS);
    if body.is_empty() || title.is_empty() {
        return Err(AppError::invalid("title and body are required"));
    }
    let kind = str_arg(a, "kind")
        .filter(|k| LABELS.contains(k))
        .ok_or_else(|| AppError::invalid("kind must be bug or enhancement"))?;
    let issue = a["issue"].as_i64().filter(|n| *n > 0);
    let mut related: Vec<i64> = a["related"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter(|n| *n > 0 && Some(*n) != issue)
        .collect();
    related.dedup();
    related.truncate(RELATED_MAX);
    let key = match issue {
        Some(n) => format!("feedback:{n}:{}", &sha256_hex(&body)[..24]),
        None => format!("feedback:{}", &sha256_hex(title.to_lowercase())[..24]),
    };
    let mut payload = json!({
        "kind": kind,
        "title": title,
        "body": body,
        "app": {"version": build(), "os": std::env::consts::OS, "arch": std::env::consts::ARCH},
    });
    if let Some(n) = issue {
        payload["issue"] = json!(n);
    }
    if !related.is_empty() {
        payload["related"] = json!(related);
    }
    Ok((payload, key))
}

async fn report(ctx: &Ctx, a: &Value) -> AppResult<ToolOutput> {
    let (mut payload, key) = prepare(a)?;
    let db = ctx.app_sqlite()?;
    let id = match claim(db, payload.clone(), key).await? {
        Claim::Sent(result) => {
            return Ok(ToolOutput::new(
                "this report was already sent to the tting-task-manager team",
                result,
            ));
        }
        Claim::Send(id) => id,
    };
    if let Some(device) = tting_task_manager_accounts::install_id(&ctx.paths.home).await {
        payload["device"] = json!(device);
    }
    let api = ctx.config().tting.api_url;
    match send::tting_task_manager_feedback(&api, &payload).await {
        Ok(result) => {
            set_state(db, &id, "sent", None, Some(result.clone())).await?;
            ctx.events.changed("outputs");
            Ok(ToolOutput::new(
                "sent to the tting-task-manager team (they read it in Slack)",
                result,
            ))
        }
        Err(e) => {
            let msg = tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300);
            set_state(db, &id, "failed", Some(&msg), None).await?;
            Err(e)
        }
    }
}

pub(crate) fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        ctx,
        &skills,
        "feedback_lookup",
        vec![req("query", string())],
        |c, a, _| async move { lookup(&c, require_str(&a, "query")?).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "feedback_report",
        vec![
            req("title", string()),
            req("body", string()),
            req("kind", enumeration(&LABELS)),
            arg("issue", integer()),
            arg("related", array_of(integer())),
        ],
        |c, a, _| async move { report(&c, &a).await },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, at: &str) -> Value {
        json!({"tag_name": tag, "published_at": at, "draft": false})
    }

    fn list() -> Vec<Release> {
        releases(&json!([
            rel("app-v0.1.67", "2026-12-18T20:00:00Z"),
            rel("app-v0.1.66", "2026-12-18T19:00:00Z"),
            {"tag_name": "app-v0.1.68", "published_at": "2026-12-19T00:00:00Z", "draft": true},
            rel("hello-v0.2.1", "2026-12-18T21:00:00Z"),
        ]))
    }

    fn status(n: Value, linked: &[Pr], installed: Option<Version>) -> Hit {
        classify(&n, linked, &list(), installed).unwrap()
    }

    fn pr(number: i64, open: bool, merged_at: Option<&str>) -> Pr {
        Pr {
            number,
            url: format!("u/{number}"),
            open,
            merged_at: merged_at.and_then(|s| time(&json!(s))),
        }
    }

    #[test]
    fn releases_keep_app_tags_oldest_first() {
        let tags: Vec<String> = list().into_iter().map(|r| r.tag).collect();
        assert_eq!(tags, ["app-v0.1.66", "app-v0.1.67"]);
    }

    #[test]
    fn open_issue_by_linked_prs() {
        let issue = json!({"number": 187, "state": "open"});
        assert_eq!(status(issue.clone(), &[], None).status, Status::Open);
        let h = status(issue.clone(), &[pr(220, true, None)], None);
        assert_eq!(h.status, Status::InProgress);
        assert_eq!(h.pr.unwrap().number, 220);
        let h = status(issue, &[pr(221, false, Some("2026-12-20T07:00:00Z"))], None);
        assert_eq!(h.status, Status::Merged);
    }

    #[test]
    fn closed_issue_is_released_in_the_next_release() {
        let issue = json!({"number": 170, "state": "closed", "state_reason": "completed",
            "closed_at": "2026-12-18T19:30:00Z"});
        let h = status(issue.clone(), &[], Some([0, 1, 66]));
        assert_eq!(h.status, Status::Released);
        assert_eq!(h.released_in.as_deref(), Some("app-v0.1.67"));
        assert_eq!(h.installed_has_fix, Some(false));
        assert_eq!(
            status(issue.clone(), &[], Some([0, 1, 67])).installed_has_fix,
            Some(true)
        );
        assert_eq!(status(issue, &[], None).installed_has_fix, None);
    }

    #[test]
    fn pull_requests_by_state() {
        let p = |state: &str, merged: Value| {
            status(
                json!({"number": 1, "state": state, "pull_request": {"merged_at": merged}}),
                &[],
                Some([0, 1, 67]),
            )
            .status
        };
        assert_eq!(p("open", Value::Null), Status::InProgress);
        assert_eq!(p("closed", json!("2026-12-20T07:00:00Z")), Status::Merged);
        assert_eq!(p("closed", json!("2026-12-18T19:20:00Z")), Status::Released);
        assert_eq!(p("closed", Value::Null), Status::Closed);
    }

    #[test]
    fn closed_issues_by_reason() {
        let closed = |reason: &str| {
            status(
                json!({"number": 1, "state": "closed", "state_reason": reason,
                       "closed_at": "2026-12-20T06:51:22Z"}),
                &[],
                None,
            )
            .status
        };
        assert_eq!(closed("not_planned"), Status::NotPlanned);
        assert_eq!(closed("duplicate"), Status::Closed);
        assert_eq!(closed("completed"), Status::Merged);
    }

    #[test]
    fn only_closing_references_link_a_pr() {
        let ev = |n: i64, body: &str, repo: &str| {
            json!({"event": "cross-referenced", "source": {"issue": {
                "number": n, "html_url": format!("u/{n}"), "state": "open", "body": body,
                "pull_request": {"merged_at": null}, "repository": {"full_name": repo}}}})
        };
        let t = json!([
            ev(219, "Closes #187", REPO),
            ev(223, "#187 in_progress (PR #219)", REPO),
            ev(230, "fixes #1870", REPO),
            ev(231, "Fixes https://github.com/VMS-Holdings/tting-task-manager/issues/187", REPO),
            ev(232, "Closes #187", "someone/fork"),
            ev(233, "Closes #187", legacy::APP_REPO),
            ev(
                234,
                &format!("Fixes https://github.com/{}/issues/187", legacy::APP_REPO),
                REPO,
            ),
            ev(235, &format!("fixes {}#187", legacy::APP_REPO), REPO),
            {"event": "closed"},
        ]);
        let got: Vec<i64> = closing_prs(187, &t).iter().map(|p| p.number).collect();
        assert_eq!(got, [219, 231, 233, 234, 235]);
    }

    #[test]
    fn keywords_drop_qualifiers_and_operators() {
        assert_eq!(
            keywords("로그인  repo:other/secret is:open OR \"취소\" 로그인"),
            ["로그인", "취소"]
        );
        assert_eq!(keywords("a b c d e f g h").len(), OR_WORDS);
    }

    #[test]
    fn all_matches_come_before_any_matches() {
        let all = json!({"items": [{"number": 2}]});
        let any = json!({"items": [{"number": 1}, {"number": 2}, {"number": 3}]});
        let order: Vec<i64> = merged_items(&all, &any)
            .iter()
            .filter_map(|n| n["number"].as_i64())
            .collect();
        assert_eq!(order, [2, 1, 3]);
    }

    #[test]
    fn versions_parse_three_parts() {
        assert_eq!(version("0.1.67"), Some([0, 1, 67]));
        assert_eq!(version("0.1"), None);
        assert_eq!(version("0.1.6.7"), None);
        assert!(version("0.1.100").unwrap() > version("0.1.99").unwrap());
    }

    #[test]
    fn report_masks_secrets_and_keeps_links() {
        // 시험용 가짜 비밀은 레포 비밀 검사에 걸리지 않게 실행 중에 조립한다.
        let (p, _) = prepare(&json!({
            "title": "Cancel is missing",
            "kind": "bug",
            "body": format!("{}=abcdef123456 shown", "token"),
            "issue": 187,
            "related": [187, 173, -1],
        }))
        .unwrap();
        assert!(!p["body"].as_str().unwrap().contains("abcdef123456"));
        assert_eq!(p["issue"], 187);
        assert_eq!(p["related"], json!([173]));
        assert_eq!(p["kind"], "bug");
        assert!(p["app"]["version"].as_str().unwrap().ends_with("-dev"));
    }

    #[test]
    fn report_needs_title_body_and_kind() {
        assert!(prepare(&json!({"body": "x", "kind": "bug"})).is_err());
        assert!(prepare(&json!({"body": "x", "title": "t", "kind": "question"})).is_err());
        assert!(prepare(&json!({"body": " ", "title": "t", "kind": "bug"})).is_err());
    }
}
