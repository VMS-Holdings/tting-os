//! 할 일 병합의 app 표 부분. Run 이동과 RPC `app.merge` 는 runs 크레이트가 한다.
//! 순서: runs 가 Run 을 keep 으로 옮긴 뒤 [`merge_items`] → 요약이 끝나면 [`finish_merge`].

use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::tasks;

/// 본문·레퍼런스를 keep 으로 모으고, 병합 기록을 남기고, 합쳐진 할 일을 지운다.
pub async fn merge_items(pool: &PgPool, keep_id: &str, merged_id: &str) -> AppResult<()> {
    if keep_id == merged_id {
        return Err(AppError::invalid("cannot merge a task into itself"));
    }
    let keep = tasks::get(pool, keep_id).await?;
    let merged = tasks::get(pool, merged_id).await?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    let (left,): (i64,) = sqlx::query_as("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(merged_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
    if left > 0 {
        return Err(AppError::conflict(format!(
            "task {} still has {left} runs (move them first)",
            merged.r#ref()
        )));
    }
    // 본문 이어 붙이기
    let title = merged.title.clone().unwrap_or_default();
    if let Some(b) = merged.body.as_deref().filter(|b| !b.trim().is_empty()) {
        let joined = match keep.body.as_deref().filter(|k| !k.trim().is_empty()) {
            Some(k) => format!("{k}\n\n---\n합쳐짐: {title} ({})\n{b}", merged.r#ref()),
            None => b.to_string(),
        };
        sqlx::query("UPDATE items SET body = $2, updated_at = now() WHERE id = $1")
            .bind(keep_id)
            .bind(joined)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    sqlx::query(
        "INSERT INTO external_ref (item_id, rel, ref, url, title, created_at)
         SELECT $1, rel, ref, url, title, created_at FROM external_ref WHERE item_id = $2
         ON CONFLICT DO NOTHING",
    )
    .bind(keep_id)
    .bind(merged_id)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    if tasks::is_external(&merged.source) {
        sqlx::query("INSERT INTO task_tombstones (source, source_id, reason) VALUES ($1,$2,'merged') ON CONFLICT DO NOTHING")
            .bind(&merged.source)
            .bind(&merged.source_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    let (turns,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(turns),0)::bigint FROM chat_sessions WHERE task_id = $1",
    )
    .bind(merged_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    let (runs,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM runs WHERE task_id = $1 AND merged_from = $2")
            .bind(keep_id)
            .bind(&title)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
    sqlx::query(
        "INSERT INTO task_merges (merged_id, keep_id, title, chat_turns, runs, state, merged_at)
         VALUES ($1,$2,$3,$4,$5,'summarizing', now())
         ON CONFLICT (merged_id) DO UPDATE SET keep_id = EXCLUDED.keep_id, title = EXCLUDED.title,
           chat_turns = EXCLUDED.chat_turns, runs = EXCLUDED.runs, state = 'summarizing', merged_at = now()",
    )
    .bind(merged_id)
    .bind(keep_id)
    .bind(&title)
    .bind(turns as i32)
    .bind(runs as i32)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    sqlx::query("DELETE FROM items WHERE id = $1")
        .bind(merged_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("UPDATE items SET updated_at = now() WHERE id = $1")
        .bind(keep_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

/// 대화 요약이 끝났을 때 (`state='done'`). 실패면 `error` 만 남기고 다시 시도할 수 있게 둔다.
pub async fn finish_merge(
    pool: &PgPool,
    merged_id: &str,
    summary: Option<&str>,
    error: Option<&str>,
) -> AppResult<()> {
    let r = sqlx::query(
        "UPDATE task_merges SET
           state = CASE WHEN $3::text IS NULL THEN 'done' ELSE state END,
           summary = COALESCE($2, summary), error = $3
         WHERE merged_id = $1",
    )
    .bind(merged_id)
    .bind(summary.map(tting_os_scrub::scrub))
    .bind(error)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::not_found(format!("merge record {merged_id}")));
    }
    Ok(())
}
