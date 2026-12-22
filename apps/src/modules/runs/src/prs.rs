//! Run 이 낸 PR 과 GitHub 에서 읽은 상태(Draft · 열림 · 머지됨 · 닫힘).
//! 상태는 할 일을 열 때 그 할 일의 Run 것만 읽는다(`runs.read_prs`). 주기적으로 읽지 않는다.
//! GitHub 연결이 없거나 읽지 못한 PR 은 상태 없이 둔다. 오류를 띄우지 않는다.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Transaction, params};
use tting_task_manager_db::{Ms, Store, all, exec};
use tting_task_manager_mcp::{Http, LiveHttp};
use tting_task_manager_runtime::Ctx;

const SOURCE: &str = "github";
/// 한 번에 읽는 PR 수. 넘으면 최근에 낸 것부터 읽는다.
const READ_MAX: i64 = 30;
/// 방금 읽은 PR 은 다시 읽지 않는다 (할 일을 여러 칸에서 함께 열 때).
const FRESH_FOR: chrono::TimeDelta = chrono::TimeDelta::seconds(60);
const WAIT: Duration = Duration::from_secs(10);

static HTTP: LazyLock<LiveHttp> = LazyLock::new(LiveHttp::default);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunPr {
    pub url: String,
    /// `draft` · `open` · `merged` · `closed`. 읽은 적이 없으면 없다
    pub state: Option<String>,
}

fn clean(url: &str) -> &str {
    url.trim().trim_end_matches('/')
}

/// Run 이 낸 PR 을 적는다. 이미 낸 PR 이면 그대로 둔다.
pub fn add_in(tx: &Transaction<'_>, run_id: &str, url: &str) -> AppResult<()> {
    exec(
        tx,
        "INSERT OR IGNORE INTO run_prs (run_id, url, created_at) VALUES (?1, ?2, ?3)",
        params![run_id, clean(url), Ms::now()],
    )?;
    Ok(())
}

pub async fn add(db: &Store, run_id: &str, url: &str) -> AppResult<()> {
    let (run_id, url) = (run_id.to_owned(), url.to_owned());
    db.write(move |tx| add_in(tx, &run_id, &url)).await
}

/// `https://github.com/acme/shop/pull/12` → `repos/acme/shop/pulls/12`
fn api_path(url: &str) -> Option<String> {
    let mut parts = clean(url).strip_prefix("https://github.com/")?.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    let number = match (parts.next()?, parts.next()?, parts.next()) {
        ("pull", n, None) => n.parse::<u64>().ok()?,
        _ => return None,
    };
    Some(format!("repos/{owner}/{repo}/pulls/{number}"))
}

fn state_of(v: &Value) -> Option<&'static str> {
    let merged = v["merged"] == true || v["merged_at"].is_string();
    match v["state"].as_str()? {
        _ if merged => Some("merged"),
        "closed" => Some("closed"),
        "open" if v["draft"] == true => Some("draft"),
        "open" => Some("open"),
        _ => None,
    }
}

fn api_base() -> String {
    std::env::var("TTING_TASK_MANAGER_GITHUB_API_URL")
        .unwrap_or_else(|_| "https://api.github.com".into())
}

fn headers(token: &str) -> [(String, String); 3] {
    [
        ("Authorization".to_string(), format!("Bearer {token}")),
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
        ("User-Agent".to_string(), "tting-task-manager".to_string()),
    ]
}

/// 연결한 GitHub 계정의 토큰. 계정마다 볼 수 있는 저장소가 달라 모두 쓴다.
async fn tokens(ctx: &Ctx) -> Vec<String> {
    let names: Vec<String> = ctx
        .config()
        .accounts
        .iter()
        .filter(|(_, a)| a.source == SOURCE)
        .map(|(n, _)| n.clone())
        .collect();
    let mut out = Vec::new();
    for n in names {
        match tting_task_manager_accounts::access_token(ctx, &n, None).await {
            Ok(t) => out.push(t),
            Err(e) => tracing::debug!(account = %n, error = %e, "no GitHub token for PR states"),
        }
    }
    out
}

/// 볼 수 있는 계정이 나올 때까지 차례로 물어본다.
async fn read(http: &dyn Http, base: &str, tokens: &[String], url: &str) -> Option<&'static str> {
    let path = api_path(url)?;
    let at = format!("{base}/{path}");
    for t in tokens {
        let headers = headers(t);
        let ask = http.request("GET", &at, &headers, None);
        match tokio::time::timeout(WAIT, ask).await {
            Ok(Ok(v)) => return state_of(&v),
            Ok(Err(e)) => tracing::debug!(pr = url, error = %e, "PR state not read"),
            Err(_) => tracing::debug!(pr = url, "PR state read timed out"),
        }
    }
    None
}

/// 다시 읽을 PR: `(run, url, 지금 적힌 상태)`. 머지된 PR 은 더 바뀌지 않으니 읽지 않는다.
type Due = (String, String, Option<String>);

async fn due(db: &Store, task_id: &str) -> AppResult<Vec<Due>> {
    let task = task_id.to_owned();
    let stale = Ms(Utc::now() - FRESH_FOR);
    db.read(move |c| {
        all(
            c,
            "SELECT p.run_id, p.url, p.state FROM run_prs p JOIN runs r ON r.id = p.run_id
             WHERE r.task_id = ?1 AND r.deleted_at IS NULL AND COALESCE(p.state, '') <> 'merged'
               AND COALESCE(p.checked_at, 0) < ?2
             ORDER BY p.created_at DESC, p.rowid DESC LIMIT ?3",
            params![task, stale, READ_MAX],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    })
    .await
}

async fn read_all(
    db: &Store,
    due: Vec<Due>,
    http: &dyn Http,
    base: &str,
    tokens: &[String],
) -> AppResult<usize> {
    let mut changed = 0;
    for (run_id, url, before) in due {
        let Some(state) = read(http, base, tokens, &url).await else {
            continue;
        };
        if before.as_deref() != Some(state) {
            changed += 1;
        }
        db.write(move |tx| {
            exec(
                tx,
                "UPDATE run_prs SET state = ?3, checked_at = ?4 WHERE run_id = ?1 AND url = ?2",
                params![run_id, url, state, Ms::now()],
            )?;
            Ok(())
        })
        .await?;
    }
    Ok(changed)
}

/// 할 일의 Run 이 낸 PR 의 상태를 읽어 적는다. 바뀐 수를 돌려준다.
pub async fn refresh_with(
    db: &Store,
    task_id: &str,
    http: &dyn Http,
    base: &str,
    tokens: &[String],
) -> AppResult<usize> {
    let due = due(db, task_id).await?;
    read_all(db, due, http, base, tokens).await
}

/// `runs.read_prs`: 할 일을 열 때 화면이 부른다. 상태가 바뀌었으면 Run 목록을 다시 읽게 한다.
pub async fn refresh(ctx: &Arc<Ctx>, task: &str) -> AppResult<Value> {
    let task_id = tting_task_manager_base::refs::parse_ref(task)?;
    let db = ctx.app_sqlite()?;
    let due = due(db, &task_id).await?;
    if due.is_empty() {
        return Ok(json!({"changed": 0}));
    }
    let tokens = tokens(ctx).await;
    let changed = read_all(db, due, &*HTTP, &api_base(), &tokens).await?;
    if changed > 0 {
        ctx.events.changed("runs");
    }
    Ok(json!({"changed": changed}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pr_urls_become_api_paths() {
        assert_eq!(
            api_path("https://github.com/acme/shop/pull/12/").as_deref(),
            Some("repos/acme/shop/pulls/12")
        );
        assert_eq!(api_path("https://github.com/acme/shop/issues/12"), None);
        assert_eq!(api_path("https://github.com/acme/shop/pull/12/files"), None);
        assert_eq!(api_path("https://example.com/acme/shop/pull/12"), None);
    }

    #[test]
    fn states_follow_github() {
        let s = |v: Value| state_of(&v);
        assert_eq!(s(json!({"state": "open", "draft": true})), Some("draft"));
        assert_eq!(s(json!({"state": "open", "draft": false})), Some("open"));
        assert_eq!(
            s(json!({"state": "closed", "merged": true})),
            Some("merged")
        );
        assert_eq!(
            s(json!({"state": "closed", "merged_at": "2026-12-22T05:20:00Z"})),
            Some("merged")
        );
        assert_eq!(
            s(json!({"state": "closed", "merged": false, "merged_at": null})),
            Some("closed")
        );
        assert_eq!(s(json!({"message": "Not Found"})), None);
    }
}
