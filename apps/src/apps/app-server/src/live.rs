//! `app.live` — 진행 중인 작업(heading)과 작업 현황: 내 답을 기다리는 것 · 끊긴 것 · 끝난 일 · 돌고 있는 것을 급한 순으로 한 목록에.
//! 내 차례는 오늘 화면의 「내 차례」와 같은 것을 센다: Run · 승인에 끝낼지 묻는 할 일 · 초안 · 받은 요청 · 확인할 지식까지.
//! Run · 승인 · 답하고 있는 대화(고른 workspace) + 수집 · 예약 프롬프트 작업 · Marketplace 실행(앱 전체), 그리고 다음 예약.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_runs::{Ended, Live, LiveDetail, LiveKind};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::today::{Turn, TurnKind, asked};

const MEMORY_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Deserialize, Default)]
struct LiveArgs {
    workspace: Option<String>,
    since: Option<NaiveDate>,
}

/// 그 Run · 승인이 있는 방 (할 일 방, 할 일이 없으면 그 대화).
pub(crate) fn room_of(l: &Live) -> Value {
    let mut route = json!({"screen": "rooms"});
    match (&l.task_ref, &l.session) {
        (Some(task), _) => route["task"] = json!(task),
        (None, Some(session)) => route = json!({"screen": "chats", "session": session}),
        _ => {}
    }
    if let (Some(run), Some(_)) = (&l.run, &l.task_ref) {
        route["run"] = json!(run);
    }
    route
}

/// 보지 않은 끝난 일을 작업 현황에 남겨 두는 기간
const UNSEEN_KEPT: chrono::Duration = chrono::Duration::days(7);
/// 오늘 화면이 한 번에 묻는 지식 충돌 수 (`toCheck`)
const CONFLICTS_ASKED: usize = 2;

/// 급한 순서의 묶음. 앞일수록 급하다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Group {
    Mine,
    Broken,
    Done,
    Working,
    Seen,
}

fn group_of(kind: LiveKind) -> Group {
    match kind {
        LiveKind::Approval | LiveKind::Question | LiveKind::Result => Group::Mine,
        LiveKind::Interrupted => Group::Broken,
        LiveKind::Answered => Group::Done,
        LiveKind::Working => Group::Working,
    }
}

struct Row {
    group: Group,
    /// 「내 차례」 안의 순서 (오늘 화면과 같다)
    turn: Option<TurnKind>,
    v: Value,
}

fn turn_of(kind: LiveKind) -> Option<TurnKind> {
    match kind {
        LiveKind::Approval => Some(TurnKind::Approval),
        LiveKind::Question => Some(TurnKind::Question),
        LiveKind::Result => Some(TurnKind::Result),
        LiveKind::Interrupted | LiveKind::Answered | LiveKind::Working => None,
    }
}

fn item(kind: &str, state: Value, group: Group, l: &Live, d: LiveDetail) -> Row {
    let working = l.kind == LiveKind::Working && kind == "run";
    let v = json!({
        "kind": kind,
        "state": state,
        "group": group,
        "title": l.title,
        "model": l.model,
        "at": if working { l.since.unwrap_or(l.at) } else { l.at },
        "run": l.run,
        "session": l.session,
        "job": null,
        "parent": d.parent,
        "now": d.now,
        "output": d.output,
        "finished_at": null,
        "route": room_of(l),
    });
    Row {
        group,
        turn: turn_of(l.kind),
        v,
    }
}

fn run_item(l: &Live, d: LiveDetail) -> Row {
    item("run", json!(l.kind), group_of(l.kind), l, d)
}

/// 답하고 있거나 끊긴 방의 대화: 새 할 일의 첫 메시지도 여기 뜬다.
fn chat_item(l: &Live, d: LiveDetail) -> Row {
    item("chat", json!(l.kind), group_of(l.kind), l, d)
}

fn ended_item(e: &Ended, d: LiveDetail) -> Row {
    let kind = match (&e.job, &e.live.run) {
        (Some(_), _) => "job",
        (None, Some(_)) => "run",
        (None, None) => "chat",
    };
    let group = match (e.seen, e.failed) {
        (true, _) => Group::Seen,
        (false, true) => Group::Broken,
        (false, false) => Group::Done,
    };
    let state = if e.failed { "failed" } else { "finished" };
    let Row { mut v, .. } = item(kind, json!(state), group, &e.live, d);
    v["finished_at"] = json!(e.live.at);
    v["job"] = json!(e.job);
    if e.failed {
        v["now"] = json!(e.error);
    }
    if e.job.is_some() {
        v["route"] = json!({"screen": "trigger", "tab": "scheduler"});
    }
    Row {
        group,
        turn: None,
        v,
    }
}

/// Run · 대화가 아닌 줄.
fn plain(kind: Value, state: &str, group: Group, title: Value, at: Value, route: Value) -> Row {
    let v = json!({
        "kind": kind, "state": state, "group": group, "title": title, "model": null, "at": at,
        "run": null, "session": null, "job": null, "parent": null, "now": null, "output": null, "finished_at": null,
        "route": route,
    });
    Row {
        group,
        turn: None,
        v,
    }
}

fn job_item(kind: &str, title: &Value, v: &Value, route: Value) -> Row {
    let mut row = plain(
        json!(kind),
        "working",
        Group::Working,
        title.clone(),
        v["at"].clone(),
        route,
    );
    row.v["model"] = v["model"].clone();
    row
}

/// 오늘 화면의 「내 차례」 한 줄. 화면이 같은 글을 만들도록 그 줄을 `turn` 에 싣는다.
fn turn_item(t: &Turn) -> Row {
    let mut row = plain(
        json!(t.kind),
        "asked",
        Group::Mine,
        json!(t.title),
        json!(t.at),
        t.route.clone(),
    );
    row.turn = Some(t.kind);
    row.v["turn"] = json!(t);
    row
}

/// 확인할 지식은 오늘 화면처럼 모두 합쳐 한 줄이다.
fn knowledge_item(pending: &Value) -> Option<Row> {
    let n = |k: &str| pending[k].as_array().map_or(0, Vec::len);
    let (candidates, conflicts) = (n("candidates"), n("conflicts").min(CONFLICTS_ASKED));
    if candidates + conflicts == 0 {
        return None;
    }
    let mut row = plain(
        json!("knowledge"),
        "asked",
        Group::Mine,
        Value::Null,
        Value::Null,
        json!({"screen": "today"}),
    );
    row.v["knowledge"] = json!({"candidates": candidates, "conflicts": conflicts});
    Some(row)
}

/// 기억을 못 읽으면 수집은 없는 것으로 본다.
async fn collecting(ctx: &Ctx) -> Vec<Value> {
    match ctx
        .call_rpc_within("memory.collecting", json!({}), MEMORY_TIMEOUT)
        .await
    {
        Ok(Some(v)) => v["items"].as_array().cloned().unwrap_or_default(),
        Ok(None) => Vec::new(),
        Err(e) => {
            tracing::debug!(error = %e, "memory.collecting failed");
            Vec::new()
        }
    }
}

/// 승인을 기다리는 Run 은 승인 줄 하나로 말한다.
fn one_line_per_ask(mut entries: Vec<Live>) -> Vec<Live> {
    let asking: HashSet<String> = entries
        .iter()
        .filter(|l| l.kind == LiveKind::Approval)
        .filter_map(|l| l.run.clone())
        .collect();
    entries.retain(|l| {
        l.kind != LiveKind::Working || !l.run.as_ref().is_some_and(|r| asking.contains(r))
    });
    entries
}

/// 급한 묶음부터. 내 차례는 오늘 화면의 순서(확인할 지식은 맨 끝), 그 안과 나머지 묶음은 새것부터.
fn urgent_first(items: &mut [Row]) {
    items.sort_by(|a, b| {
        let turn = |r: &Row| (r.turn.is_none(), r.turn);
        (a.group, turn(a))
            .cmp(&(b.group, turn(b)))
            .then_with(|| b.v["at"].as_str().cmp(&a.v["at"].as_str()))
    });
}

/// `since` 를 주면 그날부터 끝난 일과, 더 전에 끝났어도 아직 보지 않은 일도 넣는다 (작업 현황).
pub(crate) async fn live(
    ctx: &Arc<Ctx>,
    workspace: Option<String>,
    since: Option<NaiveDate>,
) -> AppResult<Value> {
    let entries =
        one_line_per_ask(tting_task_manager_runs::live_entries(ctx, workspace.clone()).await?);
    let in_workspace = workspace.clone();
    let mut chats = tting_task_manager_runs::live_chats(ctx, workspace.clone()).await?;
    chats.extend(tting_task_manager_runs::live_interrupted(ctx, workspace.clone()).await?);
    let ended = match since {
        Some(day) => {
            let from = tting_task_manager_base::time::day_range(day).0;
            let unseen = from.min(chrono::Utc::now() - UNSEEN_KEPT);
            let mut ended = tting_task_manager_runs::live_ended(ctx, workspace, unseen).await?;
            // 다시 답하고 있거나 끊긴 대화의 지난 답은 그 줄이 대신한다
            ended.retain(|e| {
                (!e.seen || e.live.at >= from)
                    && (e.live.run.is_some()
                        || e.job.is_some()
                        || !chats.iter().any(|c| c.session == e.live.session))
            });
            ended
        }
        None => Vec::new(),
    };
    let rows: Vec<&Live> = entries
        .iter()
        .chain(&chats)
        .chain(ended.iter().map(|e| &e.live))
        .collect();
    let mut details = tting_task_manager_runs::live_details(ctx, &rows)
        .await?
        .into_iter();
    let mut next = || details.next().unwrap_or_default();
    let mut items: Vec<Row> = Vec::with_capacity(rows.len());
    items.extend(entries.iter().map(|l| run_item(l, next())));
    items.extend(chats.iter().map(|l| chat_item(l, next())));
    items.extend(ended.iter().map(|e| ended_item(e, next())));
    for c in collecting(ctx).await {
        let title = if c["source"].is_null() {
            &c["account"]
        } else {
            &c["source"]
        };
        items.push(job_item("collect", title, &c, json!({"screen": "graph"})));
    }
    for j in tting_task_manager_runs::running_jobs(ctx).await? {
        items.push(job_item(
            "job",
            &j["title"],
            &j,
            json!({"screen": "trigger", "tab": "scheduler"}),
        ));
    }
    for m in tting_task_manager_market::running(ctx).await? {
        items.push(job_item(
            "market",
            &m["name"],
            &m,
            json!({"screen": "market", "tab": "mine"}),
        ));
    }
    items.extend(asked(ctx, in_workspace).await?.iter().map(turn_item));
    let pending = tting_task_manager_knowledge::memory::pending(ctx.app_sqlite()?).await?;
    items.extend(knowledge_item(&pending));
    urgent_first(&mut items);
    let items: Vec<Value> = items.into_iter().map(|r| r.v).collect();
    Ok(json!({"items": items, "next": tting_task_manager_runs::next_scheduled(ctx).await?}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "app.live", |c, a: LiveArgs| async move {
        live(&c, a.workspace, a.since).await
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn at(mins: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + mins * 60, 0).unwrap()
    }

    fn live_of(kind: LiveKind, task: Option<&str>) -> Live {
        Live {
            task_ref: task.map(String::from),
            title: Some("정산 보고서".into()),
            project: None,
            kind,
            at: at(30),
            since: Some(at(0)),
            model: Some("claude-opus-5-5".into()),
            run: Some("R1".into()),
            session: Some("S1".into()),
            approval: None,
            waiting: false,
        }
    }

    #[test]
    fn a_run_asking_for_approval_is_one_line() {
        let mut other = live_of(LiveKind::Working, Some("#T2"));
        other.run = Some("R2".into());
        let rows = one_line_per_ask(vec![
            live_of(LiveKind::Working, Some("#T1")),
            live_of(LiveKind::Approval, Some("#T1")),
            other,
        ]);
        let kinds: Vec<LiveKind> = rows.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [LiveKind::Approval, LiveKind::Working]);
        assert_eq!(rows[1].run.as_deref(), Some("R2"));
    }

    #[test]
    fn a_working_run_counts_from_its_start_and_opens_its_room() {
        let v = run_item(
            &live_of(LiveKind::Working, Some("#T1")),
            LiveDetail::default(),
        )
        .v;
        assert_eq!(v["state"], "working");
        assert_eq!(v["at"], json!(at(0)));
        assert_eq!(
            v["route"],
            json!({"screen": "rooms", "task": "#T1", "run": "R1"})
        );
    }

    #[test]
    fn a_waiting_item_counts_from_when_it_started_waiting() {
        let v = run_item(
            &live_of(LiveKind::Result, Some("#T1")),
            LiveDetail::default(),
        )
        .v;
        assert_eq!(v["at"], json!(at(30)));
        let free = run_item(&live_of(LiveKind::Approval, None), LiveDetail::default()).v;
        assert_eq!(free["route"], json!({"screen": "chats", "session": "S1"}));
    }

    #[test]
    fn a_chat_that_is_answering_is_a_working_row_that_opens_its_room() {
        let mut l = live_of(LiveKind::Working, Some("#T1"));
        l.run = None;
        let v = chat_item(&l, LiveDetail::default()).v;
        assert_eq!(v["kind"], "chat");
        assert_eq!(v["state"], "working");
        assert!(v["run"].is_null());
        assert_eq!(v["route"], json!({"screen": "rooms", "task": "#T1"}));
        l.task_ref = None;
        assert_eq!(
            chat_item(&l, LiveDetail::default()).v["route"],
            json!({"screen": "chats", "session": "S1"})
        );
    }

    #[test]
    fn what_waits_for_me_comes_first_and_app_wide_jobs_are_working_rows() {
        let c = json!({"source": "notion", "account": "work", "at": at(5)});
        let plain = |kind| run_item(&live_of(kind, Some("#T1")), LiveDetail::default());
        let mut items = vec![
            plain(LiveKind::Working),
            job_item("collect", &c["source"], &c, json!({"screen": "graph"})),
            plain(LiveKind::Interrupted),
            plain(LiveKind::Question),
        ];
        urgent_first(&mut items);
        let groups: Vec<_> = items
            .iter()
            .map(|r| r.v["group"].as_str().unwrap())
            .collect();
        assert_eq!(groups, ["mine", "broken", "working", "working"]);
        assert_eq!(items[2].v["kind"], "collect");
        assert_eq!(items[2].v["title"], "notion");
        assert!(items[2].v["run"].is_null());
    }

    #[test]
    fn an_ended_row_is_grouped_by_whether_i_saw_it() {
        let ended = |failed, seen| Ended {
            live: live_of(LiveKind::Answered, Some("#T1")),
            job: None,
            failed,
            seen,
            error: failed.then(|| "worktree conflict".into()),
        };
        let row = |failed, seen| ended_item(&ended(failed, seen), LiveDetail::default());
        let Row { group, v, .. } = row(true, false);
        assert_eq!(group, Group::Broken);
        assert_eq!(v["state"], "failed");
        assert_eq!(v["now"], "worktree conflict");
        assert_eq!(v["finished_at"], json!(at(30)));
        assert_eq!(row(false, false).group, Group::Done);
        assert_eq!(row(false, true).group, Group::Seen);
    }

    #[test]
    fn knowledge_to_check_is_one_row_that_counts_two_conflicts_at_most() {
        assert!(knowledge_item(&json!({"candidates": [], "conflicts": []})).is_none());
        let row = knowledge_item(&json!({"candidates": [1, 2, 3], "conflicts": [1, 2, 3]})).unwrap();
        assert_eq!(row.v["knowledge"], json!({"candidates": 3, "conflicts": 2}));
        let mut items = vec![row, run_item(&live_of(LiveKind::Result, None), LiveDetail::default())];
        urgent_first(&mut items);
        assert_eq!(items[1].v["kind"], "knowledge");
    }
}
