//! Run 상태 머신 DB 시험. 엔진은 가짜.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::Op;
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::{model, service, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

struct Env {
    ctx: Arc<Ctx>,
    fake: Arc<FakeDriver>,
    reg: ToolRegistry,
    _t: TestCtx,
}

async fn env() -> Option<Env> {
    let t = TestCtx::sqlite("workspaces:\n  - name: acme\n    projects:\n      - name: ads-api\n        git: { url: 'https://github.com/acme/ads-api', branch: main }\n      - name: docs\n        tting: true\n").await;
    let paths = t.paths();
    // project `acme/ads-api` 는 git 이 있고 이미 내려받았다. `acme/docs` 는 git 이 없다.
    let main = paths.project_git_main("acme", "ads-api");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    std::fs::write(main.join("README.md"), "x").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let ctx = t.ctx.clone();
    let fake = Arc::new(FakeDriver::default());
    service_with(&ctx, fake.clone(), Duration::from_millis(200));
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-runs"]);
    tting_task_manager_runs::tools(ctx.clone(), &mut reg).unwrap();
    Some(Env {
        ctx,
        fake,
        reg,
        _t: t,
    })
}

async fn task(ctx: &Arc<Ctx>, title: &str) -> String {
    tting_task_manager_app::tasks::create(
        ctx.app_sqlite().unwrap(),
        tting_task_manager_app::tasks::NewTask {
            title: title.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .id
}

async fn call(e: &Env, name: &str, args: Value, session: Option<&str>) -> AppResult<Value> {
    let tc = ToolCtx {
        session_id: session.map(String::from),
        ..Default::default()
    };
    e.reg.call(name, args, tc).await.map(|o| o.result)
}

async fn run(e: &Env, id: &str) -> model::Run {
    model::get(e.ctx.app_sqlite().unwrap(), id).await.unwrap()
}

const WHY: &str = "운영 정책 값이라 사람이 정해야 하고 잘못 고르면 광고 노출량이 바로 달라진다";

/// 두 Run 을 띄우고 tick 까지.
async fn two_runs(e: &Env, t: &str) -> (model::Run, model::Run) {
    let a = call(
        e,
        "run_request",
        json!({"ref": format!("#{t}"), "note": "API 캐시 TTL 을 5분으로", "role": "developer"}),
        None,
    )
    .await
    .unwrap();
    let b = call(
        e,
        "run_request",
        json!({"ref": format!("#{t}"), "note": "설정 화면 시안 3안", "role": "design"}),
        None,
    )
    .await
    .unwrap();
    service(&e.ctx).tick().await.unwrap();
    (
        run(e, a["run"].as_str().unwrap()).await,
        run(e, b["run"].as_str().unwrap()).await,
    )
}

#[tokio::test]
async fn checklist_parallel_runs_pending_and_finish_ask() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "캐시 정책").await;
    let (a, b) = two_runs(&e, &t).await;

    // ① 독립 세션 · 독립 worktree
    assert_eq!(a.state, "planning");
    assert_eq!(b.state, "planning");
    let (sa, sb) = (a.session_id.clone().unwrap(), b.session_id.clone().unwrap());
    assert_ne!(sa, sb);
    assert_eq!(e.fake.sends.lock().unwrap().len(), 2);
    assert!(
        e.fake
            .sends
            .lock()
            .unwrap()
            .iter()
            .any(|(_, m)| m.contains(&a.id) && m.contains("API 캐시 TTL"))
    );
    assert_eq!(
        tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), &t)
            .await
            .unwrap()
            .status
            .as_deref(),
        Some("in_progress")
    );
    for (r, s, br) in [(&a, &sa, "alex/a"), (&b, &sb, "alex/b")] {
        call(
            &e,
            "run_plan",
            json!({"run": r.id, "kind": "code", "estimate_minutes": 30, "plan": "1. 고친다"}),
            Some(s),
        )
        .await
        .unwrap();
        let w = call(
            &e,
            "run_workspace",
            json!({"run": r.id, "project": "acme/ads-api", "branch": br}),
            Some(s),
        )
        .await
        .unwrap();
        assert!(
            Path::new(w["worktree"].as_str().unwrap())
                .join("README.md")
                .exists()
        );
    }
    let (wa, wb) = (
        run(&e, &a.id).await.worktree.unwrap(),
        run(&e, &b.id).await.worktree.unwrap(),
    );
    assert_ne!(wa, wb);
    assert!(
        wa.contains("/acme/project/ads-api/git/runs/")
            || wa.contains("\\acme\\project\\ads-api\\git\\runs\\")
    );
    let main = e.ctx.paths.project_git_main("acme", "ads-api");
    assert!(!main.join("x.txt").exists());
    // 다른 세션의 Run 은 못 건드린다
    assert!(matches!(
        call(
            &e,
            "run_plan",
            json!({"run": a.id, "kind": "code", "estimate_minutes": 1, "plan": "x"}),
            Some(&sb)
        )
        .await,
        Err(AppError::Forbidden(_))
    ));
    // 등록 안 된 레포 · 나쁜 브랜치
    assert!(
        call(
            &e,
            "run_workspace",
            json!({"run": a.id, "project": "acme/other", "branch": "x"}),
            Some(&sa)
        )
        .await
        .is_err()
    );
    assert!(matches!(
        call(
            &e,
            "run_workspace",
            json!({"run": a.id, "project": "acme/docs", "branch": "x"}),
            Some(&sa)
        )
        .await,
        Err(AppError::Forbidden(_))
    ));
    assert!(
        call(
            &e,
            "run_workspace",
            json!({"run": a.id, "project": "acme/ads-api", "branch": "../x"}),
            Some(&sa)
        )
        .await
        .is_err()
    );

    // ② 첫 Run 이 run_pr 로 끝나도 두 번째가 살아 있으면 pending_result
    assert!(
        call(
            &e,
            "run_pr",
            json!({"run": a.id, "pr_url": "https://example.com/x", "summary": "s"}),
            Some(&sa)
        )
        .await
        .is_err()
    );
    call(&e, "run_pr", json!({"run": a.id, "pr_url": "https://github.com/o/r/pull/1", "summary": "TTL 변경, cargo test 통과"}), Some(&sa)).await.unwrap();
    let ra = run(&e, &a.id).await;
    assert_eq!(ra.state, "done");
    assert!(ra.pending_result);
    let item = tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), &t)
        .await
        .unwrap();
    assert_eq!(item.status.as_deref(), Some("in_progress"));
    assert!(item.meta.get("finish_ask").is_none());

    // ③ 마지막 Run 이 끝나면 In Review + FinishAsk, 외부 출력은 없다
    call(
        &e,
        "run_done",
        json!({"run": b.id, "summary": "시안 3안 정리"}),
        Some(&sb),
    )
    .await
    .unwrap();
    let item = tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), &t)
        .await
        .unwrap();
    assert_eq!(item.status.as_deref(), Some("in_review"));
    assert!(item.meta.get("finish_ask").is_some());
    assert!(!run(&e, &a.id).await.pending_result);
    let n: i64 = e
        .ctx
        .app_sqlite()
        .unwrap()
        .read(|c| tting_task_manager_db::scalar(c, "SELECT count(*) FROM outputs", []))
        .await
        .unwrap();
    assert_eq!(n, 0, "Done 을 누르기 전에는 외부 출력이 없다");
}

#[tokio::test]
async fn checklist_short_why_rejected() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "문서").await;
    let (a, _) = two_runs(&e, &t).await;
    let s = a.session_id.clone().unwrap();
    call(
        &e,
        "run_plan",
        json!({"run": a.id, "kind": "doc", "estimate_minutes": 10, "plan": "p"}),
        Some(&s),
    )
    .await
    .unwrap();
    let short = json!([{"question": "TTL?", "why": "짧다", "assumed": "5분"}]);
    for (tool, args) in [
        (
            "run_draft",
            json!({"run": a.id, "title": "t", "body": "b", "questions": short}),
        ),
        (
            "run_pr",
            json!({"run": a.id, "pr_url": "https://github.com/o/r/pull/1", "summary": "s", "questions": short}),
        ),
        (
            "run_done",
            json!({"run": a.id, "summary": "s", "questions": short}),
        ),
    ] {
        assert!(
            matches!(
                call(&e, tool, args, Some(&s)).await,
                Err(AppError::Invalid(_))
            ),
            "{tool}"
        );
    }
    let ok = json!([{"question": "TTL?", "why": WHY, "assumed": "5분"}]);
    call(
        &e,
        "run_draft",
        json!({"run": a.id, "title": "t", "body": "b", "questions": ok}),
        Some(&s),
    )
    .await
    .unwrap();
    let r = run(&e, &a.id).await;
    assert_eq!(
        (r.state.as_str(), r.waiting_for.as_deref()),
        ("waiting", Some("draft"))
    );
    assert_eq!(r.questions[0]["assumed"], "5분");
    // 시안 경로 검사
    assert!(
        call(
            &e,
            "run_draft",
            json!({"run": a.id, "title": "t", "body": "b", "preview": "/nope/x.html"}),
            Some(&s)
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn checklist_restart_session_keeps_state() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "재시작").await;
    let (a, _) = two_runs(&e, &t).await;
    let s = a.session_id.clone().unwrap();
    call(
        &e,
        "run_plan",
        json!({"run": a.id, "kind": "other", "estimate_minutes": 5, "plan": "p"}),
        Some(&s),
    )
    .await
    .unwrap();
    let svc = service(&e.ctx);
    // 응답 중 → cut 후 run-session-restart-message 로 이어 간다, 상태는 working 그대로
    e.fake.busy.store(true, Ordering::SeqCst);
    let v = svc.restart_session(&a.id).await.unwrap();
    assert_eq!(v["was_busy"], true);
    let (sid, msg) = e.fake.restarts.lock().unwrap().last().cloned().unwrap();
    assert_eq!(sid, s);
    assert!(msg.unwrap().contains("Session restart"));
    assert_eq!(run(&e, &a.id).await.state, "working");
    // 유휴 → 끊기만
    e.fake.busy.store(false, Ordering::SeqCst);
    svc.restart_session(&a.id).await.unwrap();
    assert!(e.fake.restarts.lock().unwrap().last().unwrap().1.is_none());
    // cut 된 프로세스는 done/error 를 내지 않으므로 상태 그대로. 진짜 오류는 failed.
    assert_eq!(run(&e, &a.id).await.state, "working");
    svc.on_chat_event(&json!({"type": "error", "sessionId": s, "message": "같은 도구 호출이 10회 이어져 멈췄습니다"})).await.unwrap();
    let r = run(&e, &a.id).await;
    assert_eq!(r.state, "failed");
    assert!(r.last_error.unwrap().contains("10회"));
    // 다시 일하면 지난 오류는 지워진다. 멈춘 채로는 남는다
    let db = e.ctx.app_sqlite().unwrap().clone();
    let error = async |state: &str| {
        model::set_state(&db, &a.id, state, None).await.unwrap();
        run(&e, &a.id).await.last_error
    };
    assert!(error("stopped").await.is_some());
    assert_eq!(error("working").await, None);
}

#[tokio::test]
async fn checklist_no_duplicate_run_request() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "중복").await;
    call(
        &e,
        "run_request",
        json!({"ref": format!("#{t}"), "note": "README 정리"}),
        None,
    )
    .await
    .unwrap();
    let dup = call(
        &e,
        "run_request",
        json!({"ref": format!("#{t}"), "note": "  readme   정리 "}),
        None,
    )
    .await;
    assert!(matches!(dup, Err(AppError::Conflict(_))));
    // 다른 주제는 병렬로 된다
    call(
        &e,
        "run_request",
        json!({"ref": format!("#{t}"), "note": "CI 캐시 추가"}),
        None,
    )
    .await
    .unwrap();
    let live = model::list(
        e.ctx.app_sqlite().unwrap(),
        &model::ListFilter {
            task: Some(t.clone()),
            state: Some("live".into()),
            limit: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(live.len(), 2);
    let listed = tting_task_manager_runs::rpc(e.ctx.clone())
        .call("runs.list", json!({}))
        .await
        .unwrap();
    for r in listed["items"].as_array().unwrap() {
        assert!(
            r["task_title"].as_str().is_some_and(|s| !s.is_empty()),
            "{r}"
        );
        assert!(r["context"].is_null(), "문맥을 잰 적이 없다: {r}");
    }
    // Run 카드의 「문맥 n%」: 세션에서 마지막으로 잰 문맥의 크기와 한도. 기다리는 Run 은 곧 제 세션을 받으므로 끝난 Run 을 따로 둔다
    let db = e.ctx.app_sqlite().unwrap();
    let room = tting_task_manager_chat::NewSession {
        kind: "run".into(),
        ..Default::default()
    };
    let session = tting_task_manager_chat::store::create(db, room)
        .await
        .unwrap()
        .id;
    let (of_run, task) = (session.clone(), t.clone());
    db.write(move |tx| {
        tting_task_manager_db::exec(
            tx,
            "UPDATE chat_sessions SET context_tokens = 285900, context_max = 1000000 WHERE id = ?1",
            [&of_run],
        )?;
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO runs (id, task_id, session_id, state, origin, started_at, updated_at) VALUES ('RCTX', ?1, ?2, 'done', 'app', 1, 1)",
            [&task, &of_run],
        )
    })
    .await
    .unwrap();
    let listed = tting_task_manager_runs::rpc(e.ctx.clone())
        .call("runs.list", json!({}))
        .await
        .unwrap();
    let sized: Vec<&Value> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| !r["context"].is_null())
        .collect();
    assert_eq!(sized.len(), 1);
    assert_eq!(sized[0]["session_id"], session);
    assert_eq!(
        sized[0]["context"],
        json!({"tokens": 285_900, "max": 1_000_000})
    );
}

#[tokio::test]
async fn a_follow_up_to_a_run_carries_its_files() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "첨부").await;
    let (a, _) = two_runs(&e, &t).await;
    let say = json!({"run": a.id, "text": "이 표대로", "files": ["F1"]});
    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    rpc.call("runs.reply", say).await.unwrap();
    let last = e.fake.sends.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last, (a.session_id.unwrap(), "이 표대로".to_string()));
    assert_eq!(*e.fake.files.lock().unwrap(), ["F1"]);
}

#[tokio::test]
async fn a_run_model_changes_and_work_carries_over() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "모델").await;
    let (a, _) = two_runs(&e, &t).await;
    let sid = a.session_id.clone().unwrap();
    let pool = e.ctx.app_sqlite().unwrap();
    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    let to = |m: &str| json!({"run": a.id, "model": m});
    let sent = || e.fake.sends.lock().unwrap().len();

    // 쉬는 중 · 같은 엔진: 세션 모델만 바뀌고 이월 · 메시지 없음
    let before = sent();
    let r = rpc
        .call("runs.set_model", to("claude-haiku-5-5"))
        .await
        .unwrap();
    assert_eq!(r["model"], "claude-haiku-5-5");
    let s = tting_task_manager_chat::store::get(pool, &sid)
        .await
        .unwrap();
    assert_eq!(s.model.as_deref(), Some("claude-haiku-5-5"));
    assert!(e.fake.handoffs.lock().unwrap().is_empty());
    assert_eq!(sent(), before);

    // 일하는 중: 지난 대화를 넘기고 이어서 하라고 보낸다
    e.fake.busy.store(true, std::sync::atomic::Ordering::SeqCst);
    rpc.call("runs.set_model", to("agy:gemini-4-neon-high"))
        .await
        .unwrap();
    e.fake
        .busy
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        *e.fake.handoffs.lock().unwrap(),
        [(sid.clone(), "agy:gemini-4-neon-high".to_string())]
    );
    let last = e.fake.sends.lock().unwrap().last().cloned().unwrap();
    assert!(last.1.contains("agy:gemini-4-neon-high"), "{last:?}");
    assert_eq!(
        run(&e, &a.id).await.model.as_deref(),
        Some("agy:gemini-4-neon-high")
    );

    // 같은 모델은 아무것도 하지 않고, 잘못된 이름 · 끝난 할 일은 막는다
    rpc.call("runs.set_model", to("agy:gemini-4-neon-high"))
        .await
        .unwrap();
    assert_eq!(e.fake.handoffs.lock().unwrap().len(), 1);
    assert!(rpc.call("runs.set_model", to("bad model")).await.is_err());
    tting_task_manager_app::finish::move_to(pool, &t, "done")
        .await
        .unwrap();
    assert!(
        rpc.call("runs.set_model", to("claude-opus-5-5"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn an_edited_goal_reaches_the_ai_now_or_with_the_next_message() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "목표").await;
    let (a, _) = two_runs(&e, &t).await;
    let sid = a.session_id.clone().unwrap();
    let pool = e.ctx.app_sqlite().unwrap();
    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    let to = |note: &str| json!({"run": a.id, "note": note});
    let sent = || e.fake.sends.lock().unwrap().len();
    let waiting = || async {
        let sid = sid.clone();
        pool.read(move |c| {
            tting_task_manager_db::scalar::<Option<String>, _>(
                c,
                "SELECT tell_next FROM chat_sessions WHERE id = ?1",
                [sid],
            )
        })
        .await
        .unwrap()
    };

    // 일하는 중: 바로 알린다
    model::set_state(pool, &a.id, "working", None)
        .await
        .unwrap();
    let r = rpc
        .call("runs.set_note", to("  표로 정리한다\n"))
        .await
        .unwrap();
    assert_eq!(r["note"], "표로 정리한다");
    let last = e.fake.sends.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last.0, sid);
    assert!(last.1.contains("표로 정리한다"), "{last:?}");
    assert_eq!(waiting().await, None);

    // 멈춘 뒤: 말을 걸지 않고 다음 메시지에 붙일 글로 적어 둔다
    model::set_state(pool, &a.id, "stopped", None)
        .await
        .unwrap();
    let before = sent();
    rpc.call("runs.set_note", to("그림으로 정리한다"))
        .await
        .unwrap();
    assert_eq!(sent(), before);
    assert!(waiting().await.unwrap().contains("그림으로 정리한다"));
    assert_eq!(run(&e, &a.id).await.state, "stopped");

    // 빈 목표와 끝난 할 일은 막고, 같은 목표는 아무것도 하지 않는다
    assert!(rpc.call("runs.set_note", to(" \n")).await.is_err());
    rpc.call("runs.set_note", to("그림으로 정리한다"))
        .await
        .unwrap();
    tting_task_manager_app::finish::move_to(pool, &t, "done")
        .await
        .unwrap();
    assert!(rpc.call("runs.set_note", to("또 다른 목표")).await.is_err());
    assert_eq!(
        run(&e, &a.id).await.note.as_deref(),
        Some("그림으로 정리한다")
    );
}

#[tokio::test]
async fn nudges_then_waiting_and_unfinished_restores() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "넛지").await;
    let (a, b) = two_runs(&e, &t).await;
    let s = a.session_id.clone().unwrap();
    let svc = service(&e.ctx);
    let done = json!({"type": "done", "sessionId": s, "text": "생각해 봤어요", "costUsd": 0.0, "isError": false, "subtype": "success", "continues": false});
    for i in 1..=2 {
        svc.on_chat_event(&done).await.unwrap();
        assert_eq!(run(&e, &a.id).await.nudges, i);
    }
    assert!(
        e.fake
            .sends
            .lock()
            .unwrap()
            .iter()
            .filter(|(x, m)| *x == s && m.contains("without a result"))
            .count()
            == 2
    );
    svc.on_chat_event(&done).await.unwrap();
    let r = run(&e, &a.id).await;
    assert_eq!(
        (r.state.as_str(), r.waiting_for.as_deref()),
        ("waiting", Some("answer"))
    );
    // 미완으로 끝내면 FinishAsk 없이 원래 상태로
    svc.stop(&b.id).await.unwrap();
    call(
        &e,
        "run_done",
        json!({"run": a.id, "summary": "권한이 없어 못 끝냄", "unfinished": true}),
        Some(&s),
    )
    .await
    .unwrap();
    let item = tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), &t)
        .await
        .unwrap();
    assert_eq!(item.status.as_deref(), Some("todo"));
    assert!(item.meta.get("finish_ask").is_none());
    // Restart: 끝난 Run 을 다시 working 으로
    let r = svc.restart(&a.id).await.unwrap();
    assert_eq!(r.state, "working");
}

#[tokio::test]
async fn recover_and_schedule() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "복구").await;
    let (a, _) = two_runs(&e, &t).await;
    let svc = service(&e.ctx);
    let pool = e.ctx.app_sqlite().unwrap();
    model::patch(
        pool,
        &a.id,
        &json!({"resumes": tting_task_manager_runs::testing::MAX_RESUMES}),
    )
    .await
    .unwrap();
    svc.recover().await.unwrap();
    assert_eq!(run(&e, &a.id).await.state, "stopped");

    let monday_nine = tting_task_manager_runs::testing::Recur::Weekly {
        weekdays: vec![1],
        at_minute: 540,
    };
    let now = monday_nine.next_after(chrono::Utc::now()).unwrap() + chrono::Duration::minutes(2);
    let s = tting_task_manager_runs::testing::schedules::save(
        &e.ctx,
        tting_task_manager_runs::testing::schedules::SaveArgs {
            id: None,
            title: "주간 리포트".into(),
            note: "지난주 지표 정리".into(),
            enabled: true,
            role: Some("pm".into()),
            model: None,
            recur: monday_nine,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        tting_task_manager_runs::testing::schedules::tick(&e.ctx, now)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        tting_task_manager_runs::testing::schedules::tick(&e.ctx, now)
            .await
            .unwrap(),
        0,
        "하루 한 번"
    );
    let runs = model::list(pool, &model::ListFilter::default())
        .await
        .unwrap();
    let r = runs
        .iter()
        .find(|r| r.schedule_id.as_deref() == Some(s.id.as_str()))
        .unwrap();
    assert_eq!(r.origin, "schedule");
    assert_eq!(r.role.as_deref(), Some("pm"));
}

#[tokio::test]
async fn merge_moves_runs() {
    let Some(e) = env().await else { return };
    let keep = task(&e.ctx, "남길 일").await;
    let gone = task(&e.ctx, "합칠 일").await;
    let r = call(
        &e,
        "run_request",
        json!({"ref": format!("#{gone}"), "note": "조사"}),
        None,
    )
    .await
    .unwrap();
    let v = tting_task_manager_runs::rpc(e.ctx.clone())
        .call(
            "app.merge",
            json!({"keep": format!("#{keep}"), "merge": [format!("#{gone}")]}),
        )
        .await
        .unwrap();
    assert_eq!(v["merged"][0], format!("#{gone}"));
    let moved = run(&e, r["run"].as_str().unwrap()).await;
    assert_eq!(moved.task_id, keep);
    assert_eq!(moved.merged_from.as_deref(), Some("합칠 일"));
    let db = e.ctx.app_sqlite().unwrap();
    assert!(tting_task_manager_app::tasks::get(db, &gone).await.is_err());
    let rows = db.outbox_since(0, 1000).await.unwrap();
    let has = |table: &str, key: &str, op: Op| {
        rows.iter()
            .any(|x| x.table == table && x.key == key && x.op == op)
    };
    assert!(
        has("runs", &moved.id, Op::Upsert),
        "Run 이동도 색인에 알린다"
    );
    assert!(has("items", &gone, Op::Delete));
}

#[tokio::test]
async fn live_lists_one_line_per_task_in_its_workspace() {
    let Some(e) = env().await else {
        return;
    };
    let t = task(&e.ctx, "정산 보고서").await;
    let (a, b) = two_runs(&e, &t).await;
    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    let live = |ws: &'static str| {
        let rpc = &rpc;
        async move {
            let v = rpc.call("runs.live", json!({ "workspace": ws })).await;
            v.unwrap()["items"].as_array().unwrap().clone()
        }
    };
    // 시험 할 일은 workspace 를 주지 않아 `default` 에 있다
    let items = live("default").await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["kind"], "working");
    assert_eq!(items[0]["review"], false);
    assert_eq!(items[0]["ref"], format!("#{t}"));
    assert_eq!(items[0]["title"], "정산 보고서");

    // 결과 확인을 기다리는 Run 이 도는 Run 보다 먼저다
    let pending = json!({"pending_result": true});
    model::patch(e.ctx.app_sqlite().unwrap(), &a.id, &pending)
        .await
        .unwrap();
    let items = live("default").await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["kind"], "result");
    assert_eq!(items[0]["run"], a.id);
    // 화면은 검토에 두지만 저장된 상태는 그대로다
    assert_eq!(items[0]["review"], true);
    let item = tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), &t);
    assert_ne!(item.await.unwrap().status.as_deref(), Some("in_review"));

    assert!(live("acme").await.is_empty());

    // heading 목록은 Run 마다 한 줄이다
    let ws = Some("default".to_string());
    let each = tting_task_manager_runs::live_entries(&e.ctx, ws)
        .await
        .unwrap();
    assert_eq!(each.len(), 2);
    assert!(each.iter().all(|l| l.since.is_some()));

    // Run 목록도 같은 표시와 할 일의 상태를 준다
    let marks = || async {
        let v = rpc
            .call("runs.list", json!({ "task": format!("#{t}") }))
            .await;
        let items = v.unwrap()["items"].as_array().unwrap().clone();
        let of = |id: &str| items.iter().find(|r| r["id"] == id).unwrap().clone();
        (of(&a.id), of(&b.id))
    };
    let (ra, rb) = marks().await;
    assert_eq!(ra["live"], "result");
    assert_eq!(rb["live"], "working");
    assert_eq!(ra["task_title"], "정산 보고서");
    assert_eq!(ra["task_status"], "in_progress");

    let done = json!({"run": a.id});
    rpc.call("runs.accept", done).await.unwrap();
    assert_eq!(marks().await.0["live"], "working");
    assert_eq!(live("default").await[0]["kind"], "working");
}

/// 할 일 대화의 답이 끝난 뒤 그 방을 열지 않았으면 그 할 일에 「답 옴」(`answered`)이 붙고, 방을 열면(`chat.seen`) 사라진다.
#[tokio::test]
async fn an_unseen_answer_in_the_task_chat_marks_its_task_until_the_room_is_opened() {
    use tting_task_manager_chat::store as chat;
    let Some(e) = env().await else {
        return;
    };
    let db = e.ctx.app_sqlite().unwrap().clone();
    let t = task(&e.ctx, "보존 기간 검토").await;
    let room = chat::create(
        &db,
        tting_task_manager_chat::NewSession {
            kind: "app".into(),
            task_id: Some(t.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    let chat_rpc = tting_task_manager_chat::rpc(e.ctx.clone());
    let live = || live_now(&rpc);
    let seen = || async {
        let args = json!({ "session": room.id });
        chat_rpc.call("chat.seen", args).await.unwrap();
        // 다음 답이 끝나는 때는 방을 연 때보다 뒤다 (시각은 밀리초)
        tokio::time::sleep(Duration::from_millis(5)).await;
    };

    // 이 기능이 들어오기 전에 끝난 답(끝난 때를 남기지 않았다)은 읽은 것이다
    chat::add_message(&db, &room.id, "assistant", Some("옛 답"), json!({}))
        .await
        .unwrap();
    chat::finish_turn(&db, &room.id, 0.0, false).await.unwrap();
    assert!(live().await.is_empty());

    // 답이 끝났고 방을 열지 않았다
    chat::mark_answered(&db, &room.id, false).await.unwrap();
    let items = live().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["kind"], "answered");
    assert_eq!(items[0]["ref"], format!("#{t}"));
    assert_eq!(items[0]["title"], "보존 기간 검토");
    assert_eq!(items[0]["session"], room.id);
    assert!(items[0]["run"].is_null());
    // heading 「진행 중인 작업」의 줄(Run · 승인 · 답하고 있는 대화)에는 들지 않는다
    let heading = tting_task_manager_runs::live_entries(&e.ctx, None)
        .await
        .unwrap();
    assert!(heading.is_empty());
    let chats = tting_task_manager_runs::live_chats(&e.ctx, None)
        .await
        .unwrap();
    assert!(chats.is_empty());

    // 방을 열면 읽음이고, 다시 켜도(같은 DB) 그대로다
    seen().await;
    assert!(live().await.is_empty());

    // 방을 보고 있는 동안 끝난 답: 끝나자마자 화면이 다시 읽음을 남긴다
    chat::mark_answered(&db, &room.id, false).await.unwrap();
    seen().await;
    assert!(live().await.is_empty());

    // 방을 닫은 뒤 온 새 답은 다시 안 읽은 답이다
    chat::mark_answered(&db, &room.id, false).await.unwrap();
    assert_eq!(live().await[0]["kind"], "answered");

    // 같은 할 일의 도는 Run 보다는 급하고, 결과 확인을 기다리는 Run 보다는 덜 급하다
    let (a, _) = two_runs(&e, &t).await;
    let items = live().await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["kind"], "answered");
    let pending = json!({"pending_result": true});
    model::patch(&db, &a.id, &pending).await.unwrap();
    let items = live().await;
    assert_eq!(items[0]["kind"], "result");
    assert_eq!(items[0]["run"], a.id);

    // 지운 대화의 답은 표시하지 않는다
    rpc.call("runs.accept", json!({"run": a.id})).await.unwrap();
    assert_eq!(live().await[0]["kind"], "answered");
    chat::soft_delete(&db, &room.id).await.unwrap();
    assert_eq!(live().await[0]["kind"], "working");
}

/// 작업 현황: 끊긴 답 · 끝난 Run · 끝난 답과 그 줄에 붙는 것들.
#[tokio::test]
async fn cut_off_and_ended_work_is_listed_with_what_it_left() {
    use tting_task_manager_chat::store as chat;
    let Some(e) = env().await else { return };
    let db = e.ctx.app_sqlite().unwrap().clone();
    let t = task(&e.ctx, "정산 보고서").await;
    let (a, b) = two_runs(&e, &t).await;
    let since = chrono::Utc::now() - chrono::Duration::hours(1);
    let room = |title: &str, parent: Option<String>| {
        chat::create(
            &db,
            tting_task_manager_chat::NewSession {
                kind: "app".into(),
                title: Some(title.into()),
                parent_session_id: parent,
                workspace: Some("default".into()),
                ..Default::default()
            },
        )
    };
    let main = room("가을 행사", None).await.unwrap();
    let child = room("가격 조사", Some(main.id.clone())).await.unwrap();
    let (cut, file) = (main.id.clone(), child.id.clone());
    db.write(move |tx| {
        tting_task_manager_db::exec(
            tx,
            "UPDATE chat_sessions SET interrupted_at = 1766300000000 WHERE id = ?1",
            [&cut],
        )?;
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO chat_files (id, session_id, path, kind, created_at) VALUES ('f', ?1, '/x/가격표.md', 'doc', 1)",
            [&file],
        )
    })
    .await
    .unwrap();
    chat::mark_answered(&db, &child.id, false).await.unwrap();

    let ws = || Some("default".to_string());
    let cut = tting_task_manager_runs::live_interrupted(&e.ctx, ws())
        .await
        .unwrap();
    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0].session.as_deref(), Some(main.id.as_str()));

    let ended = || tting_task_manager_runs::live_ended(&e.ctx, ws(), since);
    let rows = ended().await.unwrap();
    assert_eq!(rows.len(), 1, "도는 Run 은 끝난 일이 아니다: {rows:?}");
    let details = tting_task_manager_runs::live_details(&e.ctx, &[&rows[0].live])
        .await
        .unwrap();
    assert_eq!(details[0].output.as_deref(), Some("가격표.md"));
    assert_eq!(details[0].parent.as_deref(), Some(main.id.as_str()));

    let rpc = tting_task_manager_runs::rpc(e.ctx.clone());
    let pending = json!({"pending_result": true});
    model::set_state(&db, &a.id, "done", None).await.unwrap();
    model::patch(&db, &a.id, &pending).await.unwrap();
    assert_eq!(
        ended().await.unwrap().len(),
        1,
        "결과를 확인하기 전에는 내 차례다"
    );
    rpc.call("runs.accept", json!({"run": a.id})).await.unwrap();
    let error = json!({"last_error": "worktree conflict"});
    model::patch(&db, &b.id, &error).await.unwrap();
    model::set_state(&db, &b.id, "failed", None).await.unwrap();
    let rows = ended().await.unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let of = |id: &str| {
        rows.iter()
            .find(|r| r.live.run.as_deref() == Some(id))
            .unwrap()
    };
    assert!(of(&a.id).seen, "확인한 결과는 본 것이다");
    assert!(of(&b.id).failed);
    assert_eq!(of(&b.id).error.as_deref(), Some("worktree conflict"));

    // 오류로 끝난 답은 실패이고 까닭이 붙는다
    let limit = "You have hit your usage limit";
    chat::add_message(&db, &child.id, "assistant", Some(limit), json!({}))
        .await
        .unwrap();
    chat::mark_answered(&db, &child.id, true).await.unwrap();
    let rows = ended().await.unwrap();
    let row = rows.iter().find(|r| r.live.run.is_none()).unwrap();
    assert!(row.failed);
    assert_eq!(row.error.as_deref(), Some(limit));
}

/// 시험 할 일은 workspace 를 주지 않아 `default` 에 있다
async fn live_now(rpc: &tting_task_manager_server_kit::Rpc) -> Vec<Value> {
    let v = rpc
        .call("runs.live", json!({ "workspace": "default" }))
        .await;
    v.unwrap()["items"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_task_from_linear_already_has_its_ticket() {
    let Some(e) = env().await else { return };
    let url = "https://linear.app/acme/issue/OPS-7";
    let new = tting_task_manager_app::tasks::NewTask {
        title: "배포 점검".into(),
        source: Some("linear".into()),
        source_id: Some("OPS-7".into()),
        url: Some(url.into()),
        ..Default::default()
    };
    let db = e.ctx.app_sqlite().unwrap();
    let t = tting_task_manager_app::tasks::create(db, new)
        .await
        .unwrap()
        .id;
    let (a, _) = two_runs(&e, &t).await;
    let session = a.session_id.clone().unwrap();
    let args = json!({"run": a.id, "title": "새 티켓", "description": "x"});
    let out = call(&e, "run_ticket", args, Some(&session)).await.unwrap();
    assert_eq!(out["created"], false);
    assert_eq!(out["ticket_ref"], "OPS-7");
    assert_eq!(out["ticket_url"], url);
}

/// 턴 끝. 결과 도구를 부르지 않았다.
fn turn_end(session: &str) -> Value {
    json!({"type": "done", "sessionId": session, "text": "답", "costUsd": 0.0, "isError": false, "subtype": "success", "continues": false})
}

fn nudged(e: &Env, session: &str) -> usize {
    let sends = e.fake.sends.lock().unwrap();
    sends
        .iter()
        .filter(|(s, m)| s == session && m.contains("without a result"))
        .count()
}

async fn used_tool(e: &Env, session: &str, name: &str) {
    let meta = json!({"tool": {"id": name, "name": name, "input": {}}});
    tting_task_manager_chat::store::add_message(
        e.ctx.app_sqlite().unwrap(),
        session,
        "tool",
        Some(name),
        meta,
    )
    .await
    .unwrap();
}

async fn item(e: &Env, t: &str) -> tting_task_manager_app::tasks::Item {
    tting_task_manager_app::tasks::get(e.ctx.app_sqlite().unwrap(), t)
        .await
        .unwrap()
}

/// 끝난 Run 의 작업 폴더는 뒤에서 치운다.
async fn gone(dir: &Path) {
    for _ in 0..200 {
        if !dir.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const PR: &str = "https://github.com/o/r/pull/49";

#[tokio::test]
async fn an_answer_after_the_result_asks_for_no_new_result() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "전환").await;
    let (a, b) = two_runs(&e, &t).await;
    let (sa, sb) = (a.session_id.clone().unwrap(), b.session_id.clone().unwrap());
    let svc = service(&e.ctx);
    let pr = json!({"run": a.id, "pr_url": PR, "summary": "S1"});
    call(&e, "run_pr", pr, Some(&sa)).await.unwrap();
    assert!(run(&e, &a.id).await.pending_result);

    // 다른 Run 이 도는 동안: 물음에 답만 하면 확인을 기다리던 그대로다
    svc.reply(&a.id, "배포 순서가 어떻게 돼?").await.unwrap();
    assert_eq!(run(&e, &a.id).await.state, "working");
    used_tool(&e, &sa, "Bash").await;
    svc.on_chat_event(&turn_end(&sa)).await.unwrap();
    let ra = run(&e, &a.id).await;
    assert_eq!(
        (ra.state.as_str(), ra.pending_result, ra.nudges),
        ("done", true, 0)
    );
    assert_eq!(ra.summary.as_deref(), Some("S1"));
    assert_eq!(nudged(&e, &sa), 0);

    // 마지막 Run: 「끝낼까요」와 In Review 도 그대로다
    let done = json!({"run": b.id, "summary": "S2"});
    call(&e, "run_done", done, Some(&sb)).await.unwrap();
    let ask = item(&e, &t).await.meta["finish_ask"].clone();
    assert_eq!(ask["run"], json!(b.id));
    svc.reply(&b.id, "적재는 어디서 확인해?").await.unwrap();
    let asked = item(&e, &t).await;
    assert_eq!(asked.status.as_deref(), Some("in_progress"));
    assert!(asked.meta.get("finish_ask").is_none());
    svc.on_chat_event(&turn_end(&sb)).await.unwrap();
    let answered = item(&e, &t).await;
    assert_eq!(answered.status.as_deref(), Some("in_review"));
    assert_eq!(answered.meta["finish_ask"], ask);
    assert_eq!(run(&e, &b.id).await.state, "done");
    assert_eq!(nudged(&e, &sb), 0);

    // 그 말 뒤에 파일을 썼으면 새 결과를 내야 한다
    svc.reply(&b.id, "이것도 고쳐 줘").await.unwrap();
    used_tool(&e, &sb, "Edit").await;
    svc.on_chat_event(&turn_end(&sb)).await.unwrap();
    assert_eq!(nudged(&e, &sb), 1);
    assert_eq!(run(&e, &b.id).await.state, "working");
}

#[tokio::test]
async fn the_same_pr_again_is_not_a_new_result() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "전환").await;
    let (a, _b) = two_runs(&e, &t).await;
    let sa = a.session_id.clone().unwrap();
    let svc = service(&e.ctx);
    let pr = |summary: &str| json!({"run": a.id, "pr_url": PR, "summary": summary});
    call(&e, "run_pr", pr("S1"), Some(&sa)).await.unwrap();
    svc.accept(&a.id).await.unwrap();
    assert!(!run(&e, &a.id).await.pending_result);

    svc.reply(&a.id, "머지는 언제 해?").await.unwrap();
    let again = json!({"run": a.id, "pr_url": format!("{PR}/"), "summary": "답만 함"});
    let out = call(&e, "run_pr", again, Some(&sa)).await.unwrap();
    assert_eq!(out["repeated"], true);
    let ra = run(&e, &a.id).await;
    assert_eq!((ra.state.as_str(), ra.pending_result), ("done", false));
    assert_eq!(ra.summary.as_deref(), Some("S1"));

    // 고친 뒤 같은 PR 로 내면 새 결과다
    svc.reply(&a.id, "리뷰 반영해 줘").await.unwrap();
    used_tool(&e, &sa, "mcp__tting-task-manager__run_plan").await;
    let out = call(&e, "run_pr", pr("S2"), Some(&sa)).await.unwrap();
    assert!(out.get("repeated").is_none());
    let ra = run(&e, &a.id).await;
    assert_eq!((ra.state.as_str(), ra.pending_result), ("done", true));
    assert_eq!(ra.summary.as_deref(), Some("S2"));
}

#[tokio::test]
async fn a_commit_after_the_result_needs_a_new_result() {
    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "전환").await;
    let (a, _b) = two_runs(&e, &t).await;
    let sa = a.session_id.clone().unwrap();
    let svc = service(&e.ctx);
    let place = json!({"run": a.id, "project": "acme/ads-api", "branch": "feat/x"});
    let w = call(&e, "run_workspace", place.clone(), Some(&sa))
        .await
        .unwrap();
    let wt = Path::new(w["worktree"].as_str().unwrap()).to_path_buf();
    let pr = json!({"run": a.id, "pr_url": PR, "summary": "S1"});
    call(&e, "run_pr", pr, Some(&sa)).await.unwrap();
    gone(&wt).await;

    // 커밋이 그대로면 답만 한 것이다
    svc.reply(&a.id, "이 브랜치 이름이 뭐야?").await.unwrap();
    call(&e, "run_workspace", place, Some(&sa)).await.unwrap();
    svc.on_chat_event(&turn_end(&sa)).await.unwrap();
    assert_eq!(run(&e, &a.id).await.state, "done");
    gone(&wt).await;

    svc.reply(&a.id, "한 줄 더 고쳐 줘").await.unwrap();
    let again = json!({"run": a.id, "project": "acme/ads-api", "branch": "feat/x"});
    call(&e, "run_workspace", again, Some(&sa)).await.unwrap();
    std::fs::write(wt.join("more.txt"), "y").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-q", "-m", "more"]);
    svc.on_chat_event(&turn_end(&sa)).await.unwrap();
    assert_eq!(nudged(&e, &sa), 1);
    assert_eq!(run(&e, &a.id).await.state, "working");
}

fn pr_urls(r: &model::Run) -> Vec<(&str, Option<&str>)> {
    r.prs
        .iter()
        .map(|p| (p.url.as_str(), p.state.as_deref()))
        .collect()
}

/// #344: 한 Run 이 낸 PR 은 모두 남고, 상태는 할 일을 열 때 GitHub 에서 읽는다.
#[tokio::test]
async fn every_pr_of_a_run_is_kept_and_its_state_is_read() {
    use tting_task_manager_mcp::fake::FakeHttp;
    use tting_task_manager_runs::prs;

    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "전환").await;
    let (a, b) = two_runs(&e, &t).await;
    let (sa, sb) = (a.session_id.clone().unwrap(), b.session_id.clone().unwrap());
    let svc = service(&e.ctx);
    let db = e.ctx.app_sqlite().unwrap();
    let url = |n: u32| format!("https://github.com/acme/ads-api/pull/{n}");
    let pr = |run: &str, n: u32| json!({"run": run, "pr_url": url(n), "summary": "S"});

    // 같은 Run 이 PR 을 둘 냈다: 둘 다 남고 `pr_url` 은 마지막이다
    call(&e, "run_pr", pr(&a.id, 272), Some(&sa)).await.unwrap();
    svc.reply(&a.id, "남은 것도 이어서 해 줘").await.unwrap();
    call(&e, "run_pr", pr(&a.id, 273), Some(&sa)).await.unwrap();
    // 끝에 `/` 를 붙여 같은 PR 을 다시 내도 한 줄이다
    svc.reply(&a.id, "리뷰 반영해 줘").await.unwrap();
    let again = json!({"run": a.id, "pr_url": format!("{}/", url(273)), "summary": "S2"});
    call(&e, "run_pr", again, Some(&sa)).await.unwrap();
    call(&e, "run_pr", pr(&b.id, 49), Some(&sb)).await.unwrap();
    let ra = run(&e, &a.id).await;
    assert_eq!(
        pr_urls(&ra),
        [(url(272).as_str(), None), (url(273).as_str(), None)]
    );
    assert_eq!(ra.to_json()["prs"][1]["url"], url(273));
    assert!(ra.pr_url.as_deref().unwrap().starts_with(&url(273)));

    // GitHub 연결이 없으면 묻지 않고 상태도 없다
    let none = FakeHttp::default();
    assert_eq!(
        prs::refresh_with(db, &t, &none, "https://api.test", &[])
            .await
            .unwrap(),
        0
    );
    assert!(none.calls.lock().unwrap().is_empty());

    // 읽은 상태를 적는다. 읽지 못한 PR(#49)은 상태 없이 둔다
    let http = FakeHttp::default()
        .route(
            "GET",
            "/repos/acme/ads-api/pulls/272",
            json!({"state": "closed", "merged": true}),
        )
        .route(
            "GET",
            "/repos/acme/ads-api/pulls/273",
            json!({"state": "open", "draft": true}),
        );
    let tokens = ["tok".to_string()];
    let changed = prs::refresh_with(db, &t, &http, "https://api.test", &tokens)
        .await
        .unwrap();
    assert_eq!(changed, 2);
    assert_eq!(
        pr_urls(&run(&e, &a.id).await),
        [
            (url(272).as_str(), Some("merged")),
            (url(273).as_str(), Some("draft"))
        ]
    );
    assert_eq!(pr_urls(&run(&e, &b.id).await), [(url(49).as_str(), None)]);
    assert_eq!(http.calls.lock().unwrap().len(), 3);

    // 방금 읽은 PR 은 다시 묻지 않는다 (읽지 못한 것만 다시 묻는다)
    prs::refresh_with(db, &t, &http, "https://api.test", &tokens)
        .await
        .unwrap();
    assert_eq!(http.calls.lock().unwrap().len(), 4);

    // 시간이 지나 다시 열면 머지된 것은 빼고 다시 읽는다: Draft 가 열림이 됐다
    db.write(|tx| {
        tx.execute("UPDATE run_prs SET checked_at = 0", [])
            .map_err(AppError::internal)?;
        Ok(())
    })
    .await
    .unwrap();
    let later = FakeHttp::default().route(
        "GET",
        "/repos/acme/ads-api/pulls/273",
        json!({"state": "open", "draft": false}),
    );
    let changed = prs::refresh_with(db, &t, &later, "https://api.test", &tokens)
        .await
        .unwrap();
    assert_eq!(changed, 1);
    let asked = later.calls.lock().unwrap().join("\n");
    assert!(!asked.contains("/pulls/272"), "{asked}");
    assert_eq!(
        pr_urls(&run(&e, &a.id).await)[1],
        (url(273).as_str(), Some("open"))
    );

    // 지운 Run 의 PR 은 읽지 않는다
    svc.delete(&b.id).await.unwrap();
    let gone = FakeHttp::default();
    db.write(|tx| {
        tx.execute("UPDATE run_prs SET checked_at = 0", [])
            .map_err(AppError::internal)?;
        Ok(())
    })
    .await
    .unwrap();
    prs::refresh_with(db, &t, &gone, "https://api.test", &tokens)
        .await
        .unwrap();
    assert!(!gone.calls.lock().unwrap().join("\n").contains("/pulls/49"));
}

/// 내보내기에 PR 이 모두 실리고, `prs` 가 없는 옛 내보내기는 `pr_url` 하나를 PR 로 들인다.
#[tokio::test]
async fn prs_travel_with_exported_runs() {
    use tting_task_manager_runs::transfer;
    use tting_task_manager_transfer::Mode;

    let Some(e) = env().await else { return };
    let t = task(&e.ctx, "전환").await;
    let (a, _b) = two_runs(&e, &t).await;
    let sa = a.session_id.clone().unwrap();
    let url = |n: u32| format!("https://github.com/acme/ads-api/pull/{n}");
    let pr = |n: u32| json!({"run": a.id, "pr_url": url(n), "summary": "S"});
    call(&e, "run_pr", pr(1), Some(&sa)).await.unwrap();
    service(&e.ctx).reply(&a.id, "하나 더").await.unwrap();
    call(&e, "run_pr", pr(2), Some(&sa)).await.unwrap();
    let db = e.ctx.app_sqlite().unwrap();
    let page = db
        .read(|c| transfer::page(c, None, 1_000_000))
        .await
        .unwrap();
    let rec = page
        .records
        .iter()
        .find(|r| r["id"] == a.id.as_str())
        .unwrap();
    assert_eq!(rec["prs"], json!([url(1), url(2)]));

    let task_id = t.clone();
    let old = json!({"id": "run-from-old-export", "task": task_id, "state": "done", "pr_url": url(7), "updated_at": "2026-12-01T00:00:00Z"});
    let new = json!({"id": "run-from-new-export", "task": t, "state": "done", "pr_url": url(9), "prs": [url(8), url(9)], "updated_at": "2026-12-01T00:00:00Z"});
    db.write(move |tx| {
        transfer::import(tx, &old, Mode::Merge)?;
        transfer::import(tx, &new, Mode::Merge)?;
        Ok(())
    })
    .await
    .unwrap();
    let runs = model::list(db, &model::ListFilter::default())
        .await
        .unwrap();
    let urls = |n: u32| -> Vec<String> {
        runs.iter()
            .find(|r| r.pr_url.as_deref() == Some(url(n).as_str()))
            .unwrap()
            .prs
            .iter()
            .map(|p| p.url.clone())
            .collect()
    };
    assert_eq!(urls(7), [url(7)]);
    assert_eq!(urls(9), [url(8), url(9)]);
}
