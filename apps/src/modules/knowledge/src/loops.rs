//! 주기 루프 — 15초 vault 적재 · 1분 tick · 30분 계층 정리 · 6시간 메타 백업.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Datelike, NaiveDate, Utc, Weekday};
use tting_task_manager_base::AppResult;
use tting_task_manager_runtime::Ctx;

use crate::{facts, feedback, memory, service};

/// 1분 tick 한 번에 사실을 뽑는 출력 수.
const EXTRACT_OUTPUTS_PER_TICK: i64 = 3;
/// 1분 tick 한 번에 판정 모델로 넘기는 후보 수.
const JUDGE_PER_TICK: i64 = 5;
/// 1분 tick 한 번에 업무 소식인지 가르는 후보 수 (모델 한 번에 묶어 묻는다).
const RELEVANCE_PER_TICK: i64 = 20;
/// 1분 tick 한 번에 저장하는 후보 수.
const SAVE_PER_TICK: i64 = 20;
const VAULT_LOAD_EVERY: Duration = Duration::from_secs(15);
/// 앱 안의 임베딩 모델: 없으면 받기를 (다시) 시작하고, 다 받았으면 빠진 벡터를 한 번 채운다.
const EMBED_MODEL_EVERY: Duration = Duration::from_secs(30);

async fn tick(ctx: &Ctx) -> AppResult<()> {
    let tb = service::tbox(ctx)?;
    let idx = service::index(ctx).ok();
    if let Ok(app) = ctx.app_sqlite() {
        let j = service::judge(ctx);
        match service::extract_system(ctx, &tb) {
            Ok(sys) => {
                if let Err(e) = facts::extract_output_facts(
                    app,
                    idx.as_deref(),
                    &ctx.config(),
                    &tb,
                    &j,
                    &sys,
                    EXTRACT_OUTPUTS_PER_TICK,
                    Utc::now(),
                )
                .await
                {
                    tracing::debug!(error = %e, "output fact extraction skipped");
                }
            }
            Err(e) => tracing::warn!(error = %e, "extract prompt missing"),
        }
        match service::relevance_system(ctx) {
            Ok(sys) => {
                if let Err(e) = memory::sort_relevance(
                    app,
                    &ctx.paths.runtime_dir(),
                    &j,
                    &sys,
                    RELEVANCE_PER_TICK,
                )
                .await
                {
                    tracing::debug!(error = %e, "relevance sorting skipped");
                }
            }
            Err(e) => tracing::warn!(error = %e, "relevance prompt missing"),
        }
        if let Some(kg) = idx.as_deref() {
            if let Ok(sys) = service::conflict_system(ctx)
                && let Err(e) = memory::judge_pending(
                    app,
                    kg,
                    &ctx.paths.vault_root(),
                    &ctx.paths.runtime_dir(),
                    &j,
                    &sys,
                    JUDGE_PER_TICK,
                )
                .await
            {
                tracing::debug!(error = %e, "stage-2 judging skipped");
            }
            memory::close_orphan_conflicts(app, kg).await?;
            if let Err(e) = service::save_ready(ctx, SAVE_PER_TICK).await {
                tracing::warn!(error = %e, "saving knowledge skipped");
            }
        }
        memory::gc(app).await?;
    }
    Ok(())
}

/// 30분마다 app 상태 거울, 하루 한 번 롤업·커뮤니티, 월요일에 진화 제안.
async fn layers_tick(ctx: &Ctx, day: &Mutex<Option<NaiveDate>>) -> AppResult<()> {
    if ctx.app_sqlite().is_ok()
        && let Err(e) = service::mirror(ctx).await
    {
        tracing::debug!(error = %e, "mirror skipped");
    }
    let today = tting_task_manager_base::time::today_kst();
    if *day.lock().expect("day lock") == Some(today) || service::index(ctx).is_err() {
        return Ok(());
    }
    *day.lock().expect("day lock") = Some(today);
    if let Err(e) = service::rollup(ctx).await {
        tracing::warn!(error = %e, "rollup failed");
    }
    if let Err(e) = service::communities(ctx, &service::judge(ctx)).await {
        tracing::warn!(error = %e, "community summary failed");
    }
    let pdir = feedback::proposals_dir(&ctx.paths.home);
    if today.weekday() == Weekday::Mon && !pdir.join(format!("{today}.md")).exists() {
        service::feedback(ctx).await?;
    }
    Ok(())
}

pub fn spawn(ctx: Arc<Ctx>) {
    // 모델 호출이 없는 vault 적재는 knowledge 설정과 따로 짧게 돈다. 색인을 바꿔 끼운 직후에도 곧 채운다.
    let c = ctx.clone();
    tting_task_manager_runtime::every("knowledge.vault_load", VAULT_LOAD_EVERY, move || {
        let c = c.clone();
        async move { service::load_vault(&c).await.map(drop) }
    });
    let c = ctx.clone();
    tting_task_manager_runtime::every_setting(ctx.clone(), "knowledge", move || {
        let c = c.clone();
        async move { tick(&c).await }
    });
    let c = ctx.clone();
    tting_task_manager_runtime::every("knowledge.embed_model", EMBED_MODEL_EVERY, move || {
        let c = c.clone();
        async move { service::prepare_local_embeddings(&c).await }
    });
    let c = ctx.clone();
    let day = Arc::new(Mutex::new(None));
    tting_task_manager_runtime::every_setting(ctx.clone(), "knowledge_layers", move || {
        let (c, day) = (c.clone(), day.clone());
        async move { layers_tick(&c, &day).await }
    });
    tting_task_manager_runtime::every(
        "knowledge.meta_backup",
        Duration::from_secs(6 * 3600),
        move || {
            let c = ctx.clone();
            async move {
                if service::index(&c).is_err() {
                    return Ok(());
                }
                service::export_meta(&c).await
            }
        },
    );
}
