//! 지금 도는 Run 과 내 답을 기다리는 것(도구 승인 · 질문 · 결과 확인), 그리고 할 일 대화에 와 있는 안 읽은 답.
//! `runs.live` 는 할 일마다 한 줄(할 일 카드의 표시), `entries` 는 Run · 승인마다 한 줄(heading 「진행 중인 작업」).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_db::rusqlite::types::Value as SqlValue;
use tting_task_manager_db::rusqlite::{Connection, params_from_iter};
use tting_task_manager_db::{RowExt, all};
use tting_task_manager_runtime::Ctx;

#[derive(Deserialize, Default)]
pub(crate) struct LiveArgs {
    pub workspace: Option<String>,
}

/// 급한 순서가 뒤로 갈수록 크다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Working,
    /// 할 일 대화에 안 읽은 답이 있다. 방을 열면(`chat.seen`) 사라진다. `runs.live` 에만 나온다
    Answered,
    Result,
    Question,
    Approval,
}

impl Kind {
    /// Run 하나에 붙는 표시. 초안을 낸 Run 은 알림과 같이 결과 확인이다. `asking` 은 도구 승인을 기다리는지.
    pub(crate) fn of_run(
        state: &str,
        waiting_for: Option<&str>,
        pending: bool,
        asking: bool,
    ) -> Option<Self> {
        Some(match state {
            _ if asking => Self::Approval,
            _ if pending => Self::Result,
            "waiting" if waiting_for == Some("draft") => Self::Result,
            "waiting" => Self::Question,
            "queued" | "planning" | "working" => Self::Working,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Live {
    #[serde(rename = "ref")]
    pub task_ref: Option<String>,
    pub title: Option<String>,
    pub project: Option<String>,
    pub kind: Kind,
    pub at: DateTime<Utc>,
    pub since: Option<DateTime<Utc>>,
    pub model: Option<String>,
    pub run: Option<String>,
    pub session: Option<String>,
    pub approval: Option<Value>,
    /// Run 이 끝나지 않고 기다린다 (알림의 `run:…:waiting`)
    #[serde(skip)]
    pub waiting: bool,
}

/// 할 일(없으면 세션) 하나에 가장 급한 것 하나. 최근 순.
fn arrange(rows: Vec<Live>) -> Vec<Live> {
    let mut by: HashMap<Option<String>, Live> = HashMap::new();
    for l in rows {
        let key = l.task_ref.clone().or_else(|| l.session.clone());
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

fn run_rows(c: &Connection, ws: &str) -> AppResult<Vec<Live>> {
    all(
        c,
        "SELECT r.id, r.task_id, r.session_id, r.state, r.pending_result, r.updated_at, i.title, i.project, r.started_at, r.model, r.waiting_for
         FROM runs r JOIN items i ON i.id = r.task_id
         WHERE (r.state IN ('queued','planning','working','waiting') OR r.pending_result = 1)
           AND i.invalid_at IS NULL AND i.workspace = ?1",
        [ws],
        |r| {
            let state: String = r.get(3)?;
            let waiting_for: Option<String> = r.get(10)?;
            Ok(Live {
                task_ref: Some(to_ref(&r.get::<_, String>(1)?)),
                title: r.get(6)?,
                project: r.get(7)?,
                kind: Kind::of_run(&state, waiting_for.as_deref(), r.get(4)?, false).unwrap_or(Kind::Working),
                at: r.time("updated_at")?,
                since: Some(r.time("started_at")?),
                model: r.get(9)?,
                run: Some(r.get(0)?),
                session: r.get(2)?,
                approval: None,
                waiting: state == "waiting",
            })
        },
    )
}

/// 승인을 기다리는 세션의 할 일 · Run · 마지막 대화 시각.
struct SessionInfo {
    task: Option<String>,
    title: Option<String>,
    project: Option<String>,
    workspace: Option<String>,
    run: Option<String>,
    model: Option<String>,
    last_at: DateTime<Utc>,
}

fn session_rows(c: &Connection, ids: &[String]) -> AppResult<HashMap<String, SessionInfo>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; ids.len()].join(",");
    let rows = all(
        c,
        &format!(
            "SELECT s.id, COALESCE(s.task_id, ru.task_id), COALESCE(i.title, s.title), i.project, COALESCE(i.workspace, s.workspace), ru.id, s.model, s.last_at
             FROM chat_sessions s
             LEFT JOIN runs ru ON ru.session_id = s.id
             LEFT JOIN items i ON i.id = COALESCE(s.task_id, ru.task_id)
             WHERE s.id IN ({marks})"
        ),
        params_from_iter(ids.iter().map(|s| SqlValue::Text(s.clone()))),
        |r| {
            let info = SessionInfo {
                task: r.get(1)?,
                title: r.get(2)?,
                project: r.get(3)?,
                workspace: r.get(4)?,
                run: r.get(5)?,
                model: r.get(6)?,
                last_at: r.time("last_at")?,
            };
            Ok((r.get::<_, String>(0)?, info))
        },
    )?;
    Ok(rows.into_iter().collect())
}

pub(crate) fn asking(ctx: &Arc<Ctx>) -> HashSet<String> {
    let all = tting_task_manager_chat::engine(ctx).processes();
    all.into_iter()
        .filter(|p| !p.approvals.is_empty())
        .map(|p| p.session)
        .collect()
}

/// Run 마다 · 승인마다 한 줄. 승인은 그 대화의 workspace 를 따른다.
async fn rows(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Live>> {
    let default = ctx.config().default_workspace().to_string();
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| default.clone());
    let asks: Vec<(String, _)> = tting_task_manager_chat::engine(ctx)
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
    for (session, a) in asks {
        let Some(s) = sessions.get(&session) else {
            continue;
        };
        if s.workspace.as_deref().unwrap_or(&default) != ws {
            continue;
        }
        rows.push(Live {
            task_ref: s.task.as_deref().map(to_ref),
            title: s.title.clone(),
            project: s.project.clone(),
            kind: Kind::Approval,
            at: s.last_at,
            since: None,
            model: s.model.clone(),
            run: s.run.clone(),
            session: Some(session.clone()),
            approval: Some(json!({
                "session": session,
                "request_id": a.request_id,
                "tool": a.tool,
                "description": a.description,
                "input": a.input,
            })),
            waiting: false,
        });
    }
    Ok(rows)
}

/// `runs.live`: 답하고 있는 대화도 그 할 일이 도는 중인 것으로 치고, 할 일 대화의 안 읽은 답도 한 줄이다.
pub(crate) async fn live(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let mut all = rows(ctx, workspace.clone()).await?;
    all.extend(chatting(ctx, workspace.clone()).await?);
    all.extend(answered(ctx, workspace).await?);
    Ok(json!({ "items": arrange(all) }))
}

/// 살아 있는 Run 과 기다리는 승인 전부, 최근 순.
pub async fn entries(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Live>> {
    let mut out = rows(ctx, workspace).await?;
    out.sort_by_key(|l| std::cmp::Reverse(l.at));
    Ok(out)
}

/// 지금 답하고 있는 방의 대화 (할 일 방 · 자유 대화). 승인을 기다리는 방은 승인 줄이 따로 있어 뺀다.
pub async fn chatting(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Live>> {
    let default = ctx.config().default_workspace().to_string();
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| default.clone());
    let ids: Vec<String> = tting_task_manager_chat::engine(ctx)
        .processes()
        .into_iter()
        .filter(|p| p.kind == "app" && p.busy && p.approvals.is_empty())
        .map(|p| p.session)
        .collect();
    let key = ids.clone();
    let sessions = ctx
        .app_sqlite()?
        .read(move |c| session_rows(c, &key))
        .await?;
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let s = sessions.get(&id)?;
            (s.workspace.as_deref().unwrap_or(&default) == ws).then(|| Live {
                task_ref: s.task.as_deref().map(to_ref),
                title: s.title.clone(),
                project: s.project.clone(),
                kind: Kind::Working,
                at: s.last_at,
                since: Some(s.last_at),
                model: s.model.clone(),
                run: None,
                session: Some(id),
                approval: None,
                waiting: false,
            })
        })
        .collect())
}

/// 안 읽은 답이 있는 할 일 대화 (`tting_task_manager_chat::store::unseen_answers`). 지금 답하고 있는 방은 「작업 중」이나 승인 줄이 말한다.
async fn answered(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Live>> {
    let default = ctx.config().default_workspace().to_string();
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| default.clone());
    let busy: HashSet<String> = tting_task_manager_chat::engine(ctx)
        .processes()
        .into_iter()
        .filter(|p| p.busy)
        .map(|p| p.session)
        .collect();
    let (unseen, sessions) = ctx
        .app_sqlite()?
        .read(|c| {
            let unseen = tting_task_manager_chat::store::unseen_answers(c)?;
            let ids: Vec<String> = unseen.iter().map(|(id, _)| id.clone()).collect();
            Ok((unseen, session_rows(c, &ids)?))
        })
        .await?;
    Ok(answered_rows(unseen, &sessions, &busy)
        .into_iter()
        .filter(|l| {
            l.session
                .as_ref()
                .and_then(|id| sessions.get(id))
                .is_some_and(|s| s.workspace.as_deref().unwrap_or(&default) == ws)
        })
        .collect())
}

fn answered_rows(
    unseen: Vec<(String, DateTime<Utc>)>,
    sessions: &HashMap<String, SessionInfo>,
    busy: &HashSet<String>,
) -> Vec<Live> {
    unseen
        .into_iter()
        .filter(|(id, _)| !busy.contains(id))
        .filter_map(|(id, at)| {
            let s = sessions.get(&id)?;
            Some(Live {
                task_ref: s.task.as_deref().map(to_ref),
                title: s.title.clone(),
                project: s.project.clone(),
                kind: Kind::Answered,
                at,
                since: None,
                model: s.model.clone(),
                run: None,
                session: Some(id),
                approval: None,
                waiting: false,
            })
        })
        .collect()
}

/// 지금 도는 예약 프롬프트 작업 (마지막 회차가 `running`): `{ id, title, model, at }`.
pub async fn running_jobs(ctx: &Arc<Ctx>) -> AppResult<Vec<Value>> {
    let jobs = crate::jobs::list(ctx).await?;
    Ok(jobs
        .iter()
        .filter(|j| j["last"]["state"] == "running")
        .map(|j| json!({"id": j["id"], "title": j["title"], "model": j["model"], "at": j["last"]["started_at"]}))
        .collect())
}

/// 가장 가까운 다음 예약 (예약 Run · 예약 프롬프트 작업): `{ kind, title, at }`.
pub async fn next_scheduled(ctx: &Arc<Ctx>) -> AppResult<Option<Value>> {
    let mut all: Vec<(&str, Value)> = Vec::new();
    for s in crate::schedules::list(ctx).await? {
        all.push(("schedule", s.view()));
    }
    for j in crate::jobs::list(ctx).await? {
        all.push(("job", j));
    }
    Ok(soonest(all))
}

fn soonest(all: Vec<(&str, Value)>) -> Option<Value> {
    all.into_iter()
        .filter_map(|(kind, v)| {
            let at: DateTime<Utc> = serde_json::from_value(v["next_at"].clone()).ok()?;
            Some((at, json!({"kind": kind, "title": v["title"], "at": at})))
        })
        .min_by_key(|(at, _)| *at)
        .map(|(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(task: &str, kind: Kind, mins: i64, run: &str) -> Live {
        Live {
            task_ref: Some(task.into()),
            title: None,
            project: None,
            kind,
            at: DateTime::from_timestamp(1_700_000_000 + mins * 60, 0).unwrap(),
            since: None,
            model: None,
            run: Some(run.into()),
            session: None,
            approval: None,
            waiting: false,
        }
    }

    #[test]
    fn a_run_is_marked_the_same_way_its_notice_is() {
        let of = |state, what, pending| Kind::of_run(state, what, pending, false);
        assert_eq!(of("waiting", Some("answer"), false), Some(Kind::Question));
        assert_eq!(of("waiting", Some("draft"), false), Some(Kind::Result));
        assert_eq!(of("done", None, true), Some(Kind::Result));
        assert_eq!(of("planning", None, false), Some(Kind::Working));
        assert_eq!(of("done", None, false), None);
        assert_eq!(
            Kind::of_run("working", None, false, true),
            Some(Kind::Approval)
        );
    }

    #[test]
    fn one_line_per_task_with_the_most_urgent_kind_and_latest_time() {
        let out = arrange(vec![
            l("#A", Kind::Working, 10, "R1"),
            l("#A", Kind::Approval, 1, "R2"),
            l("#B", Kind::Result, 5, "R3"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].kind, Kind::Approval);
        assert_eq!(out[0].run.as_deref(), Some("R2"));
        assert_eq!(out[0].at, l("", Kind::Working, 10, "").at);
        assert_eq!(out[1].kind, Kind::Result);
    }

    /// 안 읽은 답은 도는 Run 보다 급하고, 내 답을 기다리는 Run(결과 확인 · 질문 · 승인)보다는 덜 급하다.
    #[test]
    fn an_unseen_answer_outranks_working_and_yields_to_what_waits_for_me() {
        assert!(Kind::Working < Kind::Answered && Kind::Answered < Kind::Result);
        let mut chat = l("#A", Kind::Answered, 3, "");
        (chat.run, chat.session) = (None, Some("S1".into()));
        let out = arrange(vec![l("#A", Kind::Working, 10, "R1"), chat.clone()]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, Kind::Answered);
        assert_eq!(out[0].session.as_deref(), Some("S1"));
        let out = arrange(vec![chat, l("#A", Kind::Result, 1, "R2")]);
        assert_eq!(out[0].kind, Kind::Result);
        assert_eq!(out[0].run.as_deref(), Some("R2"));
    }

    /// 지금 답하고 있는 방은 「작업 중」이 말하므로 뺀다.
    #[test]
    fn a_room_that_is_answering_has_no_unseen_answer_row() {
        let at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let info = |task: &str| SessionInfo {
            task: Some(task.into()),
            title: Some("정산 보고서".into()),
            project: None,
            workspace: None,
            run: None,
            model: Some("claude-opus-5-5".into()),
            last_at: at,
        };
        let sessions: HashMap<String, SessionInfo> = [
            ("S1".to_string(), info("T1")),
            ("S2".to_string(), info("T2")),
        ]
        .into();
        let unseen: Vec<(String, DateTime<Utc>)> =
            ["S1", "S2"].map(|id| (id.to_string(), at)).to_vec();
        let busy: HashSet<String> = ["S2".to_string()].into();
        let out = answered_rows(unseen, &sessions, &busy);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, Kind::Answered);
        assert_eq!(out[0].task_ref.as_deref(), Some("#T1"));
        assert_eq!(out[0].session.as_deref(), Some("S1"));
        assert_eq!(out[0].at, at);
        assert!(out[0].run.is_none() && out[0].since.is_none());
    }

    #[test]
    fn next_schedule_is_the_soonest_enabled_one() {
        let job = |title: &str, next: Value| json!({"title": title, "next_at": next});
        let next = soonest(vec![
            ("job", job("weekly", json!("2026-12-21T00:00:00Z"))),
            ("schedule", job("daily", json!("2026-12-16T00:30:00Z"))),
            ("job", job("off", Value::Null)),
        ])
        .unwrap();
        assert_eq!(next["title"], "daily");
        assert_eq!(next["kind"], "schedule");
        assert!(soonest(vec![("job", job("off", Value::Null))]).is_none());
    }
}
