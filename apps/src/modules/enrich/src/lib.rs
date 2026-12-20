//! 무도구 일괄 보강 E1~E8.
//!
//! 모델은 무도구 JSON 러너(models.batch, 근거 검증은 judge)로만 부르고, 쓰기는 코드가 한다.
//! memory → app 쓰기는 E4 의 앱 MCP `remember` 하나뿐이다 (앱 서버가 없으면 건너뛴다).

mod env;
mod layers;
pub mod schema;
pub mod stages;

use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Utc};
use serde::Deserialize;
use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::time::local;
use tting_task_manager_mcp::McpClient;
use tting_task_manager_model::LiveModel;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

pub use env::EnrichEnv;
pub use stages::run_stage;
use stages::{ORDER, StageReport};

const APP_MCP_TIMEOUT: Duration = Duration::from_secs(30);

fn live_env(ctx: &Ctx) -> AppResult<EnrichEnv> {
    Ok(EnrichEnv {
        store: ctx.memory_sqlite()?.clone(),
        config: ctx.config(),
        paths: ctx.paths.clone(),
        skills: ctx.skills.get().clone(),
        model: Arc::new(LiveModel),
        lang: ctx.lang(),
        app: Arc::new(McpClient::new(
            &ctx.config().ports.app_url(),
            APP_MCP_TIMEOUT,
        )),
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
        ctx.events.changed("memory");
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

/// 설정 `loops.enrich` 간격(기본 60분)마다 보강한다. `weekdays_only`(기본 켬)면 앱 시간대의 주말은 쉰다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let c = ctx.clone();
    tting_task_manager_runtime::every_setting(c, "enrich", move || {
        let ctx = ctx.clone();
        async move {
            ctx.memory_sqlite()?;
            let weekend = local(Utc::now()).weekday().number_from_monday() > 5;
            if ctx.config().loop_plan("enrich").weekdays_only && weekend {
                return Ok(());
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
