//! `app.live` — heading 「진행 중인 작업」: 지금 돌고 있거나 내 답을 기다리는 것을 한 목록으로.
//! Run · 승인 · 답하고 있는 대화(고른 workspace) + 수집 · 예약 프롬프트 작업 · Marketplace 실행(앱 전체), 그리고 다음 예약.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_runs::{Live, LiveKind};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

const MEMORY_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Deserialize, Default)]
struct LiveArgs {
    workspace: Option<String>,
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

fn run_item(l: &Live) -> Value {
    let working = l.kind == LiveKind::Working;
    let route = room_of(l);
    json!({
        "kind": "run",
        "state": l.kind,
        "title": l.title,
        "model": l.model,
        "at": if working { l.since.unwrap_or(l.at) } else { l.at },
        "run": l.run,
        "route": route,
    })
}

/// 답하고 있는 방의 대화: 새 할 일의 첫 메시지도 여기 뜬다.
fn chat_item(l: &Live) -> Value {
    json!({
        "kind": "chat",
        "state": "working",
        "title": l.title,
        "model": l.model,
        "at": l.at,
        "run": null,
        "route": room_of(l),
    })
}

fn job_item(kind: &str, title: &Value, v: &Value, route: Value) -> Value {
    json!({"kind": kind, "state": "working", "title": title, "model": v["model"], "at": v["at"], "run": null, "route": route})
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

fn newest_first(items: &mut [Value]) {
    items.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
}

pub(crate) async fn live(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let mut items: Vec<Value> = tting_task_manager_runs::live_entries(ctx, workspace.clone())
        .await?
        .iter()
        .map(run_item)
        .collect();
    items.extend(
        tting_task_manager_runs::live_chats(ctx, workspace)
            .await?
            .iter()
            .map(chat_item),
    );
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
    newest_first(&mut items);
    Ok(json!({"items": items, "next": tting_task_manager_runs::next_scheduled(ctx).await?}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "app.live", |c, a: LiveArgs| async move {
        live(&c, a.workspace).await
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
    fn a_working_run_counts_from_its_start_and_opens_its_room() {
        let v = run_item(&live_of(LiveKind::Working, Some("#T1")));
        assert_eq!(v["state"], "working");
        assert_eq!(v["at"], json!(at(0)));
        assert_eq!(
            v["route"],
            json!({"screen": "rooms", "task": "#T1", "run": "R1"})
        );
    }

    #[test]
    fn a_waiting_item_counts_from_when_it_started_waiting() {
        let v = run_item(&live_of(LiveKind::Result, Some("#T1")));
        assert_eq!(v["at"], json!(at(30)));
        let free = run_item(&live_of(LiveKind::Approval, None));
        assert_eq!(free["route"], json!({"screen": "chats", "session": "S1"}));
    }

    #[test]
    fn a_chat_that_is_answering_is_a_working_row_that_opens_its_room() {
        let mut l = live_of(LiveKind::Working, Some("#T1"));
        l.run = None;
        let v = chat_item(&l);
        assert_eq!(v["kind"], "chat");
        assert_eq!(v["state"], "working");
        assert!(v["run"].is_null());
        assert_eq!(v["route"], json!({"screen": "rooms", "task": "#T1"}));
        l.task_ref = None;
        assert_eq!(
            chat_item(&l)["route"],
            json!({"screen": "chats", "session": "S1"})
        );
    }

    #[test]
    fn app_wide_jobs_are_working_rows_and_the_list_is_newest_first() {
        let c = json!({"source": "notion", "account": "work", "at": at(5)});
        let mut items = vec![
            run_item(&live_of(LiveKind::Working, Some("#T1"))),
            job_item("collect", &c["source"], &c, json!({"screen": "graph"})),
        ];
        newest_first(&mut items);
        assert_eq!(items[0]["kind"], "collect");
        assert_eq!(items[0]["state"], "working");
        assert_eq!(items[0]["title"], "notion");
        assert!(items[0]["run"].is_null());
    }
}
