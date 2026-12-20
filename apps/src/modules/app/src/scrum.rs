//! 손으로 고친 스크럼 글 저장 — `items` kind='daily' · source='manual' · source_id='scrum:<handle>:<date>:<kind>' (upsert).
//! 저장된 글이 있으면 `app.today` · `app.people` 가 만든 글 대신 돌려준다.

use std::collections::HashMap;

use chrono::NaiveDate;
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Ms, Store, all, first, scalar};

use crate::tasks;

pub(crate) const KINDS: [&str; 2] = ["morning", "evening"];

pub(crate) fn check_kind(kind: &str) -> AppResult<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(AppError::invalid(format!(
            "unknown scrum: {kind} (morning|evening)"
        )))
    }
}

/// `@alex` → `alex`
pub(crate) fn norm_handle(h: &str) -> String {
    h.trim().trim_start_matches('@').to_string()
}

pub(crate) fn source_id(handle: &str, date: NaiveDate, kind: &str) -> String {
    format!("scrum:{}:{date}:{kind}", norm_handle(handle))
}

/// 저장. 빈 글이면 지워서 만든 글로 돌아간다. 저장했으면 `true`.
pub(crate) async fn save(
    db: &Store,
    handle: &str,
    kind: &str,
    date: NaiveDate,
    text: &str,
) -> AppResult<bool> {
    check_kind(kind)?;
    let handle = norm_handle(handle);
    if handle.is_empty() {
        return Err(AppError::invalid("handle is empty"));
    }
    let sid = source_id(&handle, date, kind);
    let (kind, text) = (kind.to_owned(), text.to_owned());
    db.write(move |tx| {
        if text.trim().is_empty() {
            let gone: Option<String> = first(
                tx,
                "DELETE FROM items WHERE kind = 'daily' AND source = 'manual' AND source_id = ?1 RETURNING id",
                [&sid],
                |r| r.get(0),
            )?;
            if let Some(id) = gone {
                tasks::removed(tx, &id)?;
            }
            return Ok(false);
        }
        let id: String = scalar(
            tx,
            "INSERT INTO items (id, kind, title, body, source, source_id, meta, workspace, created_at, updated_at)
             VALUES (?1, 'daily', ?2, ?3, 'manual', ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT (source, source_id) DO UPDATE
               SET body = excluded.body, updated_at = excluded.updated_at, invalid_at = NULL
             RETURNING id",
            params![
                new_id(),
                format!("Scrum {kind} @{handle} {date}"),
                text,
                sid,
                Json(json!({"handle": handle, "kind": kind, "date": date.to_string()})),
                tting_task_manager_config::DEFAULT_WORKSPACE,
                Ms::now()
            ],
        )?;
        tasks::touched(tx, &id)?;
        Ok(true)
    })
    .await
}

/// 그날 저장된 글: (handle, kind) → 글
pub(crate) fn saved_on(
    c: &Connection,
    date: NaiveDate,
) -> AppResult<HashMap<(String, String), String>> {
    let rows: Vec<(String, Option<String>)> = all(
        c,
        "SELECT source_id, body FROM items
         WHERE kind = 'daily' AND source = 'manual' AND invalid_at IS NULL AND source_id LIKE ?1",
        [format!("scrum:%:{date}:%")],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut out = HashMap::new();
    for (sid, body) in rows {
        // scrum:<handle>:<date>:<kind> — handle 에 ':' 가 없다고 본다
        let parts: Vec<&str> = sid.splitn(4, ':').collect();
        if let [_, h, _, k] = parts.as_slice()
            && let Some(b) = body
        {
            out.insert((h.to_string(), k.to_string()), b);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_id_shape() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert_eq!(
            source_id("@alex", d, "morning"),
            "scrum:alex:2026-12-12:morning"
        );
        assert!(check_kind("evening").is_ok());
        assert!(check_kind("noon").is_err());
    }
}
