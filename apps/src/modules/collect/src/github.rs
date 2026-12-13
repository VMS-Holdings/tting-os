//! GitHub REST 검색으로 등록된 project 저장소의 PR · 이슈 · 커밋 · 리뷰 요청 (b06 §2-3). `gh` CLI 는 쓰지 않는다.
//! 수집 대상은 `config.yml` `workspaces[].projects[].git.url` 의 GitHub 저장소뿐이고, 구독은 (계정, 저장소, 명부 사람)마다 하나다.

use std::sync::LazyLock;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::{self, Item, NewItem};
use tting_os_store::ops;

use crate::Collector;
use crate::common::{parse_time, ptr_str, record_link_refs, save, target_activity};
use crate::env::{Account, CollectEnv, Report};

static LINEAR_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Z][A-Z0-9]{1,9}-\d+)\b").expect("re"));

pub struct GitHub;

/// 검색 응답의 `items` 배열을 꺼낸다.
fn take_items(mut v: Value) -> Vec<Value> {
    match v.get_mut("items").map(Value::take) {
        Some(Value::Array(a)) => a,
        _ => vec![],
    }
}

fn api_base() -> String {
    std::env::var("TTING_OS_GITHUB_API_URL").unwrap_or_else(|_| "https://api.github.com".into())
}

/// 검색어 인코딩 (공백 → `+`). `:` · `/` 는 그대로 둔다.
fn encode_q(q: &str) -> String {
    q.chars()
        .map(|c| match c {
            ' ' => "+".to_string(),
            c if c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '-' | '_' | '.' | '@') => {
                c.to_string()
            }
            c => {
                let mut b = [0u8; 4];
                c.encode_utf8(&mut b)
                    .bytes()
                    .map(|x| format!("%{x:02X}"))
                    .collect()
            }
        })
        .collect()
}

async fn search(env: &CollectEnv, token: &str, path: &str, q: &str) -> AppResult<Value> {
    let url = format!("{}/{path}?q={}&per_page=100", api_base(), encode_q(q));
    let headers = [
        ("Authorization".to_string(), format!("Bearer {token}")),
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
        ("User-Agent".to_string(), "tting-os".to_string()),
    ];
    env.http.request("GET", &url, &headers, None).await
}

/// git 주소 → `owner/name` (github.com 만).
pub fn github_repo(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = u
        .strip_prefix("https://github.com/")
        .or_else(|| u.strip_prefix("http://github.com/"))
        .or_else(|| u.strip_prefix("git@github.com:"))
        .or_else(|| u.strip_prefix("ssh://git@github.com/"))?;
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !owner.is_empty() && !name.is_empty())
        .then(|| format!("{owner}/{name}"))
}

/// 설정에 등록된 project 저장소 (중복 없이).
pub fn project_repos(cfg: &tting_os_config::Config) -> Vec<String> {
    let mut v: Vec<String> = cfg
        .workspaces
        .iter()
        .flat_map(|w| w.projects.iter())
        .filter_map(|p| p.git.as_ref().and_then(|g| github_repo(&g.url)))
        .collect();
    v.sort();
    v.dedup();
    v
}

#[async_trait]
impl Collector for GitHub {
    fn source(&self) -> &'static str {
        "github"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let pool = &env.pool;
        let repos = project_repos(&env.config);
        let mut keep = Vec::new();
        let people: Vec<String> = env
            .config
            .people
            .iter()
            .filter_map(|p| p.github.clone())
            .collect();
        for repo in &repos {
            for login in &people {
                keep.push(format!("{repo}:{login}"));
            }
        }
        // 설정에서 빠진 저장소의 구독은 끈다 (모은 원문은 그대로 둔다).
        ops::disable_subscriptions_except(pool, &acc.name, "github", &keep).await?;
        if keep.is_empty() {
            rep.note = Some("no GitHub project repositories in config.yml".into());
            return Ok(());
        }
        let token = env
            .secrets
            .get(&acc.name)
            .await
            .ok_or_else(|| AppError::unavailable(crate::missing_token_note(&acc.name)))?;
        for repo in &repos {
            for login in &people {
                let scope = format!("{repo}:{login}");
                let sub =
                    ops::ensure_subscription(pool, &acc.name, "github", "person", &scope, None)
                        .await?;
                let now = Utc::now();
                if sub.seeded_at.is_none() {
                    let q = format!("repo:{repo} is:open involves:{login}");
                    for it in take_items(search(env, &token, "search/issues", &q).await?) {
                        save_issue(env, acc, rep, &it, None, repo).await?;
                        rep.bump("seeded");
                    }
                    ops::mark_seeded(pool, &sub.id).await?;
                }
                let since = ops::get_cursor(pool, &sub.id)
                    .await?
                    .and_then(|c| parse_time(Some(&c)))
                    .or(acc.collect_from)
                    .unwrap_or_else(|| now - Duration::days(7));
                let day = since.format("%Y-%m-%d").to_string();
                let q = format!("repo:{repo} involves:{login} updated:>={day}");
                for it in take_items(search(env, &token, "search/issues", &q).await?) {
                    save_issue(env, acc, rep, &it, None, repo).await?;
                }
                let q = format!("repo:{repo} is:open is:pr review-requested:{login}");
                for it in take_items(search(env, &token, "search/issues", &q).await?) {
                    save_issue(env, acc, rep, &it, Some(login), repo).await?;
                }
                let q = format!("repo:{repo} author:{login} committer-date:>={day}");
                for c in take_items(search(env, &token, "search/commits", &q).await?) {
                    save_commit(env, acc, rep, &c, repo).await?;
                }
                ops::set_sync(pool, &sub.id, Some(&now.to_rfc3339()), "ok", None).await?;
            }
        }
        Ok(())
    }
}

async fn implements(env: &CollectEnv, item: &Item, text: &str) -> AppResult<()> {
    for k in LINEAR_KEY.captures_iter(text) {
        if let Some(t) = items::find_by_source(&env.pool, "linear", &k[1]).await? {
            items::add_link(
                &env.pool,
                &item.id,
                &t.id,
                "implements",
                "collect",
                Some(&k[1]),
            )
            .await?;
        }
    }
    Ok(())
}

async fn save_issue(
    env: &CollectEnv,
    acc: &Account,
    rep: &mut Report,
    it: &Value,
    review_for: Option<&str>,
    want_repo: &str,
) -> AppResult<Option<Item>> {
    let pool = &env.pool;
    let repo = ptr_str(it, "/repository_url")
        .map(|u| {
            u.trim_start_matches("https://api.github.com/repos/")
                .to_string()
        })
        .unwrap_or_default();
    // 검색 결과에 다른 저장소가 섞여 와도 저장하지 않는다 (b06 §8 시나리오 4).
    if !repo.eq_ignore_ascii_case(want_repo) {
        rep.bump("dropped_repo");
        return Ok(None);
    }
    let number = it.get("number").and_then(Value::as_i64).unwrap_or(0);
    let is_pr = it.get("pull_request").is_some();
    let merged = it
        .pointer("/pull_request/merged_at")
        .is_some_and(|m| !m.is_null());
    let state = if merged {
        "merged".to_string()
    } else {
        ptr_str(it, "/state")
            .map(str::to_string)
            .unwrap_or_else(|| "open".into())
    };
    let author = ptr_str(it, "/user/login").map(str::to_string);
    let created = parse_time(it.get("created_at").and_then(Value::as_str));
    let updated = parse_time(it.get("updated_at").and_then(Value::as_str))
        .or(created)
        .unwrap_or_else(Utc::now);
    let actor = match &author {
        Some(a) => items::person_for(pool, "github", a).await?,
        None => None,
    };
    let title = ptr_str(it, "/title").map(str::to_string);
    let body = ptr_str(it, "/body").unwrap_or_default();
    let key = format!("{repo}#{number}");
    let verb = if created.is_some_and(|c| c >= updated - Duration::minutes(1)) {
        "open"
    } else {
        "update"
    };
    let item = save(
        pool,
        acc,
        rep,
        NewItem {
            kind: "issue".into(),
            title: title.clone(),
            body: Some(body.to_string()),
            source: "github".into(),
            source_id: key.clone(),
            account: Some(acc.name.clone()),
            url: ptr_str(it, "/html_url").map(str::to_string),
            status: Some(state),
            tags: vec![if is_pr { "pr".into() } else { "issue".into() }],
            meta: json!({"repo": repo, "number": number, "is_pr": is_pr, "author": author, "thread_key": format!("github:{key}")}),
            created_at: created,
            updated_at: Some(updated),
            done_at: parse_time(it.get("closed_at").and_then(Value::as_str)),
            ..Default::default()
        },
        actor.as_deref(),
        verb,
        updated,
    )
    .await?;
    if let Some(a) = ptr_str(it, "/assignees/0/login")
        && let Some(pid) = items::person_for(pool, "github", a).await?
        && items::add_link(pool, &item.id, &pid, "assigned_to", "collect", None).await?
    {
        target_activity(pool, acc, rep, &item, &pid, "assigned", updated).await?;
    }
    if let Some(login) = review_for
        && let Some(pid) = items::person_for(pool, "github", login).await?
    {
        if items::add_link(pool, &item.id, &pid, "review_requested", "collect", None).await? {
            target_activity(pool, acc, rep, &item, &pid, "review_requested", updated).await?;
        }
        rep.bump("review_requests");
    }
    implements(env, &item, &format!("{} {body}", title.unwrap_or_default())).await?;
    record_link_refs(pool, &item, body, rep).await?;
    Ok(Some(item))
}

async fn save_commit(
    env: &CollectEnv,
    acc: &Account,
    rep: &mut Report,
    c: &Value,
    want_repo: &str,
) -> AppResult<()> {
    let pool = &env.pool;
    let sha = ptr_str(c, "/sha").unwrap_or_default();
    let repo = ptr_str(c, "/repository/full_name").unwrap_or_default();
    if !repo.eq_ignore_ascii_case(want_repo) {
        rep.bump("dropped_repo");
        return Ok(());
    }
    let msg = ptr_str(c, "/commit/message").unwrap_or_default();
    let at: DateTime<Utc> = parse_time(ptr_str(c, "/commit/author/date")).unwrap_or_else(Utc::now);
    let actor = match ptr_str(c, "/author/login") {
        Some(l) => items::person_for(pool, "github", l).await?,
        None => None,
    };
    let item = save(
        pool,
        acc,
        rep,
        NewItem {
            kind: "commit".into(),
            title: Some(msg.lines().next().unwrap_or("").to_string()),
            body: Some(msg.to_string()),
            source: "github".into(),
            source_id: format!("{repo}@{sha}"),
            account: Some(acc.name.clone()),
            url: ptr_str(c, "/html_url").map(str::to_string),
            meta: json!({"repo": repo, "sha": sha}),
            created_at: Some(at),
            ..Default::default()
        },
        actor.as_deref(),
        "commit",
        at,
    )
    .await?;
    implements(env, &item, msg).await
}
