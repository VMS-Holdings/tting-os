//! 할 일 지우기(대화 · Run 까지)와 Run 만 지우기, 되돌리기. 엔진은 가짜.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, NewTask};
use tting_task_manager_chat::store as chat;
use tting_task_manager_chat::{NewSession, Session};
use tting_task_manager_db::{Store, exec, scalar};
use tting_task_manager_outputs::{NewOutput, Outbox};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::testing::{Recur, schedules};
use tting_task_manager_runs::{NewRun, model, service, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

const YML: &str = "workspaces:\n  - name: acme\n    projects:\n      - name: api\n        git: { url: 'https://github.com/acme/api', branch: main }\noutputs:\n  enabled: true\n";

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    Task,
    Run,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Queued,
    Planning,
    Waiting,
    /// 끝났고 「이 할 일을 끝낼까요?」가 이 Run 을 묻는다
    Asked,
    /// 끝난 지 오래됐다
    Old,
    /// 끝났지만 다른 Run 때문에 결과를 보류했다
    Pending,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sibling {
    None,
    Live,
    Pending,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Chat {
    None,
    Task,
    FromFree,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tree {
    None,
    Clean,
    Dirty,
}

#[derive(Debug, Clone, Copy)]
struct Case {
    what: What,
    state: State,
    sibling: Sibling,
    chat: Chat,
    tree: Tree,
    undo: bool,
}

struct World {
    ctx: Arc<Ctx>,
    fake: Arc<FakeDriver>,
    app: tting_task_manager_server_kit::Rpc,
    runs: tting_task_manager_server_kit::Rpc,
    task: String,
    run: model::Run,
    sibling: Option<model::Run>,
    chat: Option<Session>,
    /// Run 세션이 맡긴 일
    child: Session,
    /// 이 할 일에서 앞서 따로 지운 Run
    gone: model::Run,
    /// 다른 할 일과 그 Run
    other: (String, model::Run),
    tree: Option<PathBuf>,
    _t: TestCtx,
}

async fn new_task(db: &Store, title: &str) -> String {
    let t = NewTask {
        title: title.into(),
        ..Default::default()
    };
    tasks::create(db, t).await.unwrap().id
}

async fn session(db: &Store, kind: &str, task: Option<&str>, parent: Option<&str>) -> Session {
    let s = NewSession {
        kind: kind.into(),
        task_id: task.map(String::from),
        parent_session_id: parent.map(String::from),
        ..Default::default()
    };
    chat::create(db, s).await.unwrap()
}

async fn new_run(db: &Store, task: &str, note: &str, state: &str) -> model::Run {
    let n = NewRun {
        task_id: task.into(),
        note: note.into(),
        origin: "app".into(),
        ..Default::default()
    };
    let r = model::insert(db, &n).await.unwrap();
    if state == "queued" {
        return r;
    }
    let s = session(db, "run", Some(task), None).await;
    let patch = json!({"session_id": s.id, "prev_status": "todo"});
    model::patch(db, &r.id, &patch).await.unwrap();
    let waiting = (state == "waiting").then_some("answer");
    model::set_state(db, &r.id, state, waiting).await.unwrap()
}

async fn sql(db: &Store, q: &'static str, id: &str) {
    let id = id.to_owned();
    db.write(move |tx| exec(tx, q, [id])).await.unwrap();
}

async fn count(db: &Store, q: &'static str) -> i64 {
    db.read(move |c| scalar(c, q, [])).await.unwrap()
}

impl World {
    async fn new(c: &Case) -> Self {
        let t = TestCtx::sqlite(YML).await;
        let ctx = t.ctx.clone();
        let db = ctx.app_sqlite().unwrap();
        let fake = Arc::new(FakeDriver::default());
        service_with(&ctx, fake.clone(), Duration::from_millis(50));
        let app = tting_task_manager_app::rpc(ctx.clone());
        let runs = tting_task_manager_runs::rpc(ctx.clone());

        let other = new_task(db, "다른 할 일").await;
        let other_run = new_run(db, &other, "그대로 둘 일", "working").await;

        let task = new_task(db, "캐시 정책").await;
        let gone = new_run(db, &task, "잘못 맡긴 일", "stopped").await;
        service(&ctx).delete(&gone.id).await.unwrap();

        let room = match c.chat {
            Chat::None => None,
            Chat::Task => Some(session(db, "app", Some(&task), None).await),
            Chat::FromFree => {
                let s = session(db, "app", None, None).await;
                assert!(chat::link_task(db, &s.id, &task).await.unwrap());
                Some(chat::get(db, &s.id).await.unwrap())
            }
        };
        let state = match c.state {
            State::Queued => "queued",
            State::Planning => "planning",
            State::Waiting => "waiting",
            State::Asked | State::Old | State::Pending => "done",
        };
        let run = new_run(db, &task, "TTL 을 5분으로", state).await;
        let child = session(db, "app", None, run.session_id.as_deref()).await;
        let live = !matches!(c.state, State::Asked | State::Old | State::Pending);
        tasks::set_status(db, &task, if live { "in_progress" } else { "in_review" })
            .await
            .unwrap();
        match c.state {
            State::Asked => {
                let ask = json!({"run": run.id, "text": "이 할 일을 끝낼까요?"});
                tasks::set_meta(db, &task, "finish_ask", Some(ask))
                    .await
                    .unwrap();
            }
            State::Pending => {
                let patch = json!({"pending_result": true});
                model::patch(db, &run.id, &patch).await.unwrap();
            }
            _ => {}
        }
        let sibling = match c.sibling {
            Sibling::None => None,
            Sibling::Live => Some(new_run(db, &task, "설정 화면", "working").await),
            Sibling::Pending => {
                let r = new_run(db, &task, "설정 화면", "done").await;
                let patch = json!({"pending_result": true});
                Some(model::patch(db, &r.id, &patch).await.unwrap())
            }
        };
        let tree = match c.tree {
            Tree::None => None,
            _ => Some(add_tree(&ctx, &run.id, c.tree == Tree::Dirty).await),
        };
        let run = model::get(db, &run.id).await.unwrap();
        Self {
            fake,
            app,
            runs,
            task,
            run,
            sibling,
            chat: room,
            child,
            gone,
            other: (other, other_run),
            tree,
            ctx,
            _t: t,
        }
    }

    fn db(&self) -> &Store {
        self.ctx.app_sqlite().unwrap()
    }

    /// RPC 를 부르고, 그때 난 `run` 이벤트를 앱의 루프처럼 넘긴다.
    async fn call(&self, method: &str, id: &str) -> tting_task_manager_base::AppResult<Value> {
        let mut bus = self.ctx.events.subscribe();
        let (rpc, args) = match method.starts_with("app.") {
            true => (&self.app, json!({"ref": format!("#{id}")})),
            false => (&self.runs, json!({"run": id})),
        };
        let out = rpc.call(method, args).await?;
        while let Ok(ev) = bus.try_recv() {
            if ev.kind == "run" {
                service(&self.ctx).on_run_event(&ev.data).await?;
            }
        }
        Ok(out)
    }

    async fn delete(&self, what: What) {
        match what {
            What::Task => self.call("app.delete", &self.task).await.unwrap(),
            What::Run => self.call("runs.delete", &self.run.id).await.unwrap(),
        };
    }

    async fn undo(&self, what: What) {
        match what {
            What::Task => self.call("app.undo", &self.task).await.unwrap(),
            What::Run => self.call("runs.undelete", &self.run.id).await.unwrap(),
        };
    }

    async fn runs_of_task(&self) -> Vec<String> {
        let args = json!({"task": format!("#{}", self.task)});
        let v = self.runs.call("runs.list", args).await.unwrap();
        let ids = v["items"].as_array().unwrap().iter();
        let mut ids: Vec<String> = ids.map(|r| r["id"].as_str().unwrap().into()).collect();
        ids.sort();
        ids
    }

    async fn is_gone(&self, session: &str) -> bool {
        let s = chat::get(self.db(), session).await.unwrap();
        s.deleted_at.is_some()
    }

    /// 할 일 상태와 끝낼지 묻는 Run.
    async fn standing(&self) -> (String, Option<String>) {
        let t = tasks::get(self.db(), &self.task).await.unwrap();
        let ask = t.meta.pointer("/finish_ask/run").and_then(Value::as_str);
        (tasks::status_of(&t).into(), ask.map(String::from))
    }

    /// 보이는 것 전부 (시각은 뺀다).
    async fn seen(&self) -> Value {
        let task = tasks::get(self.db(), &self.task).await.ok();
        let task = task.map(|t| json!([t.title, t.status, t.meta]));
        let mut runs = Vec::new();
        for id in self.runs_of_task().await {
            let r = model::get(self.db(), &id).await.unwrap();
            runs.push(json!([
                r.id,
                r.state,
                r.pending_result,
                r.session_id,
                r.summary
            ]));
        }
        let all = chat::RoomFilter {
            kind: Some("all".into()),
            ..Default::default()
        };
        let mut rooms: Vec<Value> = chat::list(self.db(), &all)
            .await
            .unwrap()
            .iter()
            .map(|s| json!([s.id, s.task_id, s.from_free]))
            .collect();
        rooms.sort_by_key(Value::to_string);
        json!({"task": task, "runs": runs, "rooms": rooms})
    }
}

async fn add_tree(ctx: &Arc<Ctx>, run: &str, dirty: bool) -> PathBuf {
    let main = ctx.paths.project_git_main("acme", "api");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    std::fs::write(main.join("README.md"), "x").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let short = run[run.len() - 8..].to_ascii_lowercase();
    let path = ctx.paths.project_run_dir("acme", "api", &short);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let branch = format!("run/{short}");
    let dir = path.to_str().unwrap();
    git(&main, &["worktree", "add", "-q", "-b", &branch, dir]);
    if dirty {
        std::fs::write(path.join("draft.md"), "아직 커밋하지 않은 글").unwrap();
    }
    let patch = json!({"project": "acme/api", "branch": branch, "worktree": dir});
    model::patch(ctx.app_sqlite().unwrap(), run, &patch)
        .await
        .unwrap();
    path
}

async fn check(c: Case) {
    let w = World::new(&c).await;
    let before = w.seen().await;
    let run_live = w.run.is_live();
    w.delete(c.what).await;

    assert!(model::get(w.db(), &w.run.id).await.is_err(), "{c:?}");
    if let Some(s) = &w.run.session_id {
        assert!(w.is_gone(s).await, "{c:?}: Run 의 대화");
        assert!(w.is_gone(&w.child.id).await, "{c:?}: Run 이 맡긴 일");
    }
    match c.what {
        What::Task => {
            assert!(tasks::get(w.db(), &w.task).await.is_err(), "{c:?}");
            assert!(w.runs_of_task().await.is_empty(), "{c:?}");
            if let Some(room) = &w.chat {
                let now = chat::get(w.db(), &room.id).await.unwrap();
                if room.from_free {
                    assert!(now.deleted_at.is_none(), "{c:?}: 일반 대화는 남는다");
                    assert_eq!(now.task_id, None, "{c:?}");
                } else {
                    assert!(now.deleted_at.is_some(), "{c:?}: 할 일 대화");
                }
            }
        }
        What::Run => {
            let left: Vec<String> = w.sibling.iter().map(|s| s.id.clone()).collect();
            assert_eq!(w.runs_of_task().await, left, "{c:?}: 다른 Run");
            if let Some(room) = &w.chat {
                let now = chat::get(w.db(), &room.id).await.unwrap();
                assert!(now.deleted_at.is_none(), "{c:?}: 할 일 대화는 남는다");
                assert_eq!(now.task_id.as_deref(), Some(w.task.as_str()), "{c:?}");
            }
            let (status, ask) = w.standing().await;
            let concerned = run_live || c.state == State::Asked;
            let want = match (concerned, c.sibling) {
                (false, _) if c.state == State::Old || c.state == State::Pending => {
                    ("in_review", None)
                }
                (_, Sibling::Live) if run_live => ("in_progress", None),
                (_, Sibling::Live) => ("in_review", None),
                (_, Sibling::Pending) => ("in_review", w.sibling.as_ref().map(|s| &s.id)),
                (_, Sibling::None) => ("todo", None),
            };
            assert_eq!((status.as_str(), ask.as_ref()), want, "{c:?}: 할 일 상태");
        }
    }
    // 다른 할 일은 그대로다
    let (other, other_run) = &w.other;
    assert!(tasks::get(w.db(), other).await.is_ok(), "{c:?}");
    let still = model::get(w.db(), &other_run.id).await.unwrap();
    assert_eq!(still.state, "working", "{c:?}");

    if let Some(path) = &w.tree {
        if c.tree == Tree::Dirty {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(path.join("draft.md").exists(), "{c:?}: 커밋하지 않은 변경");
        } else {
            let end = tokio::time::Instant::now() + Duration::from_secs(20);
            while path.exists() {
                assert!(tokio::time::Instant::now() < end, "{c:?}: 깨끗한 worktree");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    // 지운 뒤에는 아무것도 다시 시작하지 않는다
    let sent = w.fake.sends.lock().unwrap().len();
    service(&w.ctx).tick().await.unwrap();
    service(&w.ctx).recover().await.unwrap();
    let revived = w.fake.sends.lock().unwrap()[sent..]
        .iter()
        .any(|(s, _)| Some(s) == w.run.session_id.as_ref());
    assert!(!revived, "{c:?}");
    assert!(model::get(w.db(), &w.run.id).await.is_err(), "{c:?}");

    if !c.undo {
        return;
    }
    w.undo(c.what).await;
    let back = model::get(w.db(), &w.run.id).await.unwrap();
    let want = if run_live { "stopped" } else { "done" };
    assert_eq!(back.state, want, "{c:?}");
    assert!(
        model::get(w.db(), &w.gone.id).await.is_err(),
        "{c:?}: 앞서 따로 지운 Run"
    );
    if let Some(s) = &w.run.session_id {
        assert!(
            !w.is_gone(s).await && !w.is_gone(&w.child.id).await,
            "{c:?}"
        );
    }
    let after = w.seen().await;
    assert_eq!(after["rooms"], before["rooms"], "{c:?}");
    if !run_live && c.sibling == Sibling::None && c.state != State::Pending {
        let strip = |v: &Value| {
            let mut v = v.clone();
            if let Some(a) = v.pointer_mut("/task/2/finish_ask") {
                a.as_object_mut().unwrap().remove("at");
            }
            v
        };
        assert_eq!(strip(&after), strip(&before), "{c:?}: 지우기 전과 같다");
    }
    let n = w.fake.sends.lock().unwrap().len();
    service(&w.ctx).tick().await.unwrap();
    service(&w.ctx).recover().await.unwrap();
    assert!(
        !w.fake.sends.lock().unwrap()[n..]
            .iter()
            .any(|(s, _)| Some(s) == w.run.session_id.as_ref()),
        "{c:?}: 되살린 Run 은 다시 돌지 않는다"
    );
}

/// pairwise 로 뽑은 조합 (지우는 것 · Run 상태 · 다른 Run · 대화 · worktree · 되돌리기).
#[tokio::test(flavor = "multi_thread")]
async fn every_pair_of_conditions_is_deleted_right() {
    use {Chat as C, Sibling as S, State as R, Tree as T, What as W};
    let cases = [
        (W::Task, R::Queued, S::None, C::None, T::None, false),
        (W::Task, R::Planning, S::Live, C::Task, T::Clean, true),
        (
            W::Task,
            R::Waiting,
            S::Pending,
            C::FromFree,
            T::Dirty,
            false,
        ),
        (W::Task, R::Asked, S::Live, C::Task, T::None, false),
        (W::Task, R::Old, S::Pending, C::None, T::Clean, true),
        (W::Task, R::Pending, S::Live, C::FromFree, T::Clean, false),
        (W::Run, R::Queued, S::Live, C::FromFree, T::Dirty, true),
        (W::Run, R::Planning, S::Pending, C::None, T::None, false),
        (W::Run, R::Waiting, S::None, C::Task, T::Clean, true),
        (W::Run, R::Asked, S::None, C::FromFree, T::Dirty, true),
        (W::Run, R::Old, S::Live, C::FromFree, T::None, false),
        (W::Run, R::Pending, S::None, C::None, T::Dirty, true),
        (W::Task, R::Queued, S::Pending, C::Task, T::Clean, false),
        (W::Task, R::Planning, S::None, C::FromFree, T::Dirty, false),
        (W::Task, R::Waiting, S::Live, C::None, T::None, true),
        (W::Task, R::Asked, S::Pending, C::None, T::Clean, false),
        (W::Task, R::Old, S::None, C::Task, T::Dirty, false),
        (W::Task, R::Pending, S::Pending, C::Task, T::None, false),
        // 같은 때 끝나 함께 물었던 다른 Run 이 있으면 그 결과로 다시 묻는다
        (W::Run, R::Asked, S::Pending, C::Task, T::None, true),
    ];
    let jobs = cases.map(|(what, state, sibling, chat, tree, undo)| {
        tokio::spawn(check(Case {
            what,
            state,
            sibling,
            chat,
            tree,
            undo,
        }))
    });
    for j in jobs {
        j.await.unwrap();
    }
}

fn any_case() -> impl Strategy<Value = Case> {
    use prop::sample::select;
    (
        select(vec![What::Task, What::Run]),
        select(vec![State::Asked, State::Old]),
        select(vec![Chat::None, Chat::Task, Chat::FromFree]),
    )
        .prop_map(|(what, state, chat)| Case {
            what,
            state,
            sibling: Sibling::None,
            chat,
            tree: Tree::None,
            undo: true,
        })
}

fn block<F: Future>(f: F) -> F::Output {
    tokio::runtime::Runtime::new().unwrap().block_on(f)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, failure_persistence: None, ..Default::default() })]

    /// 지우고 되돌리기를 몇 번 해도 보이는 것이 같다 (왕복).
    #[test]
    fn delete_and_undo_round_trips(c in any_case(), times in 1usize..4) {
        block(async {
            let w = World::new(&c).await;
            let strip = |mut v: Value| {
                if let Some(a) = v.pointer_mut("/task/2/finish_ask") {
                    a.as_object_mut().unwrap().remove("at");
                }
                v
            };
            let before = strip(w.seen().await);
            for _ in 0..times {
                w.delete(c.what).await;
                w.undo(c.what).await;
                assert_eq!(strip(w.seen().await), before, "{c:?}");
            }
        });
    }

    /// 이미 지운 것을 또 지우면 오류이고 아무것도 바뀌지 않는다. 되돌리기도 한 번뿐이다 (멱등).
    #[test]
    fn deleting_twice_changes_nothing_more(c in any_case()) {
        block(async {
            let w = World::new(&c).await;
            let (method, undo, id) = match c.what {
                What::Task => ("app.delete", "app.undo", &w.task),
                What::Run => ("runs.delete", "runs.undelete", &w.run.id),
            };
            w.delete(c.what).await;
            let once = w.seen().await;
            assert!(w.call(method, id).await.is_err(), "{c:?}");
            assert_eq!(w.seen().await, once, "{c:?}");
            w.undo(c.what).await;
            let back = w.seen().await;
            assert!(w.call(undo, id).await.is_err(), "{c:?}");
            assert_eq!(w.seen().await, back, "{c:?}");
        });
    }

    /// Run 을 어떤 차례로 지운 뒤 할 일을 지워도, 되돌리면 할 일과 함께 지운 Run 만 돌아온다 (불변).
    #[test]
    fn undo_restores_only_what_went_together(n in 1usize..5, picks in prop::collection::vec(any::<prop::sample::Index>(), 0..4)) {
        block(async {
            let c = Case { what: What::Task, state: State::Old, sibling: Sibling::None, chat: Chat::Task, tree: Tree::None, undo: true };
            let w = World::new(&c).await;
            let mut left = w.runs_of_task().await;
            for i in 0..n {
                left.push(new_run(w.db(), &w.task, &format!("일 {i}"), "done").await.id);
            }
            for p in &picks {
                if left.is_empty() { break }
                let id = left.remove(p.index(left.len()));
                w.call("runs.delete", &id).await.unwrap();
            }
            left.sort();
            w.delete(What::Task).await;
            assert!(w.runs_of_task().await.is_empty());
            w.undo(What::Task).await;
            assert_eq!(w.runs_of_task().await, left);
        });
    }
}

const PLAIN: Case = Case {
    what: What::Task,
    state: State::Planning,
    sibling: Sibling::None,
    chat: Chat::Task,
    tree: Tree::None,
    undo: false,
};

#[tokio::test]
async fn what_waits_to_be_sent_does_not_go_out_until_restored() {
    for what in [What::Task, What::Run] {
        let w = World::new(&Case { what, ..PLAIN }).await;
        let o = NewOutput {
            target: "linear".into(),
            kind: "linear_comment".into(),
            task_id: Some(w.task.clone()),
            run_id: Some(w.run.id.clone()),
            account: None,
            payload: json!({"issue_id": "AD-1", "body": "끝냈습니다"}),
            idempotency_key: "k1".into(),
            held: false,
        };
        let id = tting_task_manager_outputs::enqueue(w.db(), &o)
            .await
            .unwrap();
        w.delete(what).await;
        let listed = tting_task_manager_outputs::list(w.db(), None, 10).await;
        assert!(listed.unwrap().is_empty(), "{what:?}");
        let outbox = Outbox::new();
        outbox.tick(&w.ctx).await.unwrap();
        let now = || async { tting_task_manager_outputs::get(w.db(), &id).await.unwrap() };
        assert_eq!(
            (now().await.state.as_str(), now().await.attempts),
            ("queued", 0)
        );
        w.undo(what).await;
        outbox.tick(&w.ctx).await.unwrap();
        assert_eq!(now().await.attempts, 1, "되살리면 다시 보낸다: {what:?}");
    }
}

#[tokio::test]
async fn schedules_and_late_requests_make_no_run_on_a_deleted_task() {
    let w = World::new(&PLAIN).await;
    let weekly = Recur::Weekly {
        weekdays: vec![1],
        at_minute: 540,
    };
    let now = weekly.next_after(chrono::Utc::now()).unwrap() + chrono::Duration::minutes(2);
    let args = schedules::SaveArgs {
        id: None,
        title: "주간 리포트".into(),
        note: "지난주 지표 정리".into(),
        enabled: true,
        role: None,
        model: None,
        recur: weekly,
    };
    let s = schedules::save(&w.ctx, args).await.unwrap();
    let task = w.task.clone();
    let sid = s.id.clone();
    let link = "UPDATE run_schedules SET task_id = ?1 WHERE id = ?2";
    w.db()
        .write(move |tx| exec(tx, link, [task, sid]))
        .await
        .unwrap();
    w.delete(What::Task).await;

    schedules::tick(&w.ctx, now).await.unwrap();
    let all = model::list(w.db(), &model::ListFilter::default()).await;
    let made: Vec<model::Run> = all.unwrap();
    let made = made.iter().find(|r| r.schedule_id.is_some()).unwrap();
    assert_ne!(made.task_id, w.task, "예약은 새 할 일로 이어 간다");

    let late = NewRun {
        task_id: w.task.clone(),
        note: "늦게 온 요청".into(),
        origin: "app".into(),
        ..Default::default()
    };
    assert!(service(&w.ctx).request(late.clone()).await.is_err());
    assert!(model::insert(w.db(), &late).await.is_err());
    let room = Some(w.task.as_str());
    let made = tting_task_manager_chat::create_room(&w.ctx, room, None, None, None).await;
    assert!(made.is_err());
    assert_eq!(count(w.db(), "SELECT count(*) FROM runs r JOIN items i ON i.id = r.task_id WHERE i.invalid_at IS NOT NULL AND r.deleted_at IS NULL").await, 0);
}

#[tokio::test]
async fn deleted_work_leaves_the_lists_search_and_notices() {
    let c = Case {
        state: State::Waiting,
        ..PLAIN
    };
    for what in [What::Task, What::Run] {
        let w = World::new(&Case { what, ..c }).await;
        let id = w.run.id.clone();
        w.db()
            .write(move |tx| {
                exec(
                    tx,
                    "INSERT INTO notices (id, kind, key, level, route, subject, created_at)
                     SELECT 'N1', 'question', 'k', 'info', json_object('screen', 'rooms', 'task', '#' || task_id, 'run', id), 'run:' || id || ':waiting', 0
                       FROM runs WHERE id = ?1",
                    [id],
                )
            })
            .await
            .unwrap();
        let notices = || async {
            let v = tting_task_manager_app::notices::list(w.db(), None)
                .await
                .unwrap();
            (
                v["items"].as_array().unwrap().len(),
                v["unread"].as_i64().unwrap(),
            )
        };
        let found = || async {
            let args = json!({"q": "TTL", "kinds": ["runs"]});
            let v = w.app.call("app.search", args).await.unwrap();
            v["sections"]["runs"].as_array().map_or(0, Vec::len)
        };
        let live = || async {
            let ws = json!({"workspace": "default"});
            let v = w.runs.call("runs.live", ws).await.unwrap();
            let me = format!("#{}", w.task);
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| l["ref"] == me)
                .count()
        };
        assert_eq!(
            (notices().await, found().await, live().await),
            ((1, 1), 1, 1)
        );
        w.delete(what).await;
        assert_eq!(
            (notices().await, found().await, live().await),
            ((0, 0), 0, 0),
            "{what:?}"
        );
        w.undo(what).await;
        assert_eq!((notices().await.0, found().await), (1, 1), "{what:?}");
    }
}

/// 엔진 · 도구의 늦은 소식이 지운 Run 을 움직이지 못한다.
#[tokio::test]
async fn a_late_turn_end_does_not_touch_a_deleted_run() {
    let w = World::new(&PLAIN).await;
    let sid = w.run.session_id.clone().unwrap();
    w.fake.stops.lock().unwrap().clear();
    w.call("runs.delete", &w.run.id).await.unwrap();
    let done = json!({"type": "done", "sessionId": sid});
    service(&w.ctx).on_chat_event(&done).await.unwrap();
    assert!(w.fake.sends.lock().unwrap().is_empty());
    assert!(
        model::set_state(w.db(), &w.run.id, "done", None)
            .await
            .is_err()
    );
    assert!(service(&w.ctx).restart(&w.run.id).await.is_err());
    assert_eq!(*w.fake.stops.lock().unwrap(), [sid, w.child.id.clone()]);
    // 할 일을 지운 뒤에는 Run 만 되살릴 수 없다
    w.delete(What::Task).await;
    assert!(w.call("runs.undelete", &w.run.id).await.is_err());
}

#[tokio::test]
async fn an_old_hidden_task_can_still_be_restored() {
    let w = World::new(&PLAIN).await;
    // 0030 앞의 앱이 숨긴 할 일: 대화에는 표시가 없다
    sql(w.db(), "UPDATE items SET invalid_at = 5, meta = json_set(meta, '$.deleted', json('true')) WHERE id = ?1", &w.task).await;
    sql(w.db(), "UPDATE runs SET deleted_at = 5, state = 'stopped' WHERE task_id = ?1 AND deleted_at IS NULL", &w.task).await;
    w.undo(What::Task).await;
    assert_eq!(w.runs_of_task().await, std::slice::from_ref(&w.run.id));
}
