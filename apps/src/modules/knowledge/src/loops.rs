//! 주기 루프 — 1분 tick · 30분 계층 정리 · 6시간 메타 백업.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use chrono::{Datelike, NaiveDate, Utc, Weekday};
use tting_os_base::AppResult;
use tting_os_base::hash::sha256_hex;
use tting_os_runtime::Ctx;
use tting_os_vault::okf::{bundle_md_files, vault_bundles};

use crate::{facts, feedback, kg, memory, service};

/// 1분 tick 한 번에 사실을 뽑는 출력 수.
const EXTRACT_OUTPUTS_PER_TICK: i64 = 3;
/// 1분 tick 한 번에 판정 모델로 넘기는 후보 수.
const JUDGE_PER_TICK: i64 = 5;

/// vault 번들 파일 지문 (경로·크기·수정 시각). 바뀌었을 때만 kg sync 를 돈다.
fn vault_fingerprint(ctx: &Ctx) -> String {
    let cfg = ctx.config();
    let root = ctx.paths.vault_root();
    let mut parts = Vec::new();
    for v in cfg.vaults.keys() {
        let vdir = root.join(v);
        let mut bundles = vault_bundles(&vdir);
        // episodic 생성 문서는 번들 목록에 없어도 kg 로 들어간다
        if !bundles.iter().any(|b| b == "episodic") {
            bundles.push("episodic".into());
        }
        for b in &bundles {
            for rel in bundle_md_files(&vdir, b) {
                if let Some(p) = file_stamp(&vdir.join(&rel)) {
                    parts.push(format!("{v}/{rel}:{p}"));
                }
            }
        }
    }
    parts.sort();
    sha256_hex(parts.join("\n"))
}

fn file_stamp(path: &Path) -> Option<String> {
    let md = std::fs::metadata(path).ok()?;
    let mt = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    Some(format!("{}:{mt}", md.len()))
}

async fn tick(ctx: &Ctx, last_fp: &Mutex<Option<String>>) -> AppResult<()> {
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
        if let (Some(kg), Ok(sys)) = (idx.as_deref(), service::conflict_system(ctx))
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
        memory::gc(app).await?;
    }
    if let Some(kg) = &idx {
        let fp = vault_fingerprint(ctx);
        let changed = last_fp.lock().expect("fingerprint lock").as_deref() != Some(fp.as_str());
        // 색인을 다시 만들어 바꿔 끼우면 새 graph.sqlite 에는 kg 가 없다 (sync_state 도 비어 있다).
        if changed || kg::last_commit(&kg.graph)?.is_none() {
            service::run_kg_sync(ctx, true, false).await?;
            *last_fp.lock().expect("fingerprint lock") = Some(fp);
        }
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
    let today = tting_os_base::time::today_kst();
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
    let fp = Arc::new(Mutex::new(None));
    let busy = Arc::new(tokio::sync::Mutex::new(()));
    let c = ctx.clone();
    tting_os_runtime::every_setting(ctx.clone(), "knowledge", move || {
        let (c, fp, busy) = (c.clone(), fp.clone(), busy.clone());
        async move {
            let Ok(_g) = busy.try_lock() else {
                return Ok(());
            };
            tick(&c, &fp).await
        }
    });
    let c = ctx.clone();
    let day = Arc::new(Mutex::new(None));
    tting_os_runtime::every_setting(ctx.clone(), "knowledge_layers", move || {
        let (c, day) = (c.clone(), day.clone());
        async move { layers_tick(&c, &day).await }
    });
    tting_os_runtime::every(
        "knowledge.meta_backup",
        Duration::from_secs(6 * 3600),
        move || {
            let c = ctx.clone();
            async move {
                if service::index(&c).is_err() {
                    return Ok(());
                }
                service::export_meta(&c).await.map(|_| ())
            }
        },
    );
}
