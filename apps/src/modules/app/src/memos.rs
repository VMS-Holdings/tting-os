//! Memo 화면 — 맥락 없는 메모(인박스) · 할 일에 달린 메모.

use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::tasks::{ITEM_COLUMNS, Item};

pub(crate) const MEMO_LIMIT: i64 = 500;

/// `{ inbox, with_context }`. with_context 항목엔 `task: {ref, title}` 를 붙인다.
pub(crate) async fn memos(pool: &PgPool) -> AppResult<Value> {
    let notes = sqlx::query_as::<_, Item>(&format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE kind = 'note' AND invalid_at IS NULL
         ORDER BY created_at DESC NULLS LAST, seq DESC LIMIT $1"
    ))
    .bind(MEMO_LIMIT)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let ids: Vec<String> = notes.iter().filter_map(context_of).collect();
    let titles: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, title FROM items WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    let mut inbox = Vec::new();
    let mut with_context = Vec::new();
    for n in &notes {
        match context_of(n) {
            None => inbox.push(n.to_json()),
            Some(tid) => {
                let mut v = n.to_json();
                let title = titles
                    .iter()
                    .find(|(i, _)| *i == tid)
                    .and_then(|(_, t)| t.clone());
                if let Value::Object(m) = &mut v {
                    m.insert(
                        "task".into(),
                        json!({"ref": tting_os_base::refs::to_ref(&tid), "title": title}),
                    );
                }
                with_context.push(v);
            }
        }
    }
    Ok(json!({"inbox": inbox, "with_context": with_context}))
}

pub(crate) fn context_of(n: &Item) -> Option<String> {
    n.meta
        .get("task_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}
