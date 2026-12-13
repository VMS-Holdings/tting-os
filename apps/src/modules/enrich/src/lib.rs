//! 무도구 일괄 보강 E1~E8.
//!
//! 모델은 `tting_os_model::run_json` (models.batch, 근거 검증은 judge) 로만 부르고, 쓰기는 코드가 한다.
//! memory → app 쓰기는 E4 의 앱 MCP `remember` 하나뿐이다 (앱 서버가 없으면 건너뛴다).

pub mod env;
pub mod layers;
pub mod stages;

use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Timelike};
use serde::Deserialize;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

pub use env::{AppMcp, EnrichEnv, ModelRunner};
pub use stages::run_stage;
use stages::{ORDER, StageReport};

fn live_env(ctx: &Ctx) -> AppResult<EnrichEnv> {
    Ok(EnrichEnv {
        pool: ctx.memory()?.clone(),
        config: ctx.config(),
        paths: ctx.paths.clone(),
        skills: ctx.skills.get().clone(),
        model: Arc::new(env::LiveModel {
            timeout: Duration::from_secs(300),
        }),
        app: Arc::new(env::LiveAppMcp::default()),
    })
}

/// 단계 하나 또는 전부 (`None` · `all`).
async fn run(env: &EnrichEnv, stage: Option<&str>) -> AppResult<Vec<StageReport>> {
    let list: Vec<&str> = match stage {
        None | Some("all") => ORDER.to_vec(),
        Some(s) => vec![s],
    };
    let mut out = Vec::new();
    for s in list {
        out.push(run_stage(env, s).await?);
    }
    Ok(out)
}

static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run_once(ctx: &Ctx, stage: Option<&str>) -> AppResult<Vec<StageReport>> {
    let _g = RUNNING.lock().await;
    let env = live_env(ctx)?;
    let reps = run(&env, stage).await?;
    if reps.iter().any(|r| !r.counts.is_empty()) {
        ctx.events.emit("changed", json!({"scope": "memory"}));
    }
    Ok(reps)
}

#[derive(Deserialize)]
struct EnrichNowArgs {
    stage: Option<String>,
}

/// `memory.enrich_now { stage? }` → `{ items: StageReport[] }`.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "memory.enrich_now",
        |c, a: EnrichNowArgs| async move {
            Ok(json!({"items": run_once(&c, a.stage.as_deref()).await?}))
        },
    );
    r
}

/// 하루를 :30 부터 `every` 분 칸으로 나눈 번호. 00:00~00:29 는 전날 마지막 칸이라 돌지 않는다.
fn slot_of(minute_of_day: u32, every: u32) -> Option<u32> {
    minute_of_day
        .checked_sub(ENRICH_OFFSET_MINUTES)
        .map(|m| m / every.max(1))
}

const ENRICH_OFFSET_MINUTES: u32 = 30;

/// 설정 `loops.enrich` 간격(기본 60분)마다, :30 을 기준으로 나눈 칸마다 한 번 보강한다 (기본 평일만, KST).
/// 5분마다 깨어 확인한다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    if std::env::var("TTING_OS_NO_LOOPS").is_ok() {
        return;
    }
    let last = Arc::new(std::sync::Mutex::new(None::<(chrono::NaiveDate, u32)>));
    tting_os_runtime::every("enrich", Duration::from_secs(300), move || {
        let ctx = ctx.clone();
        let last = last.clone();
        async move {
            ctx.memory()?;
            let plan = ctx.config().loop_plan("enrich");
            let now = chrono::Utc::now() + chrono::Duration::hours(9);
            let Some(slot) = slot_of(now.hour() * 60 + now.minute(), plan.every_minutes) else {
                return Ok(());
            };
            if !plan.enabled || (plan.weekdays_only && now.weekday().number_from_monday() > 5) {
                return Ok(());
            }
            let key = (now.date_naive(), slot);
            {
                let mut l = last.lock().map_err(AppError::internal)?;
                if *l == Some(key) {
                    return Ok(());
                }
                *l = Some(key);
            }
            for r in run_once(&ctx, None).await? {
                if r.status == "error" {
                    tracing::warn!(stage = %r.stage, note = ?r.note, "enrich error");
                }
            }
            Ok(())
        }
    });
}
