//! 할 일 병합의 app 표 부분. Run 이동과 RPC `app.merge` 는 runs 크레이트가 한다.
//! runs 가 같은 트랜잭션에서 Run 을 keep 으로 옮긴 뒤 [`merge_items`] → 요약이 끝나면 [`finish_merge`].

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Transaction, params};
use tting_task_manager_db::{Ms, Store, exec, scalar};

use crate::tasks::{self, Item};

/// 본문·레퍼런스를 keep 으로 모으고, 병합 기록을 남기고, 합쳐진 할 일을 지운다.
pub fn merge_items(tx: &Transaction<'_>, keep: &Item, merged: &Item) -> AppResult<()> {
    let (keep_id, merged_id) = (keep.id.as_str(), merged.id.as_str());
    if keep_id == merged_id {
        return Err(AppError::invalid("cannot merge a task into itself"));
    }
    let left: i64 = scalar(
        tx,
        "SELECT count(*) FROM runs WHERE task_id = ?1",
        [merged_id],
    )?;
    if left > 0 {
        return Err(AppError::conflict(format!(
            "task {} still has {left} runs (move them first)",
            merged.r#ref()
        )));
    }
    let now = Ms::now();
    let title = merged.title.clone().unwrap_or_default();
    if let Some(b) = merged.body.as_deref().filter(|b| !b.trim().is_empty()) {
        let joined = match keep.body.as_deref().filter(|k| !k.trim().is_empty()) {
            Some(k) => format!("{k}\n\n---\n합쳐짐: {title} ({})\n{b}", merged.r#ref()),
            None => b.to_string(),
        };
        exec(
            tx,
            "UPDATE items SET body = ?2 WHERE id = ?1",
            params![keep_id, joined],
        )?;
    }
    exec(
        tx,
        "INSERT INTO external_ref (item_id, rel, ref, url, title, created_at)
         SELECT ?1, rel, ref, url, title, created_at FROM external_ref WHERE item_id = ?2
         ON CONFLICT DO NOTHING",
        [keep_id, merged_id],
    )?;
    if tasks::is_external(&merged.source) {
        exec(
            tx,
            "INSERT INTO task_tombstones (source, source_id, reason) VALUES (?1,?2,'merged') ON CONFLICT DO NOTHING",
            [&merged.source, &merged.source_id],
        )?;
    }
    tasks::bury_linked(tx, merged_id, "merged")?;
    let turns: i64 = scalar(
        tx,
        "SELECT COALESCE(sum(turns), 0) FROM chat_sessions WHERE task_id = ?1",
        [merged_id],
    )?;
    let runs: i64 = scalar(
        tx,
        "SELECT count(*) FROM runs WHERE task_id = ?1 AND merged_from = ?2 AND deleted_at IS NULL",
        [keep_id, &title],
    )?;
    exec(
        tx,
        "INSERT INTO task_merges (merged_id, keep_id, title, chat_turns, runs, state, merged_at)
         VALUES (?1,?2,?3,?4,?5,'summarizing',?6)
         ON CONFLICT (merged_id) DO UPDATE SET keep_id = excluded.keep_id, title = excluded.title,
           chat_turns = excluded.chat_turns, runs = excluded.runs, state = 'summarizing', merged_at = excluded.merged_at",
        params![merged_id, keep_id, title, turns, runs, now],
    )?;
    exec(
        tx,
        "UPDATE files SET task_id = ?1 WHERE task_id = ?2 OR session_id IN (SELECT id FROM chat_sessions WHERE task_id = ?2)",
        [keep_id, merged_id],
    )?;
    exec(tx, "DELETE FROM items WHERE id = ?1", [merged_id])?;
    tasks::removed(tx, merged_id)?;
    exec(
        tx,
        "UPDATE items SET updated_at = ?2 WHERE id = ?1",
        params![keep_id, now],
    )?;
    tasks::touched(tx, keep_id)
}

/// 대화 요약이 끝났을 때 (`state='done'`). 실패면 `error` 만 남기고 다시 시도할 수 있게 둔다.
pub async fn finish_merge(
    db: &Store,
    merged_id: &str,
    summary: Option<&str>,
    error: Option<&str>,
) -> AppResult<()> {
    let (merged_id, summary, error) = (
        merged_id.to_owned(),
        summary.map(tting_task_manager_scrub::scrub),
        error.map(str::to_owned),
    );
    db.write(move |tx| {
        let n = exec(
            tx,
            "UPDATE task_merges SET
               state = CASE WHEN ?3 IS NULL THEN 'done' ELSE state END,
               summary = COALESCE(?2, summary), error = ?3
             WHERE merged_id = ?1",
            params![merged_id, summary, error],
        )?;
        if n == 0 {
            return Err(AppError::not_found(format!("merge record {merged_id}")));
        }
        Ok(())
    })
    .await
}
