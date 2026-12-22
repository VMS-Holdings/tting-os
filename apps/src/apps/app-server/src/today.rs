//! 오늘 화면이 읽는 것: `app.my_turn`(내가 답해야 하는 것) · `app.agenda`(오늘 일정) · `app.setup`(처음 켰을 때의 「시작하기」).
//! 「내 차례」의 승인 · 질문 · 결과는 heading 「진행 중인 작업」(`app.live`)과 같은 줄에서, 나머지(`asked`)는 두 곳이 함께 쓴다.
//! 끝낼지 묻는 할 일 · 메일 초안 · 다시 로그인은 알림 저장소가 풀렸는지 보는 것과 같은 상태에서 만든다.
//! 할 일인지 정할 것은 Task MCP 가 받아 둔 것 가운데 AI 가 애매하다고 한 것이다.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_accounts::providers::Cap;
use tting_task_manager_app::tasks::Item;
use tting_task_manager_base::time::{day_range, today_kst};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, Person};
use tting_task_manager_outputs::{WaitingMail, WaitingMessage};
use tting_task_manager_runs::{Live, LiveKind};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

use crate::live::room_of;

const MEMORY_TIMEOUT: Duration = Duration::from_secs(2);
const SETUP_FILE: &str = "setup.json";
/// 일정 한 줄에 보이는 사람 수.
const PEOPLE_SHOWN: usize = 4;

#[derive(Deserialize, Default)]
struct TurnArgs {
    workspace: Option<String>,
}

/// 급한 순서.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TurnKind {
    Approval,
    Question,
    Result,
    Finish,
    Mail,
    /// 메신저로 보낼 글
    Message,
    Reauth,
    Request,
    Intake,
}

#[derive(Debug, Serialize)]
pub(crate) struct Turn {
    pub(crate) kind: TurnKind,
    /// 알림(`notices.subject`)과 같은 값. 받은 요청은 알림이 없어 `request:<id>`.
    subject: String,
    pub(crate) title: Option<String>,
    task: Option<String>,
    /// 승인할 도구 · 받는 사람 · 요청이 온 곳
    detail: Option<String>,
    /// 메일을 쓴 쪽: `app`(사람) · `agent` · `plugin:<id>`
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    /// 할 일인지 정할 글을 보낸 사람
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    uncertain: bool,
    /// 지난번에 보내지 못한 이유 `{message, key, vars}`
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
    pub(crate) at: Option<DateTime<Utc>>,
    pub(crate) route: Value,
}

impl Turn {
    fn new(kind: TurnKind, subject: String, title: Option<String>, route: Value) -> Self {
        Self {
            kind,
            subject,
            title,
            task: None,
            detail: None,
            author: None,
            from: None,
            uncertain: false,
            error: None,
            at: None,
            route,
        }
    }
}

fn live_turn(l: &Live) -> Option<Turn> {
    let run = l.run.as_deref().unwrap_or_default();
    let (kind, subject) = match l.kind {
        // 안 읽은 답은 내가 답할 것이 아니다 (할 일 줄의 표시로만 보인다)
        LiveKind::Working | LiveKind::Answered | LiveKind::Interrupted => return None,
        LiveKind::Approval => {
            let a = l.approval.as_ref()?;
            let (session, request) = (a["session"].as_str()?, a["request_id"].as_str()?);
            (TurnKind::Approval, format!("approval:{session}:{request}"))
        }
        LiveKind::Question => (TurnKind::Question, format!("run:{run}:waiting")),
        LiveKind::Result if l.waiting => (TurnKind::Result, format!("run:{run}:waiting")),
        LiveKind::Result => (TurnKind::Result, format!("run:{run}:result")),
    };
    let detail = l.approval.as_ref().and_then(|a| {
        let text = a["description"].as_str().filter(|d| !d.trim().is_empty());
        text.or(a["tool"].as_str()).map(String::from)
    });
    Some(Turn {
        task: l.task_ref.clone(),
        detail,
        at: Some(l.at),
        ..Turn::new(kind, subject, l.title.clone(), room_of(l))
    })
}

fn task_room(it: &Item) -> Value {
    json!({"screen": "rooms", "task": it.r#ref()})
}

fn finish_turn(it: &Item) -> Turn {
    let asked = it.meta["finish_ask"]["at"].as_str();
    let at = asked.and_then(|s| DateTime::parse_from_rfc3339(s).ok());
    Turn {
        task: Some(it.r#ref()),
        at: at.map(|t| t.to_utc()).or(it.updated_at),
        ..Turn::new(
            TurnKind::Finish,
            format!("task:{}:finish", it.id),
            it.title.clone(),
            task_room(it),
        )
    }
}

fn request_turn(it: &Item) -> Turn {
    Turn {
        task: Some(it.r#ref()),
        detail: Some(it.source.clone()),
        at: it.created_at.or(it.updated_at),
        ..Turn::new(
            TurnKind::Request,
            format!("request:{}", it.id),
            it.title.clone(),
            task_room(it),
        )
    }
}

fn mail_turn(m: WaitingMail) -> Turn {
    Turn {
        task: m
            .task_id
            .as_deref()
            .map(tting_task_manager_base::refs::to_ref),
        detail: Some(m.to.join(", ")).filter(|s| !s.is_empty()),
        author: Some(m.author),
        uncertain: m.uncertain,
        at: Some(m.created_at),
        ..Turn::new(
            TurnKind::Mail,
            format!("mail:{}", m.id),
            Some(m.subject).filter(|s| !s.trim().is_empty()),
            json!({"screen": "mail"}),
        )
    }
}

fn message_turn(m: WaitingMessage) -> Turn {
    Turn {
        task: m
            .task_id
            .as_deref()
            .map(tting_task_manager_base::refs::to_ref),
        detail: Some(m.room),
        uncertain: m.uncertain,
        error: m.error,
        at: Some(m.created_at),
        ..Turn::new(
            TurnKind::Message,
            format!("{}:{}", m.service, m.id),
            Some(m.text),
            tting_task_manager_outputs::message_route(&m.id),
        )
    }
}

fn intake_turn(r: tting_task_manager_task_mcp::Shown) -> Turn {
    Turn {
        detail: Some(r.source),
        from: r.from,
        at: Some(r.at),
        ..Turn::new(
            TurnKind::Intake,
            format!("intake:{}", r.id),
            Some(r.title),
            json!({"screen": "settings", "tab": "connections"}),
        )
    }
}

fn sort_turns(items: &mut [Turn]) {
    items.sort_by(|a, b| (a.kind, b.at).cmp(&(b.kind, a.at)));
}

async fn my_turn(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let mut items: Vec<Turn> = tting_task_manager_runs::live_entries(ctx, workspace.clone())
        .await?
        .iter()
        .filter_map(live_turn)
        .collect();
    items.extend(asked(ctx, workspace).await?);
    sort_turns(&mut items);
    Ok(json!({"items": items}))
}

/// Run · 승인 말고 나를 기다리는 것: 끝낼지 묻는 할 일 · 받은 요청 · 메일과 메신저 초안 · 다시 로그인 · 할 일인지 정할 것.
pub(crate) async fn asked(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Vec<Turn>> {
    let mut items = Vec::new();
    let asking = tting_task_manager_app::asking(ctx, workspace).await?;
    items.extend(asking.finish.iter().map(finish_turn));
    items.extend(asking.requests.iter().map(request_turn));
    let mails = tting_task_manager_outputs::waiting_mails(ctx).await?;
    items.extend(mails.into_iter().map(mail_turn));
    let messages = tting_task_manager_outputs::waiting_messages(ctx).await?;
    items.extend(messages.into_iter().map(message_turn));
    // 비밀 저장소를 못 읽어도 나머지 줄은 보인다
    let signed_out = tting_task_manager_accounts::signed_out(ctx)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "connections not read for my turn");
            Vec::new()
        });
    items.extend(signed_out.into_iter().map(|(key, provider, name)| Turn {
        detail: Some(provider),
        ..Turn::new(
            TurnKind::Reauth,
            tting_task_manager_accounts::reauth_subject(&key),
            Some(name),
            json!({"screen": "settings", "tab": "connections"}),
        )
    }));
    let unsure = tting_task_manager_task_mcp::unsure(ctx).await?;
    items.extend(unsure.into_iter().map(intake_turn));
    Ok(items)
}

/// 일정에 온 주소를 명부 이름으로. 나는 빼고, 명부에 없으면 주소의 앞부분.
fn people_of(attendees: &[String], roster: &[Person]) -> Vec<String> {
    let same = |p: &Person, mail: &str| {
        p.email
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case(mail))
    };
    let mut out: Vec<String> = Vec::new();
    for mail in attendees {
        let known = roster.iter().find(|p| same(p, mail));
        if known.is_some_and(|p| p.me) {
            continue;
        }
        let name = match known {
            Some(p) => p.name.clone().unwrap_or_else(|| p.handle.clone()),
            None => mail.split('@').next().unwrap_or(mail).to_string(),
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn agenda_item(e: &Value, roster: &[Person]) -> Value {
    let attendees: Vec<String> = serde_json::from_value(e["attendees"].clone()).unwrap_or_default();
    let people = people_of(&attendees, roster);
    json!({
        "title": e["title"],
        "start": e["start"],
        "end": e["end"],
        "all_day": e["all_day"],
        "location": e["location"],
        "calendar": e["calendar"],
        "url": e["url"],
        "people": people.iter().take(PEOPLE_SHOWN).collect::<Vec<_>>(),
        "more_people": people.len().saturating_sub(PEOPLE_SHOWN),
    })
}

fn has_calendar(cfg: &Config) -> bool {
    cfg.accounts
        .keys()
        .any(|a| tting_task_manager_accounts::caps_of(cfg, a).contains(&Cap::CalRead))
}

/// 수집해 둔 오늘 일정. 기억을 못 읽으면 `memory: false` 로 빈 목록.
async fn agenda(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let cfg = ctx.config();
    let day = today_kst();
    let (from, to) = day_range(day);
    let found = ctx
        .call_rpc_within(
            "memory.events",
            json!({"from": from, "to": to}),
            MEMORY_TIMEOUT,
        )
        .await;
    let (items, up) = match found {
        Ok(Some(v)) => (v["items"].as_array().cloned().unwrap_or_default(), true),
        Ok(None) => (Vec::new(), false),
        Err(e) => {
            tracing::warn!(error = %e, "memory.events failed");
            (Vec::new(), false)
        }
    };
    let items: Vec<Value> = items.iter().map(|e| agenda_item(e, &cfg.people)).collect();
    Ok(json!({"day": day, "items": items, "connected": has_calendar(&cfg), "memory": up}))
}

/// 「시작하기」를 연 때와 닫은 때 (`<data>/setup.json`). 파일이 없으면 처음 켠 적이 없는 것이다.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
struct SetupMark {
    opened_at: Option<DateTime<Utc>>,
    closed_at: Option<DateTime<Utc>>,
}

fn setup_file(ctx: &Ctx) -> PathBuf {
    ctx.paths.data_dir().join(SETUP_FILE)
}

fn read_mark(ctx: &Ctx) -> SetupMark {
    std::fs::read(setup_file(ctx))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_mark(ctx: &Ctx, m: &SetupMark) -> AppResult<()> {
    let file = setup_file(ctx);
    let body = serde_json::to_vec(m)?;
    std::fs::create_dir_all(ctx.paths.data_dir())
        .and_then(|_| std::fs::write(file, body))
        .map_err(AppError::internal)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Steps {
    connect: bool,
    model: bool,
    task: bool,
    folder: bool,
}

impl Steps {
    fn all(self) -> bool {
        self.connect && self.model && self.task && self.folder
    }
}

/// 할 일도 연결도 없을 때 열리고, 다 끝나거나 닫을 때까지 보인다. 열어야 하면 `true` 를 함께 준다.
fn setup_shown(mark: &SetupMark, s: Steps) -> (bool, bool) {
    if mark.closed_at.is_some() || s.all() {
        return (false, false);
    }
    let open_now = mark.opened_at.is_none() && !s.task && !s.connect;
    (mark.opened_at.is_some() || open_now, open_now)
}

async fn setup(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let cfg = ctx.config();
    let clis = tting_task_manager_chat::engine(ctx).accounts().clis().await;
    let signed_in = clis.iter().find(|c| c.signed_in);
    let installed: Vec<_> = clis.iter().filter(|c| c.installed).map(|c| c.id).collect();
    let desktop_only = clis.iter().filter(|c| !c.installed && c.desktop);
    let desktop: Vec<_> = desktop_only.map(|c| c.id).collect();
    let steps = Steps {
        connect: !cfg.connections.is_empty(),
        model: signed_in.is_some(),
        task: tting_task_manager_app::has_tasks(ctx).await?,
        folder: cfg.workspaces.iter().any(|w| !w.projects.is_empty()),
    };
    let mut mark = read_mark(ctx);
    let (show, open_now) = setup_shown(&mark, steps);
    if open_now {
        mark.opened_at = Some(Utc::now());
        write_mark(ctx, &mark)?;
    }
    let model = signed_in.map(|c| json!({"provider": c.id, "account": c.account}));
    Ok(json!({
        "show": show,
        "steps": {"connect": steps.connect, "model": steps.model, "task": steps.task, "folder": steps.folder},
        "model": model,
        "installed": installed,
        "desktop": desktop,
    }))
}

fn close_setup(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let mut mark = read_mark(ctx);
    if mark.closed_at.is_none() {
        mark.closed_at = Some(Utc::now());
        write_mark(ctx, &mark)?;
    }
    Ok(json!({"ok": true}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "app.my_turn", |c, a: TurnArgs| async move {
        my_turn(&c, a.workspace).await
    });
    r.handle(&ctx, "app.agenda", |c, _: NoArgs| async move {
        agenda(&c).await
    });
    r.handle(
        &ctx,
        "app.setup",
        |c, _: NoArgs| async move { setup(&c).await },
    );
    r.handle(&ctx, "app.setup_close", |c, _: NoArgs| async move {
        close_setup(&c)
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(mins: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + mins * 60, 0).unwrap()
    }

    fn live(kind: LiveKind, run: &str, mins: i64) -> Live {
        Live {
            task_ref: Some("#T1".into()),
            title: Some("정산 보고서".into()),
            project: None,
            kind,
            at: at(mins),
            since: Some(at(0)),
            model: None,
            run: Some(run.into()),
            session: Some("S1".into()),
            approval: (kind == LiveKind::Approval).then(|| {
                json!({"session": "S1", "request_id": "q7", "tool": "Bash", "description": "git push", "input": {}})
            }),
            waiting: false,
        }
    }

    /// heading 「진행 중인 작업」과 같은 줄에서, 도는 것만 빼고 알림과 같은 `subject` 로.
    #[test]
    fn waiting_runs_become_turns_with_the_notice_subject() {
        assert!(live_turn(&live(LiveKind::Working, "R1", 1)).is_none());
        assert!(live_turn(&live(LiveKind::Answered, "", 1)).is_none());
        let a = live_turn(&live(LiveKind::Approval, "R1", 2)).unwrap();
        assert_eq!(a.subject, "approval:S1:q7");
        assert_eq!(a.detail.as_deref(), Some("git push"));
        assert_eq!(
            a.route,
            json!({"screen": "rooms", "task": "#T1", "run": "R1"})
        );
        let q = live_turn(&live(LiveKind::Question, "R2", 3)).unwrap();
        assert_eq!(
            (q.kind, q.subject.as_str()),
            (TurnKind::Question, "run:R2:waiting")
        );
        let r = live_turn(&live(LiveKind::Result, "R3", 4)).unwrap();
        assert_eq!(
            (r.kind, r.subject.as_str()),
            (TurnKind::Result, "run:R3:result")
        );
        let draft = Live {
            waiting: true,
            ..live(LiveKind::Result, "R4", 5)
        };
        assert_eq!(live_turn(&draft).unwrap().subject, "run:R4:waiting");
        assert_eq!(r.task.as_deref(), Some("#T1"));
    }

    #[test]
    fn turns_sort_by_urgency_then_newest() {
        let mut items = vec![
            live_turn(&live(LiveKind::Result, "R3", 9)).unwrap(),
            live_turn(&live(LiveKind::Question, "R2", 1)).unwrap(),
            live_turn(&live(LiveKind::Question, "R4", 5)).unwrap(),
            live_turn(&live(LiveKind::Approval, "R1", 0)).unwrap(),
        ];
        sort_turns(&mut items);
        let order: Vec<&str> = items.iter().map(|t| t.subject.as_str()).collect();
        assert_eq!(
            order,
            [
                "approval:S1:q7",
                "run:R4:waiting",
                "run:R2:waiting",
                "run:R3:result"
            ]
        );
    }

    #[test]
    fn mail_rows_say_who_wrote_them_and_skip_empty_fields() {
        let t = mail_turn(WaitingMail {
            id: "O1".into(),
            subject: "Re: 견적".into(),
            to: vec!["Mina".into(), "sam@acme.example".into()],
            author: "agent".into(),
            task_id: None,
            uncertain: false,
            created_at: at(0),
        });
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["subject"], "mail:O1");
        assert_eq!(v["detail"], "Mina, sam@acme.example");
        assert_eq!(v["author"], "agent");
        assert!(v.get("uncertain").is_none());
        assert_eq!(v["route"], json!({"screen": "mail"}));
    }

    #[test]
    fn a_kakaotalk_message_shows_the_room_and_the_text() {
        let t = message_turn(WaitingMessage {
            id: "O2".into(),
            service: "kakaotalk".into(),
            room: "민지".into(),
            text: "내일 3시에 봐".into(),
            task_id: None,
            uncertain: true,
            error: None,
            created_at: at(0),
        });
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(
            (
                &v["kind"],
                &v["subject"],
                &v["title"],
                &v["detail"],
                &v["uncertain"]
            ),
            (
                &json!("message"),
                &json!("kakaotalk:O2"),
                &json!("내일 3시에 봐"),
                &json!("민지"),
                &json!(true)
            )
        );
        assert_eq!(v["route"], json!({"screen": "today", "key": "O2"}));
        assert!(v.get("error").is_none());
    }

    #[test]
    fn attendees_become_roster_names_without_me() {
        let person = |handle: &str, name: &str, mail: &str, me: bool| Person {
            handle: handle.into(),
            name: Some(name.into()),
            email: Some(mail.into()),
            me,
            ..Default::default()
        };
        let roster = [
            person("alex", "Alex", "alex@acme.example", true),
            person("sam", "Sam Carter", "Sam@acme.example", false),
        ];
        let mails: Vec<String> = [
            "alex@acme.example",
            "sam@acme.example",
            "guest@partner.example",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(people_of(&mails, &roster), ["Sam Carter", "guest"]);
        let e = json!({"title": "회의", "start": at(0), "attendees": mails});
        let v = agenda_item(&e, &roster);
        assert_eq!(v["people"], json!(["Sam Carter", "guest"]));
        assert_eq!(v["more_people"], 0);
    }

    const MAIL: &str = r#"{"to":[{"email":"mina@acme.example","name":"Mina"}],"cc":[],"bcc":[],"subject":"Re: 견적","body":"안녕하세요","reply_to":null,"in_reply_to":null,"references":[],"reply_ref":null,"attachments":[],"author":"agent"}"#;

    async fn seeded() -> (Arc<Ctx>, tting_task_manager_testkit::TestCtx) {
        let t = tting_task_manager_testkit::TestCtx::sqlite("{}").await;
        let ctx = t.ctx.clone();
        tting_task_manager_app::notices::install(&ctx);
        let sql = [
            "INSERT INTO items (id, kind, title, source, source_id, workspace, status, meta, created_at, updated_at) VALUES
               ('T1', 'task', '정산 보고서', 'manual', 'T1', 'default', 'in_progress', '{}', 1000, 1000),
               ('T2', 'task', '전환 픽셀 중복', 'manual', 'T2', 'default', 'in_review', '{\"finish_ask\":{\"run\":\"R9\",\"at\":\"2026-12-15T03:00:00Z\"}}', 1000, 2000),
               ('T3', 'task', '알림 봇 권한', 'slack', 'C1:9', 'default', 'todo', '{}', 3000, 3000),
               ('T4', 'task', '다른 workspace 요청', 'slack', 'C1:10', 'side', 'todo', '{}', 3000, 3000)",
            "INSERT INTO runs (id, task_id, state, pending_result, started_at, updated_at) VALUES
               ('R1', 'T1', 'working', 0, 1000, 4000),
               ('R2', 'T1', 'waiting', 0, 1000, 5000),
               ('R3', 'T1', 'done', 1, 1000, 6000)",
        ];
        ctx.app_sqlite()
            .unwrap()
            .write(move |tx| {
                for q in sql {
                    tting_task_manager_db::exec(tx, q, [])?;
                }
                tting_task_manager_db::exec(
                    tx,
                    "INSERT INTO outputs (id, target, kind, payload, state, idempotency_key, created_at) VALUES ('O1', 'mail', 'mail_send', ?1, 'held', 'k1', 7000)",
                    [MAIL],
                )
            })
            .await
            .unwrap();
        (ctx, t)
    }

    fn subjects(v: &Value) -> Vec<String> {
        let items = v["items"].as_array().unwrap();
        items
            .iter()
            .map(|i| i["subject"].as_str().unwrap().to_string())
            .collect()
    }

    #[tokio::test]
    async fn my_turn_lists_everything_waiting_on_me_most_urgent_first() {
        let (ctx, _t) = seeded().await;
        let v = my_turn(&ctx, None).await.unwrap();
        assert_eq!(
            subjects(&v),
            [
                "run:R2:waiting",
                "run:R3:result",
                "task:T2:finish",
                "mail:O1",
                "request:T3"
            ]
        );
        let items = v["items"].as_array().unwrap();
        assert_eq!(items[0]["title"], "정산 보고서");
        assert_eq!(items[0]["task"], "#T1");
        assert_eq!(items[2]["at"], "2026-12-15T03:00:00Z");
        assert_eq!(items[3]["title"], "Re: 견적");
        assert_eq!(items[3]["detail"], "Mina");
        assert_eq!(items[4]["detail"], "slack");
        assert_eq!(items[4]["route"], json!({"screen": "rooms", "task": "#T3"}));
        let side = my_turn(&ctx, Some("side".into())).await.unwrap();
        assert_eq!(subjects(&side), ["mail:O1", "request:T4"]);
    }

    /// 「내 차례」는 heading 「진행 중인 작업」의 기다리는 줄, 그리고 알림이 가리키는 일과 같은 것을 말한다.
    #[tokio::test]
    async fn my_turn_agrees_with_the_heading_and_the_bell() {
        let (ctx, _t) = seeded().await;
        let mine = my_turn(&ctx, None).await.unwrap();
        let heading = crate::live::live(&ctx, None, None).await.unwrap();
        let rows = heading["items"].as_array().unwrap().iter();
        let waiting: Vec<(&Value, &Value)> = rows
            .filter(|i| i["group"] == "mine")
            .map(|i| {
                (
                    if i["state"] == "asked" {
                        &i["kind"]
                    } else {
                        &i["state"]
                    },
                    &i["route"],
                )
            })
            .collect();
        let today: Vec<(&Value, &Value)> = mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (&i["kind"], &i["route"]))
            .collect();
        assert_eq!(today.len(), 5);
        assert_eq!(waiting, today);
        let rows = heading["items"].as_array().unwrap();
        let mail = rows.iter().find(|i| i["kind"] == "mail").unwrap();
        assert_eq!(mail["turn"], mine["items"][3]);

        for (subject, key) in [
            ("run:R2:waiting", "server.notice.run_waiting"),
            ("run:R3:result", "server.notice.run_result"),
            ("task:T2:finish", "server.notice.run_result"),
            ("mail:O1", "server.notice.mail_draft_ready"),
        ] {
            let level = tting_task_manager_server_kit::NoticeLevel::Info;
            ctx.events
                .notice_about(subject, level, key, json!({}), None);
        }
        let db = ctx.app_sqlite().unwrap();
        let mut open = Vec::new();
        for _ in 0..200 {
            let bell = tting_task_manager_app::notices::list(db, None)
                .await
                .unwrap();
            let unread = bell["items"].as_array().unwrap().iter();
            open = unread
                .filter_map(|n| n["subject"].as_str().map(String::from))
                .collect();
            if open.len() == 4 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mine = subjects(&mine);
        assert_eq!(open.len(), 4);
        assert!(
            open.iter().all(|s| mine.contains(s)),
            "{open:?} vs {mine:?}"
        );
    }

    /// 할 일 대화의 안 읽은 답은 할 일 줄의 표시(`runs.live`)일 뿐이다: heading 「진행 중인 작업」의 수와 「내 차례」는 그대로다.
    #[tokio::test]
    async fn an_unseen_answer_marks_its_task_but_stays_out_of_the_heading_and_my_turn() {
        let (ctx, _t) = seeded().await;
        let heading = crate::live::live(&ctx, None, None).await.unwrap();
        let mine = my_turn(&ctx, None).await.unwrap();
        let db = ctx.app_sqlite().unwrap();
        let room = tting_task_manager_chat::NewSession {
            kind: "app".into(),
            task_id: Some("T3".into()),
            ..Default::default()
        };
        let room = tting_task_manager_chat::store::create(db, room)
            .await
            .unwrap();
        tting_task_manager_chat::store::mark_answered(db, &room.id, false)
            .await
            .unwrap();

        let rpc = tting_task_manager_runs::rpc(ctx.clone());
        let marks = rpc.call("runs.live", json!({})).await.unwrap();
        let marks = marks["items"].as_array().unwrap();
        let of = |task: &str| marks.iter().find(|l| l["ref"] == task).map(|l| &l["kind"]);
        assert_eq!(of("#T3"), Some(&json!("answered")));
        assert_eq!(of("#T1"), Some(&json!("question")));

        assert_eq!(crate::live::live(&ctx, None, None).await.unwrap(), heading);
        assert_eq!(my_turn(&ctx, None).await.unwrap(), mine);
    }

    #[tokio::test]
    async fn setup_opens_once_keeps_its_steps_and_closes_for_good() {
        let t = tting_task_manager_testkit::TestCtx::sqlite("{}").await;
        let ctx = t.ctx.clone();
        let v = setup(&ctx).await.unwrap();
        assert_eq!(v["show"], true);
        assert_eq!(
            (&v["steps"]["task"], &v["steps"]["connect"]),
            (&json!(false), &json!(false))
        );
        assert!(read_mark(&ctx).opened_at.is_some());

        let new = tting_task_manager_app::tasks::NewTask {
            title: "첫 할 일".into(),
            ..Default::default()
        };
        tting_task_manager_app::tasks::create(ctx.app_sqlite().unwrap(), new)
            .await
            .unwrap();
        let v = setup(&ctx).await.unwrap();
        assert_eq!(
            (&v["show"], &v["steps"]["task"]),
            (&json!(true), &json!(true))
        );

        close_setup(&ctx).unwrap();
        assert_eq!(setup(&ctx).await.unwrap()["show"], false);
    }

    /// 처음 켰을 때 열리고, 첫 단계를 끝내도 남고, 다 끝나거나 닫으면 사라진다.
    #[test]
    fn setup_opens_on_an_empty_home_and_stays_until_done_or_closed() {
        let none = Steps {
            connect: false,
            model: true,
            task: false,
            folder: false,
        };
        let fresh = SetupMark::default();
        assert_eq!(setup_shown(&fresh, none), (true, true));

        let opened = SetupMark {
            opened_at: Some(at(0)),
            closed_at: None,
        };
        let one_done = Steps {
            connect: true,
            ..none
        };
        assert_eq!(setup_shown(&opened, one_done), (true, false));
        let all = Steps {
            connect: true,
            model: true,
            task: true,
            folder: true,
        };
        assert_eq!(setup_shown(&opened, all), (false, false));
        let closed = SetupMark {
            closed_at: Some(at(1)),
            ..opened
        };
        assert_eq!(setup_shown(&closed, none), (false, false));

        // 쓰던 홈(할 일이나 연결이 있음)에는 열지 않는다
        assert_eq!(
            setup_shown(&fresh, Steps { task: true, ..none }),
            (false, false)
        );
        assert_eq!(setup_shown(&fresh, one_done), (false, false));
    }
}
