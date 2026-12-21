//! `app.live` — 진행 중인 작업(heading)과 작업 현황: 내 답을 기다리는 것 · 끊긴 것 · 끝난 일 · 돌고 있는 것을 급한 순으로 한 목록에.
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

type Row = (Group, Value);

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
    (group, v)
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
    let (_, mut v) = item(kind, json!(state), group, &e.live, d);
    v["finished_at"] = json!(e.live.at);
    v["job"] = json!(e.job);
    if e.failed {
        v["now"] = json!(e.error);
    }
    if e.job.is_some() {
        v["route"] = json!({"screen": "trigger", "tab": "scheduler"});
    }
    (group, v)
}

fn job_item(kind: &str, title: &Value, v: &Value, route: Value) -> Row {
    let row = json!({
        "kind": kind, "state": "working", "group": Group::Working, "title": title, "model": v["model"], "at": v["at"],
        "run": null, "session": null, "job": null, "parent": null, "now": null, "output": null, "finished_at": null,
        "route": route,
    });
    (Group::Working, row)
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

/// 급한 묶음부터, 묶음 안에서는 새것부터.
fn urgent_first(items: &mut [Row]) {
    items.sort_by(|(ga, a), (gb, b)| {
        ga.cmp(gb)
            .then_with(|| b["at"].as_str().cmp(&a["at"].as_str()))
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
    urgent_first(&mut items);
    let items: Vec<Value> = items.into_iter().map(|(_, v)| v).collect();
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
        .1;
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
        .1;
        assert_eq!(v["at"], json!(at(30)));
        let free = run_item(&live_of(LiveKind::Approval, None), LiveDetail::default()).1;
        assert_eq!(free["route"], json!({"screen": "chats", "session": "S1"}));
    }

    #[test]
    fn a_chat_that_is_answering_is_a_working_row_that_opens_its_room() {
        let mut l = live_of(LiveKind::Working, Some("#T1"));
        l.run = None;
        let v = chat_item(&l, LiveDetail::default()).1;
        assert_eq!(v["kind"], "chat");
        assert_eq!(v["state"], "working");
        assert!(v["run"].is_null());
        assert_eq!(v["route"], json!({"screen": "rooms", "task": "#T1"}));
        l.task_ref = None;
        assert_eq!(
            chat_item(&l, LiveDetail::default()).1["route"],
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
            .map(|(_, v)| v["group"].as_str().unwrap())
            .collect();
        assert_eq!(groups, ["mine", "broken", "working", "working"]);
        assert_eq!(items[2].1["kind"], "collect");
        assert_eq!(items[2].1["title"], "notion");
        assert!(items[2].1["run"].is_null());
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
        let (group, v) = row(true, false);
        assert_eq!(group, Group::Broken);
        assert_eq!(v["state"], "failed");
        assert_eq!(v["now"], "worktree conflict");
        assert_eq!(v["finished_at"], json!(at(30)));
        assert_eq!(row(false, false).0, Group::Done);
        assert_eq!(row(false, true).0, Group::Seen);
    }
}
