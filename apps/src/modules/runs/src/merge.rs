//! `app.merge`. 한 트랜잭션에서 runs 쪽 표(Run·예약·인계·트리거·시안 코멘트)와 `watches.task_id`(허용된 예외)를
//! keep 으로 옮기고 app 의 `merge_items` 로 본문·레퍼런스·묘비를 처리한다.
//! 합쳐진 할 일의 대화는 도구 없는 모델로 요약해 `finish_merge` 로 남긴다 → keep 의 Task Chat 다음 턴에 한 번 주입.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::{AppError, AppResult, refs::to_ref};
use tting_task_manager_db::rusqlite::{Transaction, params};
use tting_task_manager_db::{Ms, Store, all, exec};
use tting_task_manager_runtime::Ctx;

const SUMMARY_INPUT_CHARS: usize = 40_000;

fn move_rows(tx: &Transaction<'_>, keep: &str, merged: &str, title: &str) -> AppResult<()> {
    let moved: Vec<String> = all(
        tx,
        "UPDATE runs SET task_id = ?1, merged_from = ?3, updated_at = ?4 WHERE task_id = ?2 RETURNING id",
        params![keep, merged, title, Ms::now()],
        |r| r.get(0),
    )?;
    for id in &moved {
        crate::model::touched(tx, id)?;
    }
    let stmts = [
        // 같은 파일이 두 할 일에 다 있으면 keep 의 결과물 하나로 모은다
        "UPDATE preview_comments SET preview_id = (SELECT k.id FROM previews k JOIN previews m ON m.path = k.path WHERE k.task_id = ?1 AND m.id = preview_comments.preview_id)
           WHERE preview_id IN (SELECT m.id FROM previews m WHERE m.task_id = ?2 AND EXISTS (SELECT 1 FROM previews k WHERE k.task_id = ?1 AND k.path = m.path))",
        "DELETE FROM previews WHERE task_id = ?2 AND path IN (SELECT path FROM previews WHERE task_id = ?1)",
        "UPDATE previews SET task_id = ?1 WHERE task_id = ?2",
        "UPDATE preview_comments SET task_id = ?1,
           n = n + (SELECT COALESCE(max(n),0) FROM preview_comments WHERE task_id = ?1) WHERE task_id = ?2",
        "UPDATE slack_handoffs SET task_id = ?1 WHERE task_id = ?2",
        "DELETE FROM run_triggers WHERE task_id = ?2 AND EXISTS (SELECT 1 FROM run_triggers WHERE task_id = ?1)",
        "UPDATE run_triggers SET task_id = ?1 WHERE task_id = ?2",
        "UPDATE run_schedules SET task_id = ?1 WHERE task_id = ?2",
        // keep 의 감시가 없거나 지운 상태면 합쳐지는 쪽 감시를 넘긴다
        "DELETE FROM watches WHERE task_id = ?1 AND state = 'delete' AND EXISTS (SELECT 1 FROM watches WHERE task_id = ?2)",
        "UPDATE watches SET task_id = ?1 WHERE task_id = ?2 AND NOT EXISTS (SELECT 1 FROM watches WHERE task_id = ?1)",
    ];
    for q in stmts {
        exec(tx, q, [keep, merged])?;
    }
    Ok(())
}

async fn chat_text(ctx: &Arc<Ctx>, task_id: &str) -> AppResult<String> {
    let pool = ctx.app_sqlite()?;
    let rooms = tting_task_manager_chat::store::list(
        pool,
        &tting_task_manager_chat::store::RoomFilter {
            task: Some(task_id.into()),
            ..Default::default()
        },
    )
    .await?;
    let mut out = Vec::new();
    for r in rooms.iter().filter(|r| r.turns > 0) {
        out.push(
            tting_task_manager_chat::store::transcript_text(pool, &r.id, SUMMARY_INPUT_CHARS)
                .await?,
        );
    }
    Ok(out.join("\n\n===\n\n"))
}

async fn summarise(ctx: Arc<Ctx>, merged_id: String, title: String, text: String) {
    let pool = match ctx.app_sqlite() {
        Ok(p) => p.clone(),
        Err(e) => {
            tracing::warn!(merged = %merged_id, error = %e, "merge summary skipped: no app db");
            return;
        }
    };
    if text.trim().is_empty() {
        finish(&pool, &merged_id, None, None).await;
        return;
    }
    let rendered = ctx.skills.get().render(
        "app-sessions/task-chat-room-rules",
        "merge-summary-system",
        &tting_task_manager_skills::slots! {"title" => title.as_str()},
    );
    let system = match rendered {
        Ok(s) => s,
        Err(e) => {
            finish(&pool, &merged_id, None, Some(&e.to_string())).await;
            return;
        }
    };
    let model = ctx.config().models.judge.clone();
    let lang = ctx.lang();
    let r = tting_task_manager_model::run_json(tting_task_manager_model::ModelCall {
        model: &model,
        system: &system,
        input: &tting_task_manager_scrub::scrub(&text),
        schema: &crate::schema::MERGE_SUMMARY,
        timeout: Duration::from_secs(180),
        language: &lang,
    })
    .await;
    match r {
        Ok(o) => {
            let s = o
                .value
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            finish(&pool, &merged_id, Some(&s), None).await
        }
        Err(e) => finish(&pool, &merged_id, None, Some(&e.to_string())).await,
    };
    ctx.events.changed("tasks");
}

async fn finish(pool: &Store, merged_id: &str, summary: Option<&str>, error: Option<&str>) {
    if let Err(e) =
        tting_task_manager_app::merges::finish_merge(pool, merged_id, summary, error).await
    {
        tracing::warn!(merged = %merged_id, error = %e, "record merge summary failed");
    }
}

pub(crate) async fn merge(
    ctx: &Arc<Ctx>,
    keep_ref: &str,
    merge_refs: &[String],
) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let keep = tasks::resolve(pool, keep_ref).await?;
    if merge_refs.is_empty() {
        return Err(AppError::invalid("nothing to merge"));
    }
    let mut merged = Vec::new();
    for r in merge_refs {
        let m = tasks::resolve(pool, r).await?;
        if m.id == keep.id {
            continue;
        }
        let title = m.title.clone().unwrap_or_default();
        let text = chat_text(ctx, &m.id).await?;
        let (keep_id, t) = (keep.id.clone(), title.clone());
        let mm = m.clone();
        pool.write(move |tx| {
            // 앞 회차가 keep 본문을 바꿨을 수 있다
            let keep_now = tasks::get_in(tx, &keep_id)?;
            move_rows(tx, &keep_id, &mm.id, &t)?;
            tting_task_manager_app::merges::merge_items(tx, &keep_now, &mm)
        })
        .await?;
        tokio::spawn(summarise(ctx.clone(), m.id.clone(), title, text));
        merged.push(to_ref(&m.id));
    }
    ctx.events.changed("tasks");
    Ok(json!({"keep": keep.r#ref(), "merged": merged}))
}
