//! 사람이 하는 상태 전이 — Move · Reopen · Finish(FinishAsk 의 Done) · report.
//! 외부 출력은 `tting_task_manager_outputs::enqueue` 로 적재만 한다 (보내기는 outbox).

use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Transaction};
use tting_task_manager_db::{Store, all, exec};
use tting_task_manager_outputs::NewOutput;

use crate::decide;
use crate::tasks::{self, Item, NewTask};

/// 상태 옮기기. 결정은 지운다. done 이면 FinishAsk 를 내리고, done 에서 나오면 자동 닫힘 표시를 지운다 (Reopen).
pub fn move_in(tx: &Transaction<'_>, id: &str, status: &str) -> AppResult<Item> {
    tasks::check_status(status)?;
    let before = tasks::get_in(tx, id)?;
    tasks::set_status_in(tx, id, status)?;
    decide::clear(tx, id)?;
    if status == "done" || status == "canceled" {
        tasks::set_meta_in(tx, id, "finish_ask", None)?;
    } else if !before.is_open() {
        exec(
            tx,
            "UPDATE items SET meta = json_remove(meta, '$.auto_closed', '$.closed_by') WHERE id = ?1",
            [id],
        )?;
    }
    tasks::get_in(tx, id)
}

pub async fn move_to(db: &Store, id: &str, status: &str) -> AppResult<Item> {
    let (id, status) = (id.to_owned(), status.to_owned());
    db.write(move |tx| move_in(tx, &id, &status)).await
}

#[derive(Debug, Clone, Serialize)]
pub struct Finished {
    pub item: Value,
    /// 적재한 outputs id.
    pub outputs: Vec<String>,
}

/// 끝낸 Run 들의 요약 (Linear 코멘트·DM 본문).
fn run_lines(c: &Connection, id: &str) -> AppResult<Vec<String>> {
    let rows: Vec<(Option<String>, Option<String>, Option<String>)> = all(
        c,
        "SELECT COALESCE(draft_title, substr(note, 1, 80)), summary, pr_url FROM runs
         WHERE task_id = ?1 AND state = 'done' AND deleted_at IS NULL ORDER BY finished_at NULLS LAST LIMIT 20",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(rows
        .into_iter()
        .map(|(t, s, pr)| {
            let mut l = format!(
                "- {}",
                t.unwrap_or_else(|| "Run".into())
                    .lines()
                    .next()
                    .unwrap_or("Run")
            );
            if let Some(s) = s.filter(|s| !s.trim().is_empty()) {
                l.push_str(&format!(": {}", s.trim()));
            }
            if let Some(pr) = pr {
                l.push_str(&format!(" ({pr})"));
            }
            l
        })
        .collect())
}

/// 끝냄 본문.
pub fn finish_text(title: &str, note: Option<&str>, runs: &[String]) -> String {
    let mut out = format!("끝냈습니다: {title}");
    if let Some(n) = note.filter(|n| !n.trim().is_empty()) {
        out.push_str(&format!("\n\n{}", n.trim()));
    }
    if !runs.is_empty() {
        out.push_str("\n\n");
        out.push_str(&runs.join("\n"));
    }
    out
}

fn ticket_of(item: &Item) -> Option<String> {
    item.meta
        .get("ticket_ref")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn put(
    tx: &Transaction<'_>,
    item: &Item,
    kind: &str,
    payload: Value,
    key: String,
) -> AppResult<String> {
    let target = if kind == "slack_dm" {
        "slack"
    } else {
        "linear"
    };
    tting_task_manager_outputs::enqueue_in(
        tx,
        &NewOutput {
            target: target.into(),
            kind: kind.into(),
            task_id: Some(item.id.clone()),
            run_id: None,
            account: None,
            payload,
            idempotency_key: key,
            held: false,
        },
    )
}

/// FinishAsk 의 Done. 할 일 done + `finish_ask` 지움 + Linear 코멘트·상태(`ticket_ref` 있을 때) + 본인 DM.
/// 같은 끝냄(같은 `done_at`)을 두 번 눌러도 출력은 한 번만 적재된다.
pub async fn finish(
    db: &Store,
    slack_dm_user: Option<&str>,
    id: &str,
    note: Option<&str>,
) -> AppResult<Finished> {
    let (dm, id, note) = (
        slack_dm_user.is_some(),
        id.to_owned(),
        note.map(str::to_owned),
    );
    db.write(move |tx| finish_in(tx, dm, &id, note.as_deref()))
        .await
}

fn finish_in(tx: &Transaction<'_>, dm: bool, id: &str, note: Option<&str>) -> AppResult<Finished> {
    let item = tasks::get_in(tx, id)?;
    if item.kind != "task" {
        return Err(AppError::invalid("only tasks can be finished"));
    }
    let item = move_in(tx, id, "done")?;
    let stamp = item
        .done_at
        .map(|t| t.timestamp_millis())
        .unwrap_or_default();
    let title = item.title.clone().unwrap_or_default();
    let text = finish_text(&title, note, &run_lines(tx, id)?);
    let mut outputs = Vec::new();
    if let Some(ticket) = ticket_of(&item) {
        outputs.push(put(
            tx,
            &item,
            "linear_comment",
            json!({"issue_id": ticket, "body": text}),
            format!("finish:{id}:{stamp}:comment"),
        )?);
        outputs.push(put(
            tx,
            &item,
            "linear_state",
            json!({"issue_id": ticket, "state": "done"}),
            format!("finish:{id}:{stamp}:state"),
        )?);
    }
    if dm {
        let dm = format!("[tting-task-manager] {text}\n{}", item.r#ref());
        outputs.push(put(
            tx,
            &item,
            "slack_dm",
            json!({"text": dm}),
            format!("finish:{id}:{stamp}:dm"),
        )?);
    }
    Ok(Finished {
        item: item.to_json(),
        outputs,
    })
}

pub const REPORT_KINDS: [&str; 3] = ["progress", "blocked", "done"];

/// 진행 보고 (MCP `report`). 댓글로 남기고, 티켓이 있으면 Linear 코멘트, 막힘은 본인 DM 도.
/// done 은 [`finish`] 와 같다.
pub async fn report(
    db: &Store,
    slack_dm_user: Option<&str>,
    id: &str,
    kind: &str,
    text: &str,
) -> AppResult<Finished> {
    if !REPORT_KINDS.contains(&kind) {
        return Err(AppError::invalid(format!("unknown report kind: {kind}")));
    }
    let text = tting_task_manager_scrub::scrub(text.trim());
    if text.is_empty() {
        return Err(AppError::invalid("report text is empty"));
    }
    let (dm, id, kind) = (slack_dm_user.is_some(), id.to_owned(), kind.to_owned());
    if kind == "done" {
        return db
            .write(move |tx| finish_in(tx, dm, &id, Some(&text)))
            .await;
    }
    db.write(move |tx| report_in(tx, dm, &id, &kind, &text))
        .await
}

fn report_in(
    tx: &Transaction<'_>,
    dm: bool,
    id: &str,
    kind: &str,
    text: &str,
) -> AppResult<Finished> {
    let item = tasks::get_in(tx, id)?;
    if item.kind != "task" {
        return Err(AppError::invalid("reports apply only to tasks"));
    }
    let head = if kind == "blocked" {
        "막힘"
    } else {
        "진행"
    };
    tasks::insert(
        tx,
        NewTask {
            title: format!("{head}: {}", text.lines().next().unwrap_or_default()),
            body: Some(text.to_string()),
            source: Some("agent".into()),
            kind: Some("comment".into()),
            meta: Some(json!({"task_id": id, "report": kind})),
            ..Default::default()
        },
    )?;
    if kind == "blocked" {
        tasks::set_meta_in(
            tx,
            id,
            "blocked",
            Some(&json!({"text": text, "at": chrono::Utc::now()})),
        )?;
    } else {
        tasks::set_meta_in(tx, id, "blocked", None)?;
        if matches!(tasks::status_of(&item), "backlog" | "todo") {
            tasks::set_status_in(tx, id, "in_progress")?;
        }
    }
    let item = tasks::get_in(tx, id)?;
    let key = &sha256_hex(format!("{kind}|{text}"))[..16];
    let mut outputs = Vec::new();
    if let Some(ticket) = ticket_of(&item) {
        let body = format!("[{head}] {text}");
        outputs.push(put(
            tx,
            &item,
            "linear_comment",
            json!({"issue_id": ticket, "body": body}),
            format!("report:{id}:{key}:comment"),
        )?);
    }
    if kind == "blocked" && dm {
        let dm = format!(
            "[tting-task-manager] 막힘 — {} {}\n{text}",
            item.title.as_deref().unwrap_or_default(),
            item.r#ref()
        );
        outputs.push(put(
            tx,
            &item,
            "slack_dm",
            json!({"text": dm}),
            format!("report:{id}:{key}:dm"),
        )?);
    }
    Ok(Finished {
        item: item.to_json(),
        outputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_shape() {
        assert_eq!(finish_text("A", None, &[]), "끝냈습니다: A");
        let t = finish_text("A", Some(" 메모 "), &["- r1".into()]);
        assert_eq!(t, "끝냈습니다: A\n\n메모\n\n- r1");
    }
}
