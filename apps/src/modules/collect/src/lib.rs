//! 소스 수집기. 수집은 모델 없이 결정론적 코드로만 한다.
//!
//! 바깥 경계(HTTP · `gh` · 토큰)는 [`env`] 의 트레이트 뒤에 있다. 토큰이 없으면 그 계정은
//! `skipped` 로 깔끔히 건너뛰고 sync_state 에 이유를 남긴다.

pub mod caldav;
pub mod common;
pub mod env;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod github;
pub mod google;
pub mod handoff;
pub mod linear;
pub mod mcp;
pub mod notion;
pub mod slack;

use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;
use tting_os_store::ops;

pub use env::{Account, CollectEnv, Report};

#[async_trait]
pub trait Collector: Send + Sync {
    fn source(&self) -> &'static str;
    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()>;
}

pub(crate) fn missing_token_note(account: &str) -> String {
    format!("no token: OS keychain `accounts/{account}/oauth` or `accounts/{account}/token`")
}

/// 소스 이름 → 수집기. `gmail` · `google_calendar` 별칭도 받는다.
pub fn collector_for(source: &str) -> Option<Box<dyn Collector>> {
    Some(match source {
        "slack" => Box::new(slack::Slack),
        "github" => Box::new(github::GitHub),
        "linear" => Box::new(linear::Linear),
        "notion" => Box::new(notion::Notion),
        "calendar" | "google_calendar" | "gcal" => Box::new(google::Calendar),
        "mail" | "gmail" => Box::new(google::Gmail),
        "caldav" => Box::new(caldav::CalDav),
        _ => return None,
    })
}

/// 계정 하나 수집. collect_runs · sync_state 를 남긴다.
pub async fn collect_account(env: &CollectEnv, acc: &Account) -> AppResult<Report> {
    let mut rep = Report::new(acc);
    let Some(c) = collector_for(&acc.source) else {
        rep.status = "skipped".into();
        rep.note = Some(format!("모르는 소스: {}", acc.source));
        return Ok(rep);
    };
    let sub =
        ops::ensure_subscription(&env.pool, &acc.name, c.source(), "account", &acc.name, None)
            .await?;
    let run = ops::start_collect_run(&env.pool, &sub.id).await?;
    let res = c.collect(env, acc, &mut rep).await;
    if let Err(e) = &res {
        // 토큰·로그인이 없으면 건너뜀, 나머지는 오류.
        rep.status = if matches!(
            e,
            AppError::Unavailable(_) | AppError::Forbidden(_) | AppError::NotFound(_)
        ) && is_auth_missing(e)
        {
            "skipped".into()
        } else {
            "error".into()
        };
        rep.note = Some(tting_os_scrub::scrubbed_line(&e.to_string(), 300));
    }
    if acc.source == "slack" || acc.source == "github" {
        rep.add(
            "link_refs_resolved",
            common::resolve_pending_link_refs(&env.pool)
                .await
                .unwrap_or(0) as i64,
        );
    }
    let counts = serde_json::to_value(&rep.counts)?;
    ops::finish_collect_run(&env.pool, run, &rep.status, &counts, rep.note.as_deref()).await?;
    ops::set_sync(&env.pool, &sub.id, None, &rep.status, rep.note.as_deref()).await?;
    Ok(rep)
}

fn is_auth_missing(e: &AppError) -> bool {
    let s = e.to_string();
    matches!(e, AppError::Forbidden(_))
        || e.key()
            .is_some_and(tting_os_accounts::client::is_account_key)
        || s.contains("no token")
        || s.contains("토큰")
        || s.contains("token_file")
}

/// 설정의 모든 계정 (소스 필터).
pub async fn collect_all(env: &CollectEnv, source: Option<&str>) -> AppResult<Vec<Report>> {
    tting_os_store::items::seed_roster(&env.pool, &env.config.people).await?;
    let mut out = Vec::new();
    for (name, a) in &env.config.accounts {
        let acc = Account::from_config(name, a);
        let want = source.is_none_or(|s| {
            s == acc.source
                || collector_for(s).map(|c| c.source())
                    == collector_for(&acc.source).map(|c| c.source())
        });
        if !want {
            continue;
        }
        out.push(collect_account(env, &acc).await?);
    }
    Ok(out)
}

fn live_env(ctx: &Ctx) -> AppResult<CollectEnv> {
    Ok(CollectEnv {
        pool: ctx.memory()?.clone(),
        config: ctx.config(),
        http: Arc::new(env::LiveHttp::default()),
        secrets: Arc::new(env::LiveSecrets {
            store: ctx.secrets.clone(),
        }),
        tokens: Arc::new(tting_os_accounts::client::AppServerTokens::new(
            ctx.secrets.clone(),
            &app_base(ctx),
        )),
    })
}

fn app_base(ctx: &Ctx) -> String {
    let port = tting_os_base::ports::env_port("TTING_OS_APP_PORT", ctx.config().ports.app);
    format!("http://{}:{port}", tting_os_base::ports::HOST)
}

/// 한 번에 한 회차만.
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run_once(ctx: &Ctx, source: Option<&str>) -> AppResult<Vec<Report>> {
    let _g = RUNNING.lock().await;
    // 계정 연결·삭제는 앱 서버가 config.yml 에만 쓴다. 회차마다 다시 읽어 바로 반영한다.
    if let Err(e) = ctx.reload_config() {
        tracing::warn!(error = %e, "config.yml 다시 읽기 실패, 이전 설정으로 수집");
    }
    let env = live_env(ctx)?;
    let reps = collect_all(&env, source).await?;
    // 🤖 맡기기를 앱으로 넘긴다. 앱이 꺼져 있으면 다음 회차에.
    if source.is_none_or(|s| s == "slack") {
        match handoff::push_pending(&env.pool, &handoff::LiveAppTools::default()).await {
            Ok(n) if n > 0 => tracing::info!(n, "slack 맡기기 넘김"),
            Err(e) => tracing::warn!(error = %e, "slack 맡기기 넘기기 실패"),
            _ => {}
        }
    }
    let n: i64 = reps
        .iter()
        .map(|r| {
            r.counts.get("inserted").copied().unwrap_or(0)
                + r.counts.get("changed").copied().unwrap_or(0)
        })
        .sum();
    if n > 0 {
        ctx.events
            .emit("changed", json!({"scope": "memory", "count": n}));
    }
    Ok(reps)
}

#[derive(Deserialize)]
struct CollectNowArgs {
    source: Option<String>,
}

/// `memory.collect_now { source? }` → `{ items: Report[] }`.
/// 수집은 따로 띄운 작업에서 돈다: 부른 쪽이 먼저 끊어도(앱 서버는 5초만 기다린다) 끝까지 모은다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "memory.collect_now",
        |c: Arc<Ctx>, a: CollectNowArgs| async move {
            let reps = tokio::spawn(async move { run_once(&c, a.source.as_deref()).await })
                .await
                .map_err(AppError::internal)??;
            Ok(json!({"items": reps}))
        },
    );
    r
}

/// 설정 `loops.collect` 간격(기본 10분)마다 수집한다. DB 가 없으면 조용히 쉰다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    if std::env::var("TTING_OS_NO_LOOPS").is_ok() {
        return;
    }
    let c = ctx.clone();
    tting_os_runtime::every_setting(c, "collect", move || {
        let ctx = ctx.clone();
        async move {
            ctx.memory()?;
            let reps = run_once(&ctx, None).await?;
            for r in reps.iter().filter(|r| r.status == "error") {
                tracing::warn!(account = %r.account, note = ?r.note, "collect error");
            }
            Ok::<(), AppError>(())
        }
    });
}
