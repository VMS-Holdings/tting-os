//! 지금 도는 Run 과 내 답을 기다리는 것(도구 승인 · 질문 · 결과 확인), 대화에 와 있는 안 읽은 답과 끊긴 답, 끝난 일.
//! `runs.live` 는 할 일(없으면 대화)마다 한 줄, `entries` · `interrupted` · `ended` 는 Run · 승인 · 대화마다 한 줄(진행 중인 작업 · 작업 현황).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_db::rusqlite::types::Value as SqlValue;
use tting_task_manager_db::rusqlite::{Connection, params_from_iter};
use tting_task_manager_db::{Json, Ms, RowExt, all};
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
    /// 대화에 안 읽은 답이 있다. 방을 열면(`chat.seen`) 사라진다. `runs.live` 에만 나온다
    Answered,
    /// 앱이 꺼져 답이 끊긴 채로 있다. 다시 답하게 하거나 그대로 두면 사라진다
    Interrupted,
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

    /// 화면이 할 일을 「검토」에 둘지. 저장된 상태는 바꾸지 않는다.
    fn to_review(self) -> bool {
        matches!(self, Self::Approval | Self::Result)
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

/// `runs.live` 한 줄. `review` · `working` 은 합치기 전의 줄로 정한다: 더 급한 질문이 `kind` 를 차지해도 기다리는 결과와 도는 Run 이 남는다.
#[derive(Debug, Serialize)]
struct Line {
    #[serde(flatten)]
    live: Live,
    review: bool,
    /// 이 할 일(없으면 대화)에 지금 도는 Run 이나 답하는 대화가 있다 (side navigation 의 도는 표시)
    working: bool,
}

fn lines(rows: Vec<Live>) -> Vec<Line> {
    let review: HashSet<String> = rows
        .iter()
        .filter(|l| l.kind.to_review())
        .filter_map(|l| l.task_ref.clone())
        .collect();
    let key = |l: &Live| l.task_ref.clone().or_else(|| l.session.clone());
    let working: HashSet<Option<String>> = rows
        .iter()
        .filter(|l| l.kind == Kind::Working)
        .map(key)
        .collect();
    arrange(rows)
        .into_iter()
        .map(|live| Line {
            review: live.task_ref.as_ref().is_some_and(|r| review.contains(r)),
            working: working.contains(&key(&live)),
            live,
        })
        .collect()
}

fn run_rows(c: &Connection, ws: &str) -> AppResult<Vec<Live>> {
    all(
        c,
        "SELECT r.id, r.task_id, r.session_id, r.state, r.pending_result, r.updated_at, i.title, i.project, r.started_at, r.model, r.waiting_for
         FROM runs r JOIN items i ON i.id = r.task_id
         WHERE r.deleted_at IS NULL AND (r.state IN ('queued','planning','working','waiting') OR r.pending_result = 1)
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
             LEFT JOIN runs ru ON ru.session_id = s.id AND ru.deleted_at IS NULL
             LEFT JOIN items i ON i.id = COALESCE(s.task_id, ru.task_id)
             WHERE s.deleted_at IS NULL AND s.id IN ({marks})"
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

/// `runs.live`: 답하고 있는 대화도 그 할 일이 도는 중인 것으로 치고, 안 읽은 답과 끊긴 답도 한 줄이다.
pub(crate) async fn live(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let mut all = rows(ctx, workspace.clone()).await?;
    all.extend(chatting(ctx, workspace.clone()).await?);
    all.extend(answered(ctx, workspace.clone()).await?);
    all.extend(interrupted(ctx, workspace).await?);
    Ok(json!({ "items": lines(all) }))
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

/// 안 읽은 답이 있는 대화 (`tting_task_manager_chat::store::unseen_answers`). 지금 답하고 있는 방은 「작업 중」이나 승인 줄이 말한다.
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
    let mut rows = answered_rows(unseen, &sessions, &busy);
    rows.retain(|l| in_workspace(l, &sessions, &ws, &default));
    Ok(rows)
}

fn in_workspace(
    l: &Live,
    sessions: &HashMap<String, SessionInfo>,
    ws: &str,
    default: &str,
) -> bool {
    l.session
        .as_ref()
        .and_then(|id| sessions.get(id))
        .is_some_and(|s| s.workspace.as_deref().unwrap_or(default) == ws)
}

pub async fn interrupted(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Live>> {
    let default = ctx.config().default_workspace().to_string();
    let ws = workspace
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| default.clone());
    let (cut, sessions) = ctx
        .app_sqlite()?
        .read(|c| {
            let cut = tting_task_manager_chat::store::interrupted_rooms(c)?;
            let ids: Vec<String> = cut.iter().map(|(id, _)| id.clone()).collect();
            Ok((cut, session_rows(c, &ids)?))
        })
        .await?;
    let mut rows = answered_rows(cut, &sessions, &HashSet::new());
    for l in &mut rows {
        l.kind = Kind::Interrupted;
    }
    rows.retain(|l| in_workspace(l, &sessions, &ws, &default));
    Ok(rows)
}

/// 끝난 일 한 줄 (작업 현황). `failed` 는 오류로 끝난 것이다.
#[derive(Debug)]
pub struct Ended {
    pub live: Live,
    pub job: Option<String>,
    pub failed: bool,
    pub seen: bool,
    pub error: Option<String>,
}

/// `since` 뒤에 끝난 Run · 대화의 답 · 예약 프롬프트 작업. 읽지 않은 답은 그 전에 끝났어도 넣는다.
/// 결과를 확인해야 하는 Run 은 살아 있는 줄(`entries`)이 말한다.
pub async fn ended(
    ctx: &Arc<Ctx>,
    workspace: Option<String>,
    since: DateTime<Utc>,
) -> AppResult<Vec<Ended>> {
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
    let w = ws.clone();
    let (mut out, answers, sessions, jobs) = ctx
        .app_sqlite()?
        .read(move |c| {
            let answers = tting_task_manager_chat::store::answers_since(c, since)?;
            let ids: Vec<String> = answers.iter().map(|a| a.session.clone()).collect();
            Ok((
                ended_runs(c, &w, since)?,
                answers,
                session_rows(c, &ids)?,
                ended_jobs(c, since)?,
            ))
        })
        .await?;
    for a in answers {
        let row = answered_rows(vec![(a.session, a.at)], &sessions, &busy);
        out.extend(
            row.into_iter()
                .filter(|l| in_workspace(l, &sessions, &ws, &default))
                .map(|live| Ended {
                    live,
                    job: None,
                    failed: a.failed,
                    seen: a.seen,
                    error: a.error.clone(),
                }),
        );
    }
    out.extend(jobs);
    Ok(out)
}

fn ended_runs(c: &Connection, ws: &str, since: DateTime<Utc>) -> AppResult<Vec<Ended>> {
    all(
        c,
        "SELECT r.id, r.task_id, r.session_id, r.state, r.last_error, r.finished_at, r.model, i.title, i.project,
                r.seen_at IS NOT NULL AND r.seen_at >= r.finished_at AS seen
         FROM runs r JOIN items i ON i.id = r.task_id
         WHERE r.deleted_at IS NULL AND r.state IN ('done','failed','stopped') AND r.pending_result = 0 AND r.finished_at >= ?2
           AND i.invalid_at IS NULL AND i.workspace = ?1",
        tting_task_manager_db::rusqlite::params![ws, Ms(since)],
        |r| {
            let state: String = r.get("state")?;
            let error: Option<String> = r.get("last_error")?;
            Ok(Ended {
                live: Live {
                    task_ref: Some(to_ref(&r.get::<_, String>("task_id")?)),
                    title: r.get("title")?,
                    project: r.get("project")?,
                    kind: Kind::Answered,
                    at: r.time("finished_at")?,
                    since: None,
                    model: r.get("model")?,
                    run: Some(r.get("id")?),
                    session: r.get("session_id")?,
                    approval: None,
                    waiting: false,
                },
                job: None,
                failed: state == "failed" || (state == "stopped" && error.is_some()),
                // 내가 멈춘 Run 은 이미 아는 것이다
                seen: r.get::<_, bool>("seen")? || (state == "stopped" && error.is_none()),
                error,
            })
        },
    )
}

fn ended_jobs(c: &Connection, since: DateTime<Utc>) -> AppResult<Vec<Ended>> {
    all(
        c,
        "SELECT r.id, r.state, r.error, r.finished_at, r.seen_at IS NOT NULL AS seen, j.title, j.model
         FROM batch_job_runs r JOIN batch_jobs j ON j.id = r.job_id
         WHERE r.state IN ('done','failed') AND r.finished_at >= ?1",
        [Ms(since)],
        |r| {
            Ok(Ended {
                live: Live {
                    task_ref: None,
                    title: r.get("title")?,
                    project: None,
                    kind: Kind::Answered,
                    at: r.time("finished_at")?,
                    since: None,
                    model: r.get("model")?,
                    run: None,
                    session: None,
                    approval: None,
                    waiting: false,
                },
                job: Some(r.get("id")?),
                failed: r.get::<_, String>("state")? == "failed",
                seen: r.get("seen")?,
                error: r.get("error")?,
            })
        },
    )
}

/// 작업 현황의 줄에 붙는 것.
#[derive(Debug, Clone, Default)]
pub struct Detail {
    /// 지금 하는 일이나 기다리는 까닭 한 줄
    pub now: Option<String>,
    pub output: Option<String>,
    pub parent: Option<String>,
}

const NOW_CHARS: usize = 160;

/// 줄마다의 `Detail` (같은 순서).
pub async fn details(ctx: &Arc<Ctx>, rows: &[&Live]) -> AppResult<Vec<Detail>> {
    let sessions: Vec<String> = rows.iter().filter_map(|l| l.session.clone()).collect();
    let runs: Vec<String> = rows.iter().filter_map(|l| l.run.clone()).collect();
    let working: Vec<String> = rows
        .iter()
        .filter(|l| l.kind == Kind::Working)
        .filter_map(|l| l.session.clone())
        .collect();
    type Asked = (Option<String>, Option<String>);
    let (steps, files, parents, asked) = ctx
        .app_sqlite()?
        .read(move |c| {
            let parents: Vec<(String, String)> = all(
                c,
                "SELECT id, parent_session_id FROM chat_sessions
                 WHERE parent_session_id IS NOT NULL AND id IN (SELECT value FROM json_each(?1))",
                [Json(&sessions)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let asked: Vec<(String, Asked)> = all(
                c,
                "SELECT id, questions ->> '$[0].question', summary FROM runs WHERE deleted_at IS NULL AND id IN (SELECT value FROM json_each(?1))",
                [Json(&runs)],
                |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))),
            )?;
            Ok((
                tting_task_manager_chat::store::last_steps(c, &working)?,
                tting_task_manager_chat::made_files::latest_names(c, &sessions)?,
                parents.into_iter().collect::<HashMap<_, _>>(),
                asked.into_iter().collect::<HashMap<_, _>>(),
            ))
        })
        .await?;
    Ok(rows
        .iter()
        .map(|l| {
            let session = l.session.as_ref();
            let of_run = l.run.as_ref().and_then(|r| asked.get(r));
            let now = match l.kind {
                Kind::Working => session.and_then(|s| steps.get(s)).cloned(),
                Kind::Approval => l.approval.as_ref().and_then(|a| {
                    let text = a["description"].as_str().filter(|d| !d.trim().is_empty());
                    text.or(a["tool"].as_str()).map(str::to_owned)
                }),
                Kind::Question => of_run.and_then(|(q, _)| q.clone()),
                Kind::Result => of_run.and_then(|(_, s)| s.clone()),
                Kind::Answered | Kind::Interrupted => None,
            };
            Detail {
                now: now.map(|n| tting_task_manager_base::text::clip(&n, NOW_CHARS)),
                output: session.and_then(|s| files.get(s)).cloned(),
                parent: session.and_then(|s| parents.get(s)).cloned(),
            }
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

    /// 승인 · 결과 확인은 검토로 보이고, 질문은 자리를 바꾸지 않는다. 같은 할 일의 질문에 가려진 결과도 검토다.
    #[test]
    fn what_waits_for_my_approval_or_check_is_shown_in_review() {
        let mut free = l("", Kind::Approval, 1, "");
        (free.task_ref, free.session) = (None, Some("S1".into()));
        let out = lines(vec![
            l("#A", Kind::Approval, 1, "R1"),
            l("#A", Kind::Working, 2, "R2"),
            l("#B", Kind::Question, 3, "R3"),
            l("#B", Kind::Result, 4, "R4"),
            l("#C", Kind::Question, 5, "R5"),
            l("#D", Kind::Working, 6, "R6"),
            l("#E", Kind::Answered, 7, "R7"),
            free,
        ]);
        let of = |t: &str| {
            let x = out.iter().find(|x| x.live.task_ref.as_deref() == Some(t));
            x.map(|x| (x.live.kind, x.review)).unwrap()
        };
        assert_eq!(of("#A"), (Kind::Approval, true));
        assert_eq!(of("#B"), (Kind::Question, true));
        assert_eq!(of("#C"), (Kind::Question, false));
        assert_eq!(of("#D"), (Kind::Working, false));
        assert_eq!(of("#E"), (Kind::Answered, false));
        let chat = out.iter().find(|x| x.live.task_ref.is_none()).unwrap();
        assert!(!chat.review, "할 일이 아닌 대화는 칸이 없다");
        let v = serde_json::to_value(&out[0]).unwrap();
        assert!(v["review"].is_boolean() && v["kind"].is_string() && v.get("live").is_none());
        assert!(v["working"].is_boolean());
    }

    /// 더 급한 표시에 가려져도 도는 Run · 답하는 대화가 있으면 `working` 이다. 다른 할 일 · 다른 대화의 것은 섞이지 않는다.
    #[test]
    fn a_line_says_whether_something_under_it_is_still_working() {
        let free = |session: &str, kind| {
            let mut x = l("", kind, 1, "");
            (x.task_ref, x.run, x.session) = (None, None, Some(session.into()));
            x
        };
        let out = lines(vec![
            l("#A", Kind::Approval, 1, "R1"),
            l("#A", Kind::Working, 2, "R2"),
            l("#B", Kind::Question, 3, "R3"),
            l("#C", Kind::Working, 4, "R4"),
            free("S1", Kind::Working),
            free("S2", Kind::Answered),
        ]);
        let of = |t: &str| {
            let x = out.iter().find(|x| {
                x.live.task_ref.as_deref() == Some(t) || x.live.session.as_deref() == Some(t)
            });
            x.map(|x| (x.live.kind, x.working)).unwrap()
        };
        assert_eq!(of("#A"), (Kind::Approval, true));
        assert_eq!(of("#B"), (Kind::Question, false));
        assert_eq!(of("#C"), (Kind::Working, true));
        assert_eq!(of("S1"), (Kind::Working, true));
        assert_eq!(of("S2"), (Kind::Answered, false));
    }

    /// 안 읽은 답은 도는 Run 보다 급하고, 내 답을 기다리는 Run(결과 확인 · 질문 · 승인)보다는 덜 급하다.
    #[test]
    fn an_unseen_answer_outranks_working_and_yields_to_what_waits_for_me() {
        assert!(Kind::Working < Kind::Answered && Kind::Answered < Kind::Interrupted);
        assert!(Kind::Interrupted < Kind::Result);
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
