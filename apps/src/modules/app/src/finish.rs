//! 사람이 하는 상태 전이 — Move · Reopen · Finish(FinishAsk 의 Done) · report.
//! 외부 출력은 `tting_os_outputs::enqueue` 로 적재만 한다 (보내기는 outbox).

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::hash::sha256_hex;
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_outputs::NewOutput;

use crate::decide;
use crate::tasks::{self, Item, NewTask};

/// 상태 옮기기. 결정은 지운다. done 이면 FinishAsk 를 내리고, done 에서 나오면 자동 닫힘 표시를 지운다 (Reopen).
pub async fn move_to(pool: &PgPool, id: &str, status: &str) -> AppResult<Item> {
    tasks::check_status(status)?;
    let before = tasks::get(pool, id).await?;
    let item = tasks::set_status(pool, id, status).await?;
    decide::clear(pool, id).await?;
    if status == "done" || status == "canceled" {
        tasks::set_meta(pool, id, "finish_ask", None).await?;
    } else if !before.is_open() {
        sqlx::query("UPDATE items SET meta = meta - 'auto_closed' - 'closed_by' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .map_err(db_err)?;
    }
    tasks::get(pool, &item.id).await
}

#[derive(Debug, Clone, Serialize)]
pub struct Finished {
    pub item: Value,
    /// 적재한 outputs id.
    pub outputs: Vec<String>,
}

/// 끝낸 Run 들의 요약 (Linear 코멘트·DM 본문).
async fn run_lines(pool: &PgPool, id: &str) -> AppResult<Vec<String>> {
    let rows: Vec<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT COALESCE(draft_title, left(note, 80)), summary, pr_url FROM runs
         WHERE task_id = $1 AND state = 'done' ORDER BY finished_at NULLS LAST LIMIT 20",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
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

/// 끝냄 본문 (순수 함수).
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

async fn put(
    pool: &PgPool,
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
    tting_os_outputs::enqueue(
        pool,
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
    .await
}

/// FinishAsk 의 Done. 할 일 done + `finish_ask` 지움 + Linear 코멘트·상태(`ticket_ref` 있을 때) + 본인 DM.
/// 같은 끝냄(같은 `done_at`)을 두 번 눌러도 출력은 한 번만 적재된다.
pub async fn finish(
    pool: &PgPool,
    slack_dm_user: Option<&str>,
    id: &str,
    note: Option<&str>,
) -> AppResult<Finished> {
    let item = tasks::get(pool, id).await?;
    if item.kind != "task" {
        return Err(AppError::invalid("only tasks can be finished"));
    }
    let item = move_to(pool, id, "done").await?;
    let stamp = item
        .done_at
        .map(|t| t.timestamp_millis())
        .unwrap_or_default();
    let title = item.title.clone().unwrap_or_default();
    let text = finish_text(&title, note, &run_lines(pool, id).await?);
    let mut outputs = Vec::new();
    if let Some(ticket) = ticket_of(&item) {
        outputs.push(
            put(
                pool,
                &item,
                "linear_comment",
                json!({"issue_id": ticket, "body": text}),
                format!("finish:{id}:{stamp}:comment"),
            )
            .await?,
        );
        outputs.push(
            put(
                pool,
                &item,
                "linear_state",
                json!({"issue_id": ticket, "state": "done"}),
                format!("finish:{id}:{stamp}:state"),
            )
            .await?,
        );
    }
    if slack_dm_user.is_some() {
        let dm = format!("[tting-os] {text}\n{}", item.r#ref());
        outputs.push(
            put(
                pool,
                &item,
                "slack_dm",
                json!({"text": dm}),
                format!("finish:{id}:{stamp}:dm"),
            )
            .await?,
        );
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
    pool: &PgPool,
    slack_dm_user: Option<&str>,
    id: &str,
    kind: &str,
    text: &str,
) -> AppResult<Finished> {
    if !REPORT_KINDS.contains(&kind) {
        return Err(AppError::invalid(format!("unknown report kind: {kind}")));
    }
    let text = tting_os_scrub::scrub(text.trim());
    if text.is_empty() {
        return Err(AppError::invalid("report text is empty"));
    }
    if kind == "done" {
        return finish(pool, slack_dm_user, id, Some(&text)).await;
    }
    let item = tasks::get(pool, id).await?;
    if item.kind != "task" {
        return Err(AppError::invalid("reports apply only to tasks"));
    }
    let head = if kind == "blocked" {
        "막힘"
    } else {
        "진행"
    };
    tasks::create(
        pool,
        NewTask {
            title: format!("{head}: {}", text.lines().next().unwrap_or_default()),
            body: Some(text.clone()),
            source: Some("agent".into()),
            kind: Some("comment".into()),
            meta: Some(json!({"task_id": id, "report": kind})),
            ..Default::default()
        },
    )
    .await?;
    if kind == "blocked" {
        tasks::set_meta(
            pool,
            id,
            "blocked",
            Some(json!({"text": text, "at": chrono::Utc::now()})),
        )
        .await?;
    } else {
        tasks::set_meta(pool, id, "blocked", None).await?;
        if matches!(tasks::status_of(&item), "backlog" | "todo") {
            tasks::set_status(pool, id, "in_progress").await?;
        }
    }
    let item = tasks::get(pool, id).await?;
    let key = &sha256_hex(format!("{kind}|{text}"))[..16];
    let mut outputs = Vec::new();
    if let Some(ticket) = ticket_of(&item) {
        let body = format!("[{head}] {text}");
        outputs.push(
            put(
                pool,
                &item,
                "linear_comment",
                json!({"issue_id": ticket, "body": body}),
                format!("report:{id}:{key}:comment"),
            )
            .await?,
        );
    }
    if kind == "blocked" && slack_dm_user.is_some() {
        let dm = format!(
            "[tting-os] 막힘 — {} {}\n{text}",
            item.title.as_deref().unwrap_or_default(),
            item.r#ref()
        );
        outputs.push(
            put(
                pool,
                &item,
                "slack_dm",
                json!({"text": dm}),
                format!("report:{id}:{key}:dm"),
            )
            .await?,
        );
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
