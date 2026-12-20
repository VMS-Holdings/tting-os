//! Memo 화면 — 맥락 없는 메모(인박스) · 할 일에 달린 메모.

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Store, all};

use crate::tasks::{ITEM_COLUMNS, Item};

pub(crate) const MEMO_LIMIT: i64 = 500;

/// `{ inbox, with_context }`. with_context 항목엔 `task: {ref, title}` 를 붙인다.
pub(crate) async fn memos(db: &Store, workspace: Option<String>) -> AppResult<Value> {
    db.read(move |c| memos_in(c, workspace.as_deref())).await
}

fn memos_in(c: &Connection, workspace: Option<&str>) -> AppResult<Value> {
    let notes = all(
        c,
        &format!(
            "SELECT {ITEM_COLUMNS} FROM items WHERE kind = 'note' AND invalid_at IS NULL
               AND (?2 IS NULL OR workspace = ?2)
             ORDER BY created_at DESC NULLS LAST, seq DESC LIMIT ?1"
        ),
        params![MEMO_LIMIT, workspace],
        Item::from_row,
    )?;
    let ids: Vec<String> = notes.iter().filter_map(context_of).collect();
    let titles: Vec<(String, Option<String>)> = all(
        c,
        "SELECT id, title FROM items WHERE id IN (SELECT value FROM json_each(?1))",
        [Json(&ids)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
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
                        json!({"ref": tting_task_manager_base::refs::to_ref(&tid), "title": title}),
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
