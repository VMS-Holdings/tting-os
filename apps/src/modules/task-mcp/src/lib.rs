//! Task MCP: 켜 둔 연결에서 나에게 걸린 일을 할 일로 만들고, 원본이 바뀌면 할 일도 맞춘다.
//! 배정된 일은 바로 할 일이 되고, 나머지(나를 부른 글 · 메시지 · 메일 · 리뷰 요청)는 할 일인지 판정한다([`intake`]).
//! 원본에는 쓰지 않는다. 켜고 끄는 것은 설정 `accounts.<계정>.task` 다.

mod intake;
mod schema;
mod sync;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_accounts::store::{TASK, identity_of, is_task};
use tting_task_manager_accounts::{CtxTokens, names};
use tting_task_manager_base::{AppError, AppResult, via::Who};
use tting_task_manager_collect::github::github_repo;
use tting_task_manager_collect::work::{self, Known, LINKS, Work};
use tting_task_manager_collect::{Account, env::LiveHttp};
use tting_task_manager_config::{AccountConfig, Config, EditOp};
use tting_task_manager_db::rusqlite::Transaction;
use tting_task_manager_model::LiveModel;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use intake::Shown;
use sync::{Place, Round};

const WORKSPACE: &str = "task_workspace";
const CRITERIA: &str = "task_criteria";
const LINKS_MAX: usize = 20;
const CRITERIA_CHARS: usize = 2_000;
const READ_TIMEOUT: Duration = Duration::from_secs(180);
const MEMORY_TIMEOUT: Duration = Duration::from_secs(30);

static HTTP: LazyLock<LiveHttp> = LazyLock::new(LiveHttp::default);
/// 같은 일을 두 번 만들지 않게 한 번에 한 회차만.
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// 계정마다 마지막 회차. 앱을 켜면 바로 다시 읽어서 저장하지 않는다.
static LAST: LazyLock<Mutex<HashMap<String, Last>>> = LazyLock::new(Default::default);

#[derive(Debug, Clone, Serialize)]
struct Last {
    at: DateTime<Utc>,
    error: Option<String>,
    /// 다 읽었는가. 판정만 실패했으면 `true`
    #[serde(skip)]
    read: bool,
}

#[derive(Debug, Serialize)]
struct Row {
    account: String,
    enabled: bool,
    links: Vec<String>,
    /// 앱이 찾아 보고 있는 파일 수 (Figma)
    files: Option<usize>,
    workspace: Option<String>,
    /// 할 일인지 판정하는 것이 온다
    judges: bool,
    /// 사용자가 적은 판정 기준
    criteria: Option<String>,
    /// 이 연결에서 온 열린 할 일 수
    open: i64,
    /// 사용자가 정해야 하는 것의 수
    unsure: i64,
    last: Option<Last>,
}

#[derive(Debug, Deserialize)]
struct SetArgs {
    account: String,
    enabled: Option<bool>,
    links: Option<Vec<String>>,
    workspace: Option<String>,
    criteria: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AccountArgs {
    account: String,
}

/// 계정 하나가 받은 것 전부, 또는 하나.
#[derive(Debug, Deserialize)]
struct ReceivedArgs {
    account: Option<String>,
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DecideArgs {
    id: String,
    task: bool,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "task_mcp.list", |c, _: NoArgs| async move {
        Ok(json!({"items": list(&c).await?}))
    });
    r.handle(&ctx, "task_mcp.set", |c, a: SetArgs| async move {
        set(&c, a).await
    });
    r.handle(&ctx, "task_mcp.sync", |c, a: AccountArgs| async move {
        let account = key_of(&c.config(), &a.account)?;
        work::hurry(&account_of(&c.config(), &account)?.source, &account).await;
        Ok(json!(run(&c, &account).await?))
    });
    r.handle(&ctx, "task_mcp.received", |c, a: ReceivedArgs| async move {
        let account = a.account.map(|n| key_of(&c.config(), &n)).transpose()?;
        let rows = c.app_sqlite()?.read(move |db| match (a.id, account) {
            (Some(id), _) => Ok(vec![intake::one(db, &id)?]),
            (None, Some(account)) => intake::list(db, &account),
            (None, None) => Err(AppError::invalid("account or id is required")),
        });
        let cfg = c.config();
        let rows: Vec<Shown> = rows.await?.into_iter().map(|r| owned(&cfg, r)).collect();
        Ok(json!({"items": rows}))
    });
    r.handle(&ctx, "task_mcp.decide", |c, a: DecideArgs| async move {
        Ok(json!(decide(&c, a).await?))
    });
    r
}

/// 설정 `loops.collect` 간격마다 켜 둔 연결을 모두 읽는다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let c = ctx.clone();
    tting_task_manager_runtime::every_setting(c, "collect", move || {
        let ctx = ctx.clone();
        async move {
            let cfg = ctx.config();
            let accounts: Vec<String> = cfg.accounts.keys().cloned().collect();
            let prune = ctx
                .app_sqlite()?
                .write(move |tx| intake::prune(tx, &accounts));
            prune.await?;
            for name in cfg
                .accounts
                .iter()
                .filter(|(_, a)| is_task(a))
                .map(|(n, _)| n)
            {
                if let Err(e) = run(&ctx, name).await {
                    tracing::warn!(account = %name, error = %e, "task mcp read failed");
                }
            }
            Ok(())
        }
    });
}

/// 화면은 계정 키를, AI 는 도구 결과에서 본 연결 이름을 준다.
fn key_of(cfg: &Config, name: &str) -> AppResult<String> {
    if cfg.accounts.contains_key(name) {
        return Ok(name.to_string());
    }
    let (key, _) =
        tting_task_manager_accounts::names::pick(cfg, name, |_, a| work::supports(&a.source))?;
    Ok(key.clone())
}

fn account_of<'a>(cfg: &'a Config, name: &str) -> AppResult<&'a AccountConfig> {
    let a = cfg.accounts.get(name);
    a.filter(|a| work::supports(&a.source)).ok_or_else(|| {
        AppError::invalid(format!("{name}: not a task source"))
            .with_key("server.error.task_mcp_unsupported", Default::default())
    })
}

async fn list(ctx: &Arc<Ctx>) -> AppResult<Vec<Row>> {
    let cfg = ctx.config();
    let (open, unsure) = ctx
        .app_sqlite()?
        .read(|c| Ok((sync::open_counts(c)?, intake::unsure_counts(c)?)))
        .await?;
    let last = LAST.lock().expect("task mcp status").clone();
    let rows = cfg
        .accounts
        .iter()
        .filter(|(_, a)| work::supports(&a.source));
    Ok(rows
        .map(|(name, a)| {
            let acc = Account::from_config(name, a);
            Row {
                account: name.clone(),
                enabled: is_task(a),
                links: acc.extra_list(LINKS),
                files: work::files(&a.source, name),
                workspace: acc.extra_str(WORKSPACE),
                judges: work::judges(&a.source),
                criteria: acc.extra_str(CRITERIA),
                open: open.get(name).copied().unwrap_or(0),
                unsure: unsure.get(name).copied().unwrap_or(0),
                last: last.get(name).cloned(),
            }
        })
        .collect())
}

/// 켜 둔 연결에서 받은 것 가운데 사용자가 정해야 하는 것.
pub async fn unsure(ctx: &Ctx) -> AppResult<Vec<Shown>> {
    let cfg = ctx.config();
    let mut rows = ctx.app_sqlite()?.read(intake::unsure).await?;
    rows.retain(|r| cfg.accounts.get(&r.account).is_some_and(is_task));
    Ok(rows)
}

fn owned(cfg: &Config, mut r: Shown) -> Shown {
    let connection = cfg.connection_of(&r.account);
    r.owner = connection.and_then(|(_, c)| identity_of(c.identity.as_ref()).1);
    r
}

async fn decide(ctx: &Arc<Ctx>, a: DecideArgs) -> AppResult<Shown> {
    let db = ctx.app_sqlite()?;
    let id = a.id.clone();
    let account = db.read(move |c| Ok(intake::get(c, &id)?.account)).await?;
    let cfg = ctx.config();
    let place = place(&cfg, &account, account_of(&cfg, &account)?);
    let now = Utc::now();
    let id = a.id.clone();
    let before = db.read(move |c| intake::one(c, &id)).await?.task;
    let shown = db
        .write(move |tx| intake::decide(tx, &place, &a.id, a.task, now))
        .await?;
    ctx.events.changed("accounts");
    ctx.events.changed("tasks");
    if let Some(task) = before.as_ref().or(shown.task.as_ref()) {
        let id = tting_task_manager_base::refs::parse_ref(task)?;
        tting_task_manager_app::removal::after(ctx, &id).await?;
    }
    Ok(owned(&cfg, shown))
}

async fn set(ctx: &Arc<Ctx>, a: SetArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    let account = account_of(&cfg, &a.account)?;
    let path = |key| ["accounts", a.account.as_str(), key];
    let mut ops = Vec::new();
    if let Some(l) = a.links {
        let l: Vec<String> = l.iter().map(|u| u.trim().to_string()).collect();
        let l: Vec<String> = l.into_iter().filter(|u| !u.is_empty()).collect();
        if let Some(bad) = l.iter().find(|u| !work::accepts_link(&account.source, u)) {
            return Err(AppError::invalid(format!("unreadable link: {bad}")).keyed(
                "server.error.task_link_invalid",
                "url",
                bad.as_str(),
            ));
        }
        if l.len() > LINKS_MAX {
            return Err(
                AppError::invalid(format!("at most {LINKS_MAX} links")).keyed(
                    "server.error.task_links_too_many",
                    "max",
                    LINKS_MAX,
                ),
            );
        }
        ops.push(EditOp::set(&path(LINKS), l));
    }
    let enabled = a.enabled.unwrap_or(is_task(account));
    if let Some(w) = a.workspace.as_deref().map(str::trim) {
        if !w.is_empty() && !cfg.workspaces.iter().any(|x| x.name == w) {
            return Err(AppError::invalid(format!("no workspace {w}")).keyed(
                "server.error.invalid_workspace",
                "workspace",
                w,
            ));
        }
        ops.push(match w {
            "" => EditOp::delete(&path(WORKSPACE)),
            w => EditOp::set(&path(WORKSPACE), w),
        });
    }
    let criteria = a.criteria.as_deref().map(str::trim);
    if let Some(c) = criteria {
        if c.chars().count() > CRITERIA_CHARS {
            return Err(AppError::invalid("criteria too long").keyed(
                "server.error.task_criteria_too_long",
                "max",
                CRITERIA_CHARS,
            ));
        }
        ops.push(match c {
            "" => EditOp::delete(&path(CRITERIA)),
            c => EditOp::set(&path(CRITERIA), c),
        });
    }
    let before = Account::from_config(&a.account, account).extra_str(CRITERIA);
    let judge_again = criteria.is_some_and(|c| c != before.as_deref().unwrap_or_default());
    ops.push(match enabled {
        true => EditOp::set(&path(TASK), true),
        false => EditOp::delete(&path(TASK)),
    });
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    if judge_again {
        let name = a.account.clone();
        let again = ctx
            .app_sqlite()?
            .write(move |tx| intake::judge_again(tx, &name));
        again.await?;
    }
    LAST.lock().expect("task mcp status").remove(&a.account);
    ctx.events.changed("accounts");
    if enabled {
        let (ctx, name, source) = (ctx.clone(), a.account, account.source.clone());
        tokio::spawn(async move {
            work::hurry(&source, &name).await;
            if let Err(e) = run(&ctx, &name).await {
                tracing::warn!(account = %name, error = %e, "task mcp read failed");
            }
        });
    }
    Ok(json!({"ok": true}))
}

/// 계정 하나를 읽어 할 일에 맞추고 나머지를 판정한다. 결과와 실패 이유는 [`LAST`] 에 남는다.
async fn run(ctx: &Arc<Ctx>, name: &str) -> AppResult<Round> {
    let _one = RUNNING.lock().await;
    let at = Utc::now();
    let read = read_and_apply(ctx, name).await;
    let ok = read.is_ok();
    let res = match read {
        Ok((mut round, place)) => {
            if round.any() {
                ctx.events.changed("tasks");
            }
            judge(ctx, name, place).await.map(|judged| {
                round += judged;
                round
            })
        }
        Err(e) => Err(e),
    };
    let error = res.as_ref().err().map(|e| match e.key() {
        Some(k) => ctx.t(k, &e.vars().clone().into_iter().collect()),
        None => tting_task_manager_scrub::scrubbed_line(e.text(), 200),
    });
    LAST.lock().expect("task mcp status").insert(
        name.into(),
        Last {
            at,
            error,
            read: ok,
        },
    );
    ctx.events.changed("accounts");
    // 판정이 중간에 실패해도 앞 묶음에서 정한 것은 보여야 한다
    if res.as_ref().map_or(ok, |r| r.any()) {
        ctx.events.changed("tasks");
    }
    res
}

async fn judge(ctx: &Arc<Ctx>, name: &str, place: Arc<Place>) -> AppResult<Round> {
    let cfg = ctx.config();
    let account = account_of(&cfg, name)?;
    let criteria = Account::from_config(name, account).extra_str(CRITERIA);
    let judged = intake::judge(ctx, &LiveModel, &place, criteria.as_deref()).await;
    let mut round = judged.map_err(|e| {
        let why = tting_task_manager_scrub::scrubbed_line(e.text(), 200);
        AppError::unavailable(format!("not judged: {why}")).keyed(
            "server.error.task_not_judged",
            "reason",
            why,
        )
    })?;
    match intake::rewrite(ctx, &LiveModel, &place).await {
        Ok(r) => round += r,
        // 옛 언어의 글이 보일 뿐이라 다음 회차에 다시 한다
        Err(e) => tracing::warn!(account = %name, error = %e, "task text not rewritten"),
    }
    Ok(round)
}

async fn read_and_apply(ctx: &Arc<Ctx>, name: &str) -> AppResult<(Round, Arc<Place>)> {
    let cfg = ctx.config();
    let account = account_of(&cfg, name)?;
    let place = Arc::new(place(&cfg, name, account));
    let db = ctx.app_sqlite()?;
    let now = Utc::now();
    let acc = name.to_string();
    let known = db.read(move |c| sync::known(c, &acc)).await?;
    let found: Vec<Work> = if work::is_inbox(&account.source) {
        let args = json!({"account": name, "known": known});
        match ctx
            .call_rpc_within("memory.calls", args, MEMORY_TIMEOUT)
            .await?
        {
            Some(v) => serde_json::from_value(v["items"].clone())?,
            // 기억을 아직 못 읽는다. 다음 회차에 읽는다.
            None => return Ok((Round::default(), place)),
        }
    } else {
        let acc = Account::from_config(name, account);
        let tokens = CtxTokens(ctx.clone());
        let last = LAST.lock().expect("task mcp status").get(name).cloned();
        let last = last.filter(|l| l.read).map(|l| l.at);
        let store = ctx.memory_sqlite().ok();
        let job = work::read(&*HTTP, &tokens, &cfg, store, &acc, &known, last);
        tokio::time::timeout(READ_TIMEOUT, job)
            .await
            .map_err(|_| AppError::unavailable(format!("{name}: read timed out")))??
    };
    let p = place.clone();
    let round = db
        .write(move |tx| take_in(tx, &p, found, &known, now))
        .await?;
    Ok((round, place))
}

/// 읽은 것을 가른다. 배정된 일과 이미 할 일인 것은 할 일에 맞추고, 할 일인지 모르는 것은 받아 두어 판정을 기다린다.
fn take_in(
    tx: &Transaction<'_>,
    p: &Place,
    found: Vec<Work>,
    known: &[Known],
    now: DateTime<Utc>,
) -> AppResult<Round> {
    let mut mine = Vec::new();
    let mut unclear = Vec::new();
    for w in found {
        if !w.judge {
            intake::forget(tx, &p.source, &w.id)?;
        } else if sync::task(tx, &p.source, &w.id)?.is_none() {
            unclear.push(w);
            continue;
        }
        mine.push(w);
    }
    let round = sync::apply(tx, p, mine, known, now)?;
    intake::receive(tx, p, unclear, now)?;
    Ok(round)
}

fn place(cfg: &Config, name: &str, a: &AccountConfig) -> Place {
    let workspace = a.extra.get(WORKSPACE).and_then(|v| v.as_str());
    let workspace = workspace.filter(|w| cfg.workspaces.iter().any(|x| x.name == *w));
    let repos = cfg.workspaces.iter().flat_map(|w| {
        w.projects.iter().filter_map(|p| {
            let repo = github_repo(&p.git.as_ref()?.url)?;
            Some((repo.to_lowercase(), (w.name.clone(), p.name.clone())))
        })
    });
    let key = cfg.connection_of(name).map(|(k, _)| k.as_str());
    Place {
        account: name.into(),
        source: a.source.clone(),
        who: Who {
            actor: format!("connection:{}", key.unwrap_or(name)),
            origin: None,
        },
        name: names::of_account(cfg, name),
        workspace: workspace.unwrap_or(cfg.default_workspace()).into(),
        repos: match a.source.as_str() {
            "github" => repos.collect(),
            _ => HashMap::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tting_task_manager_testkit::TestCtx;

    fn pr(n: i64, review: bool, days_ago: i64) -> Work {
        Work {
            id: format!("acme/app#{n}"),
            title: format!("PR {n}"),
            body: Some(format!("{n} 의 설명")),
            url: Some(format!("https://github.com/acme/app/pull/{n}")),
            status: if review { "todo" } else { "in_review" }.into(),
            source_status: "open".into(),
            review,
            judge: review,
            from: Some("bob".into()),
            updated_at: Some(Utc::now() - chrono::Duration::days(days_ago)),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn assigned_work_is_a_task_at_once_and_a_review_request_waits_for_a_verdict() {
        let t = TestCtx::sqlite("accounts: {g: {source: github, task: true}}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let cfg = t.ctx.config();
        let p = Arc::new(place(&cfg, "g", account_of(&cfg, "g").unwrap()));
        let read = |found: Vec<Work>| {
            let p = p.clone();
            db.write(move |tx| {
                let known = sync::known(tx, &p.account)?;
                take_in(tx, &p, found, &known, Utc::now())
            })
        };
        let found = vec![pr(2, false, 60), pr(3, true, 1), pr(4, true, 60)];
        let round = read(found.clone()).await.unwrap();
        assert_eq!(round.created, 1, "배정된 PR 만 바로 할 일이 된다");
        let (mine, asked, waiting) = db
            .read(|c| {
                Ok((
                    sync::task(c, "github", "acme/app#2")?,
                    sync::task(c, "github", "acme/app#3")?,
                    intake::list(c, "g")?,
                ))
            })
            .await
            .unwrap();
        assert_eq!(mine.unwrap().status.as_deref(), Some("in_review"));
        assert!(asked.is_none(), "리뷰 요청은 판정 전에는 할 일이 아니다");
        let waiting: Vec<(&str, &str)> = waiting
            .iter()
            .map(|s| (s.title.as_str(), s.verdict.as_str()))
            .collect();
        assert_eq!(
            waiting,
            [("PR 3", "pending")],
            "두 달 그대로인 PR 의 리뷰 요청은 받지 않는다"
        );
        assert!(!read(found).await.unwrap().any(), "그대로면 바꾸지 않는다");
    }
}
