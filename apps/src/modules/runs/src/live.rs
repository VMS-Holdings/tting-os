//! `runs.live`: 지금 도는 Run 과 내 답을 기다리는 것(도구 승인 · 질문 · 결과 확인)을 할 일마다 한 줄로.
//! 할 일 카드의 표시와 heading 「진행 중인 작업」이 쓴다.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::refs::to_ref;
use tting_os_db::rusqlite::types::Value as SqlValue;
use tting_os_db::rusqlite::{Connection, params_from_iter};
use tting_os_db::{RowExt, all};
use tting_os_runtime::Ctx;

#[derive(Deserialize, Default)]
pub(crate) struct LiveArgs {
    pub workspace: Option<String>,
}

/// 급한 순서가 뒤로 갈수록 크다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Working,
    Result,
    Question,
    Approval,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Live {
    #[serde(rename = "ref")]
    pub task_ref: Option<String>,
    pub title: Option<String>,
    pub project: Option<String>,
    pub kind: Kind,
    pub at: DateTime<Utc>,
    pub run: Option<String>,
    pub session: Option<String>,
    pub approval: Option<Value>,
}

/// 할 일(없으면 세션) 하나에 가장 급한 것 하나. 최근 순.
pub(crate) fn arrange(rows: Vec<(String, Live)>) -> Vec<Live> {
    let mut by: HashMap<String, Live> = HashMap::new();
    for (key, l) in rows {
        match by.get_mut(&key) {
            Some(cur) => {
                let at = cur.at.max(l.at);
                if l.kind > cur.kind {
                    *cur = l;
                }
                cur.at = at;
            }
            None => {
                by.insert(key, l);
            }
        }
    }
    let mut out: Vec<Live> = by.into_values().collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then(b.kind.cmp(&a.kind)));
    out
}

fn run_rows(c: &Connection, ws: &str) -> AppResult<Vec<(String, Live)>> {
    all(
        c,
        "SELECT r.id, r.task_id, r.session_id, r.state, r.pending_result, r.updated_at, i.title, i.project
         FROM runs r JOIN items i ON i.id = r.task_id
         WHERE (r.state IN ('queued','planning','working','waiting') OR r.pending_result = 1)
           AND i.invalid_at IS NULL AND i.workspace = ?1",
        [ws],
        |r| {
            let state: String = r.get(3)?;
            let pending: bool = r.get(4)?;
            let kind = if pending {
                Kind::Result
            } else if state == "waiting" {
                Kind::Question
            } else {
                Kind::Working
            };
            let task: String = r.get(1)?;
            Ok((
                task.clone(),
                Live {
                    task_ref: Some(to_ref(&task)),
                    title: r.get(6)?,
                    project: r.get(7)?,
                    kind,
                    at: r.time("updated_at")?,
                    run: Some(r.get(0)?),
                    session: r.get(2)?,
                    approval: None,
                },
            ))
        },
    )
}

/// 승인을 기다리는 세션 → (할 일, 제목, 프로젝트, workspace, Run)
type SessionInfo = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn session_rows(c: &Connection, ids: &[String]) -> AppResult<HashMap<String, SessionInfo>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; ids.len()].join(",");
    let rows = all(
        c,
        &format!(
            "SELECT s.id, COALESCE(s.task_id, ru.task_id), COALESCE(i.title, s.title), i.project, i.workspace, ru.id
             FROM chat_sessions s
             LEFT JOIN runs ru ON ru.session_id = s.id
             LEFT JOIN items i ON i.id = COALESCE(s.task_id, ru.task_id)
             WHERE s.id IN ({marks})"
        ),
        params_from_iter(ids.iter().map(|s| SqlValue::Text(s.clone()))),
        |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))),
    )?;
    Ok(rows.into_iter().collect())
}

pub(crate) async fn live(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| ctx.config().default_workspace().to_string());
    let asks: Vec<(String, _)> = tting_os_chat::engine(ctx)
        .processes()
        .into_iter()
        .flat_map(|p| p.approvals.into_iter().map(move |a| (p.session.clone(), a)))
        .collect();
    let ids: Vec<String> = asks.iter().map(|(s, _)| s.clone()).collect();
    let w = ws.clone();
    let (mut rows, sessions) = ctx
        .app_sqlite()?
        .read(move |c| Ok((run_rows(c, &w)?, session_rows(c, &ids)?)))
        .await?;
    let now = Utc::now();
    for (session, a) in asks {
        let Some((task, title, project, task_ws, run)) = sessions.get(&session).cloned() else {
            continue;
        };
        // 할 일 없는 대화의 승인은 workspace 와 상관없이 보인다
        if task.is_some() && task_ws.as_deref() != Some(ws.as_str()) {
            continue;
        }
        let key = task.clone().unwrap_or_else(|| format!("session:{session}"));
        rows.push((
            key,
            Live {
                task_ref: task.as_deref().map(to_ref),
                title,
                project,
                kind: Kind::Approval,
                at: now,
                run,
                session: Some(session.clone()),
                approval: Some(json!({
                    "session": session,
                    "request_id": a.request_id,
                    "tool": a.tool,
                    "description": a.description,
                    "input": a.input,
                })),
            },
        ));
    }
    Ok(json!({ "items": arrange(rows) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(kind: Kind, mins: i64, run: &str) -> Live {
        Live {
            task_ref: Some("#T1".into()),
            title: None,
            project: None,
            kind,
            at: DateTime::from_timestamp(1_700_000_000 + mins * 60, 0).unwrap(),
            run: Some(run.into()),
            session: None,
            approval: None,
        }
    }

    #[test]
    fn one_line_per_task_with_the_most_urgent_kind_and_latest_time() {
        let out = arrange(vec![
            ("a".into(), l(Kind::Working, 10, "R1")),
            ("a".into(), l(Kind::Approval, 1, "R2")),
            ("b".into(), l(Kind::Result, 5, "R3")),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].kind, Kind::Approval);
        assert_eq!(out[0].run.as_deref(), Some("R2"));
        assert_eq!(out[0].at, l(Kind::Working, 10, "").at);
        assert_eq!(out[1].kind, Kind::Result);
    }
}
