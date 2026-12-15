//! Note 페이지 활동 기록 (app DB `note_activity`): 무엇을 · 누가(앱 화면 · 에이전트 · 플러그인) · 어느 경로로 바꿨나.
//! 파일이 원본이라 기록에 실패해도 쓰기는 그대로 두고 경고만 남긴다.

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::via::Who;
use tting_os_db::rusqlite::{Connection, Transaction, params};
use tting_os_db::{Json, RowExt, all, exec, first, to_ms};
use tting_os_runtime::Ctx;

use crate::note::TRASH_DIR;

/// 같은 사람이 이 시간 안에 다시 저장하면 앞 줄에 합친다 (자동 저장).
const SAVE_MERGE_MS: i64 = 10 * 60 * 1000;
const LIST_LIMIT: i64 = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub action: String,
    pub actor: String,
    pub origin: Option<String>,
    pub detail: Value,
    pub at: chrono::DateTime<chrono::Utc>,
}

/// 휴지통 안 페이지의 기록 경로.
pub(crate) fn trash_path(id: &str) -> String {
    format!("{TRASH_DIR}/{id}")
}

pub(crate) enum Op {
    Add {
        path: String,
        action: &'static str,
        detail: Value,
    },
    /// 페이지와 하위 페이지의 기록을 새 경로로 옮긴다.
    Rekey { from: String, to: String },
}

pub(crate) fn add(path: &str, action: &'static str, detail: Value) -> Op {
    Op::Add {
        path: path.to_string(),
        action,
        detail,
    }
}

pub(crate) fn rekey(from: &str, to: &str) -> Op {
    Op::Rekey {
        from: from.to_string(),
        to: to.to_string(),
    }
}

pub(crate) async fn record(ctx: &Ctx, vault: &str, who: &Who, ops: Vec<Op>) {
    let Ok(db) = ctx.app_sqlite() else {
        tracing::debug!("app.sqlite is not open; note activity skipped");
        return;
    };
    let (vault, who) = (vault.to_string(), who.clone());
    let res = db
        .write(move |tx| {
            let now = to_ms(chrono::Utc::now());
            for op in ops {
                match op {
                    Op::Rekey { from, to } => rekey_in(tx, &vault, &from, &to)?,
                    Op::Add {
                        path,
                        action,
                        detail,
                    } => add_in(tx, &vault, &path, action, &who, detail, now)?,
                }
            }
            Ok(())
        })
        .await;
    if let Err(e) = res {
        tracing::warn!(error = %e, "note activity not recorded");
    }
}

fn rekey_in(tx: &Transaction<'_>, vault: &str, from: &str, to: &str) -> AppResult<()> {
    exec(
        tx,
        "UPDATE note_activity SET path = ?3 || substr(path, length(?2) + 1)
         WHERE vault = ?1 AND (path = ?2 OR substr(path, 1, length(?2) + 1) = ?2 || '/')",
        params![vault, from, to],
    )?;
    Ok(())
}

fn add_in(
    tx: &Transaction<'_>,
    vault: &str,
    path: &str,
    action: &str,
    who: &Who,
    detail: Value,
    now: i64,
) -> AppResult<()> {
    if action == "save" {
        let last: Option<(i64, String, String, Option<String>, String, i64)> = first(
            tx,
            "SELECT seq, action, actor, origin, detail, at FROM note_activity
             WHERE vault = ?1 AND path = ?2 ORDER BY seq DESC LIMIT 1",
            params![vault, path],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?;
        if let Some((seq, act, actor, origin, prev, at)) = last
            && act == "save"
            && actor == who.actor
            && origin == who.origin
            && now - at < SAVE_MERGE_MS
        {
            let merged = merge_fields(&serde_json::from_str(&prev).unwrap_or_default(), &detail);
            exec(
                tx,
                "UPDATE note_activity SET detail = ?2, at = ?3 WHERE seq = ?1",
                params![seq, Json(merged), now],
            )?;
            return Ok(());
        }
    }
    exec(
        tx,
        "INSERT INTO note_activity (vault, path, action, actor, origin, detail, at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            vault,
            path,
            action,
            who.actor,
            who.origin,
            Json(detail),
            now
        ],
    )?;
    Ok(())
}

fn merge_fields(a: &Value, b: &Value) -> Value {
    let mut out: Vec<String> = Vec::new();
    for v in [a, b] {
        for f in v["fields"].as_array().into_iter().flatten() {
            if let Some(f) = f.as_str()
                && !out.iter().any(|x| x == f)
            {
                out.push(f.to_string());
            }
        }
    }
    json!({ "fields": out })
}

/// 새것부터.
pub async fn list(ctx: &Ctx, vault: &str, path: &str) -> AppResult<Vec<Entry>> {
    let (vault, path) = (vault.to_string(), path.to_string());
    ctx.app_sqlite()?
        .read(move |c| list_in(c, &vault, &path))
        .await
}

fn list_in(c: &Connection, vault: &str, path: &str) -> AppResult<Vec<Entry>> {
    all(
        c,
        "SELECT action, actor, origin, detail, at FROM note_activity
         WHERE vault = ?1 AND path = ?2 ORDER BY seq DESC LIMIT ?3",
        params![vault, path, LIST_LIMIT],
        |r| {
            Ok(Entry {
                action: r.get("action")?,
                actor: r.get("actor")?,
                origin: r.get("origin")?,
                detail: r.json("detail")?,
                at: r.time("at")?,
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_saves_keep_each_field_once() {
        let v = merge_fields(
            &json!({"fields": ["body"]}),
            &json!({"fields": ["title", "body"]}),
        );
        assert_eq!(v, json!({"fields": ["body", "title"]}));
    }
}
