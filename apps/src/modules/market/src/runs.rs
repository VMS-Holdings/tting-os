//! 클라우드 실행: tting 이 돌리고, 결과는 `~/.tting/market/runs/<id>/` 에 Artifact 로 남긴다.

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_tting::paths;
use tting_task_manager_tting::port::{CloudRun, CloudRunRequest, RunStart};

use crate::db::{self, Run};
use crate::{Market, run_kind};

pub async fn start(
    m: &Market,
    sku_id: &str,
    workflow_id: Option<String>,
    confirm: bool,
) -> AppResult<Value> {
    if !m.ctx.config().tting.cloud_runs {
        return Err(AppError::forbidden("cloud runs are off")
            .with_key("server.error.market_cloud_runs_off", Default::default()));
    }
    if !confirm {
        return Err(AppError::invalid("cloud run needs approval")
            .with_key("server.error.market_run_needs_confirm", Default::default()));
    }
    let db = m.ctx.app_sqlite()?;
    if !tting_task_manager_tting::signed_in(&m.ctx).await {
        return Err(tting_task_manager_tting::signed_out());
    }
    let (d, _, _) = m.detail(sku_id).await?;
    let Some(workflow_name) = d.workflow_name.clone().filter(|_| d.cloud_runnable()) else {
        return Err(AppError::invalid(format!("{sku_id} cannot run in tting"))
            .with_key("server.error.market_not_runnable", Default::default()));
    };
    let req = CloudRunRequest {
        sku_id: d.sku_id.clone(),
        workflow_name,
        workflow_id,
    };
    let cr = match m.tting().run(&req).await? {
        RunStart::Started(cr) => cr,
        RunStart::Choose(choices) => return Ok(json!({"kind": "choose", "choices": choices})),
        RunStart::NotOwned => {
            return Ok(json!({"kind": "not_owned", "web_url": paths::web_listing(&d.sku_id)}));
        }
    };
    let row = Run {
        id: tting_task_manager_base::ids::new_id(),
        sku_id: d.sku_id.clone(),
        name: d.name.clone(),
        tting_run_id: cr.run_id.clone(),
        tting_workflow_id: cr.workflow_id.clone(),
        kind: run_kind(&d).into(),
        state: cr.state.as_str().into(),
        points: None,
        error: None,
        artifact_refs: json!([]),
        started_at: None,
        finished_at: None,
        created_at: chrono::Utc::now(),
    };
    db::insert_run(db, &row).await?;
    emit(m, &row.id, &row.sku_id, &row.state);
    if cr.state.done() {
        settle(m, &row, &cr).await?;
    }
    Ok(json!({"kind": "started", "run": row}))
}

/// 도는 중인 실행을 한 번씩 물어 끝난 것을 정리한다. 정리한 수를 돌려준다.
pub async fn poll_once(m: &Market) -> AppResult<usize> {
    let Ok(db) = m.ctx.app_sqlite() else {
        return Ok(0);
    };
    let live = db::runs(db, true, 50).await?;
    if live.is_empty() {
        return Ok(0);
    }
    let t = m.tting();
    let mut settled = 0;
    for row in live {
        let cr = match t
            .run_status(&row.tting_workflow_id, &row.tting_run_id)
            .await
        {
            Ok(cr) => cr,
            Err(e) => {
                tracing::debug!(error = %e, run = %row.id, "market run status");
                continue;
            }
        };
        if cr.state.done() {
            settle(m, &row, &cr).await?;
            settled += 1;
        } else if cr.state.as_str() != row.state {
            db::update_run(db, &row.id, cr.state.as_str(), cr.points, None, None).await?;
            emit(m, &row.id, &row.sku_id, cr.state.as_str());
        }
    }
    Ok(settled)
}

async fn settle(m: &Market, row: &Run, cr: &CloudRun) -> AppResult<()> {
    let refs = save_artifact(m, row, cr)?;
    let error = cr
        .error
        .as_deref()
        .map(|e| tting_task_manager_scrub::scrubbed_line(e, 300));
    db::update_run(
        m.ctx.app_sqlite()?,
        &row.id,
        cr.state.as_str(),
        cr.points,
        error.as_deref(),
        Some(&json!(refs)),
    )
    .await?;
    emit(m, &row.id, &row.sku_id, cr.state.as_str());
    if cr.state == tting_task_manager_tting::port::RunState::Succeeded {
        m.notice(
            NoticeLevel::Info,
            "server.notice.market_run_done",
            json!({"name": row.name}),
        );
    } else {
        m.notice(
            NoticeLevel::Error,
            "server.notice.market_run_failed",
            json!({"name": row.name, "reason": error.unwrap_or_else(|| cr.state.as_str().into())}),
        );
    }
    Ok(())
}

/// `result.md`(글) 또는 `result.json`(구조) + `run.json`. 경로는 `~/.tting` 기준 상대 경로.
fn save_artifact(m: &Market, row: &Run, cr: &CloudRun) -> AppResult<Vec<String>> {
    let rel = format!("market/runs/{}", row.id);
    let dir = m.ctx.paths.home.join(&rel);
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let mut refs = Vec::new();
    let mut write = |name: &str, body: String| -> AppResult<()> {
        std::fs::write(dir.join(name), body).map_err(AppError::internal)?;
        refs.push(format!("{rel}/{name}"));
        Ok(())
    };
    match &cr.result {
        Some(Value::String(s)) => write("result.md", tting_task_manager_scrub::scrub(s))?,
        Some(v) => write(
            "result.json",
            tting_task_manager_scrub::scrub(&serde_json::to_string_pretty(v)?),
        )?,
        None => {}
    }
    let meta = json!({
        "sku_id": row.sku_id,
        "name": row.name,
        "kind": row.kind,
        "tting_run_id": row.tting_run_id,
        "tting_workflow_id": row.tting_workflow_id,
        "state": cr.state.as_str(),
        "points": cr.points,
        "error": cr.error.as_deref().map(tting_task_manager_scrub::scrub),
        "tting_artifacts": cr.artifacts,
        "finished_at": chrono::Utc::now(),
    });
    write("run.json", serde_json::to_string_pretty(&meta)?)?;
    Ok(refs)
}

fn emit(m: &Market, run: &str, sku_id: &str, state: &str) {
    m.ctx.events.emit(
        "market_run",
        json!({"run": run, "sku_id": sku_id, "state": state}),
    );
    m.ctx.events.changed("market");
}
