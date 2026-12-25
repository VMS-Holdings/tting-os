//! 작업 설계 · 배치 작업 DB 시험 (내 역할 · 여러 할 일에 Run · 예약 프롬프트 작업 · N분마다 예약).
//! Run 엔진은 가짜, 프롬프트 작업의 claude CLI 는 가짜 스크립트.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde_json::json;
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::testing::{Recur, jobs, schedules};
use tting_task_manager_runs::{TICKET_WAIT, model, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

async fn env(cfg: &str) -> Option<(Arc<Ctx>, TestCtx)> {
    let t = TestCtx::sqlite(cfg).await;
    let ctx = t.ctx.clone();
    service_with(&ctx, Arc::new(FakeDriver::default()), TICKET_WAIT);
    Some((ctx, t))
}

async fn set_last_at(db: &tting_task_manager_db::Store, id: &str, ago: chrono::Duration) {
    let args = (id.to_owned(), tting_task_manager_db::Ms(Utc::now() - ago));
    db.write(move |tx| {
        tting_task_manager_db::exec(tx, "UPDATE batch_jobs SET last_at = ?2 WHERE id = ?1", args)
    })
    .await
    .unwrap();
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

#[tokio::test]
async fn custom_role_and_start_many() {
    let cfg = "roles:\n  reviewer: { title: 리뷰어, model: claude-sonnet-5-5 }\n";
    let Some((ctx, _t)) = env(cfg).await else {
        return;
    };
    for t in ["정산 A", "정산 B", "다른 일"] {
        task(&ctx, t).await;
    }
    let args = |role: &str| tting_task_manager_runs::testing::bulk::StartManyArgs {
        status: None,
        topic: None,
        q: Some("정산".into()),
        refs: None,
        note: "지난달 정산 차이를 찾아 정리".into(),
        role: Some(role.into()),
        model: None,
        limit: None,
        workspace: None,
    };
    let out = tting_task_manager_runs::testing::bulk::start_many(&ctx, args("reviewer"))
        .await
        .unwrap();
    assert_eq!(out["started"].as_array().unwrap().len(), 2, "{out}");
    assert!(out["skipped"].as_array().unwrap().is_empty());
    // 같은 명세의 살아 있는 Run 이 있으면 건너뛴다
    let again = tting_task_manager_runs::testing::bulk::start_many(&ctx, args("reviewer"))
        .await
        .unwrap();
    assert_eq!(again["skipped"].as_array().unwrap().len(), 2, "{again}");
    // 모르는 역할은 통째로 거절
    assert!(
        tting_task_manager_runs::testing::bulk::start_many(&ctx, args("ghost"))
            .await
            .is_err()
    );
    let runs = model::list(ctx.app_sqlite().unwrap(), &model::ListFilter::default())
        .await
        .unwrap();
    assert!(runs.iter().all(|r| r.role.as_deref() == Some("reviewer")));
}

#[tokio::test]
async fn every_n_minutes_schedule() {
    let Some((ctx, _t)) = env("{}").await else {
        return;
    };
    let s = schedules::save(
        &ctx,
        schedules::SaveArgs {
            id: None,
            title: "점검".into(),
            note: "알림 큐 길이 확인".into(),
            enabled: true,
            role: None,
            model: None,
            recur: Recur::Every { minutes: 30 },
        },
    )
    .await
    .unwrap();
    let v = s.view();
    assert_eq!(v["recur"], json!({"kind": "every", "minutes": 30}));
    let due = s.created_at + chrono::Duration::minutes(30);
    // heading 「진행 중인 작업」 아래의 다음 예약
    let next = tting_task_manager_runs::next_scheduled(&ctx)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (next["kind"].as_str(), next["title"].as_str()),
        (Some("schedule"), Some("점검"))
    );
    assert_eq!(next["at"], v["next_at"]);
    assert!(
        tting_task_manager_runs::running_jobs(&ctx)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        schedules::tick(&ctx, due - chrono::Duration::minutes(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        schedules::tick(&ctx, due + chrono::Duration::minutes(1))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        schedules::tick(&ctx, due + chrono::Duration::minutes(2))
            .await
            .unwrap(),
        0
    );
    let bad = schedules::save(
        &ctx,
        schedules::SaveArgs {
            id: None,
            title: "x".into(),
            note: "y".into(),
            enabled: true,
            role: None,
            model: None,
            recur: Recur::Cron {
                expr: "61 * * * *".into(),
            },
        },
    )
    .await;
    assert!(bad.is_err());
}

#[tokio::test]
async fn prompt_job_runs_with_read_tools_and_skips_missed() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let Some((ctx, t)) = env("{}").await else {
        return;
    };
    let bin = t.home.path().join("fake-claude");
    let log = t.home.path().join("args.txt");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\ncat > /dev/null\nprintf '%s\\n' '{{\"type\":\"result\",\"is_error\":false,\"result\":\"## 오늘\\n- 할 일 2개\",\"total_cost_usd\":0.001}}'\n",
            log.display()
        ),
    )
    .unwrap();
    assert!(
        std::process::Command::new("chmod")
            .arg("+x")
            .arg(&bin)
            .status()
            .unwrap()
            .success()
    );
    // SAFETY: 이 시험 바이너리에서 claude 를 띄우는 곳은 프롬프트 작업뿐이다
    unsafe { std::env::set_var("TTING_TASK_MANAGER_CLAUDE_BIN", &bin) };
    let job = jobs::save(
        &ctx,
        serde_json::from_value(json!({
            "title": "아침 요약", "prompt": "오늘 할 일을 세 줄로", "recur": {"kind": "every", "minutes": 60},
            "effort": "low", "tools": "read", "notify": false, "enabled": true
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    let id = job["id"].as_str().unwrap().to_string();
    assert!(job["next_at"].is_string());
    let pool = ctx.app_sqlite().unwrap();

    // 2시간 전이 기준이면 회차를 놓친 것 → 건너뜀
    set_last_at(pool, &id, chrono::Duration::hours(2)).await;
    assert_eq!(jobs::tick(&ctx, Utc::now()).await.unwrap(), 0);
    let h = jobs::history(&ctx, &id, None).await.unwrap();
    assert_eq!(h[0].state, "skipped");

    // 막 때가 되면 돈다
    set_last_at(pool, &id, chrono::Duration::minutes(61)).await;
    assert_eq!(jobs::tick(&ctx, Utc::now()).await.unwrap(), 1);
    let mut done = None;
    for _ in 0..50 {
        let h = jobs::history(&ctx, &id, Some(1)).await.unwrap();
        if h[0].state != "running" {
            done = Some(h[0].clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = done.expect("작업이 끝나야 한다");
    assert_eq!(r.state, "done", "{:?}", r.error);
    assert_eq!(r.output.as_deref(), Some("## 오늘\n- 할 일 2개"));
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(args.contains("--effort\nlow"));
    assert!(args.contains("mcp__tting-task-manager__list_tasks"));
    assert!(!args.contains("mcp__tting-task-manager__create_task"));
    assert!(args.contains("--permission-prompts\nnone"));
    // 도는 중에 또 누르면 거절, 끝난 뒤에는 된다
    let manual = jobs::run_now(&ctx, &id).await.unwrap();
    assert_eq!(manual.origin, "manual");
    let list = jobs::list(&ctx).await.unwrap();
    assert_eq!(list[0]["last"]["id"], json!(manual.id));
    jobs::delete(&ctx, &id).await.unwrap();
    assert!(jobs::list(&ctx).await.unwrap().is_empty());
}

fn every(role: &str) -> schedules::SaveArgs {
    schedules::SaveArgs {
        id: None,
        title: format!("{role} 점검"),
        note: format!("{role} 로 확인"),
        enabled: true,
        role: Some(role.into()),
        model: None,
        recur: Recur::Every { minutes: 30 },
    }
}

#[tokio::test]
async fn a_schedule_whose_role_was_turned_off_runs_without_a_role() {
    let Some((ctx, _t)) = env("roles:\n  life: { enabled: false }\n").await else {
        return;
    };
    assert!(schedules::save(&ctx, every("nobody")).await.is_err());
    let mut last = chrono::Utc::now();
    for role in ["life", "hr"] {
        last = schedules::save(&ctx, every(role)).await.unwrap().created_at;
    }
    let due = last + chrono::Duration::minutes(31);
    assert_eq!(schedules::tick(&ctx, due).await.unwrap(), 2);
    let runs = model::list(ctx.app_sqlite().unwrap(), &model::ListFilter::default())
        .await
        .unwrap();
    let role_of = |note: &str| {
        let run = runs.iter().find(|r| r.note.as_deref() == Some(note));
        run.unwrap().role.clone()
    };
    assert_eq!(role_of("life 로 확인"), None);
    assert_eq!(role_of("hr 로 확인").as_deref(), Some("hr"));
}

/// 지난 기본 역할: 모델 · 노력과 일정은 이어받은 역할로 가고, 지침을 고쳐 둔 역할은 내 역할로 남는다.
#[tokio::test]
async fn past_roles_carry_over_once() {
    let cfg = "roles:\n  pm: { model: claude-sonnet-5-5 }\n  design: { effort: high }\n";
    let t = TestCtx::sqlite(cfg).await;
    let ctx = t.ctx.clone();
    std::fs::write(ctx.paths.config_file(), cfg).unwrap();
    let copy = ctx.paths.user_skills_dir().join("roles/role-design");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("SKILL.md"), "## rules\n내 디자인 규칙\n").unwrap();
    std::fs::write(copy.join("preview.md"), "## 시안 규칙\n- {{preview_dir}}\n").unwrap();
    ctx.skills.reload();
    for role in ["pm", "design"] {
        schedules::save(&ctx, every(role)).await.unwrap();
    }
    for _ in 0..2 {
        tting_task_manager_runs::carry_past_roles(&ctx)
            .await
            .unwrap();
        let cfg = ctx.config();
        assert!(!cfg.roles.contains_key("pm"));
        assert_eq!(cfg.roles["planner"].model, "claude-sonnet-5-5");
        assert_eq!(
            (
                cfg.roles["design"].title.as_str(),
                cfg.roles["design"].effort.as_str()
            ),
            ("design", "high")
        );
        assert!(!cfg.roles.contains_key("designer"));
        assert_eq!(
            ctx.skills.get().section("roles/role-design", "rules"),
            Some("내 디자인 규칙\n### 시안 규칙\n- {{preview_dir}}")
        );
        let mut roles: Vec<_> = tting_task_manager_runs::schedules(&ctx)
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.role.unwrap())
            .collect();
        roles.sort();
        assert_eq!(roles, ["design", "planner"]);
    }
}

/// 지난 앱에서 만든 내 역할의 이름을 새 기본 역할이 쓴다: 지침 · 설정 · 일정 · 지난 Run 이 새 이름으로 함께 간다.
#[tokio::test]
async fn my_role_named_like_a_new_built_in_role_stays_mine() {
    let cfg = "roles:\n  marketing: { title: 우리 마케팅, effort: high, skills: { writing: true } }\n  my-marketing: { title: 다른 것 }\n  developer: { title: 손으로 쓴 이름 }\n  legal: { model: claude-sonnet-5-5 }\n";
    let Some((ctx, _t)) = env(cfg).await else {
        return;
    };
    std::fs::write(ctx.paths.config_file(), cfg).unwrap();
    let rules = |text: &str| [("rules".to_string(), text.to_string())].into();
    for (role, text) in [("marketing", "우리 규칙"), ("developer", "고친 규칙")] {
        let id = format!("roles/role-{role}");
        ctx.skills
            .write_user(&id, &rules(text), Some(role))
            .unwrap();
    }
    let at = schedules::save(&ctx, every("marketing"))
        .await
        .unwrap()
        .created_at;
    let due = at + chrono::Duration::minutes(31);
    assert_eq!(schedules::tick(&ctx, due).await.unwrap(), 1);

    for _ in 0..2 {
        tting_task_manager_runs::carry_past_roles(&ctx)
            .await
            .unwrap();
        let cfg = ctx.config();
        assert!(!cfg.roles.contains_key("marketing"));
        let mine = &cfg.roles["my-marketing-2"];
        assert_eq!(
            (mine.title.as_str(), mine.effort.as_str()),
            ("우리 마케팅", "high")
        );
        assert_eq!(mine.skills.get("writing"), Some(&true));
        assert_eq!(cfg.roles["my-marketing"].title, "다른 것");
        assert_eq!(cfg.roles["legal"].model, "claude-sonnet-5-5");
        assert!(cfg.roles.contains_key("developer") && !cfg.roles.contains_key("my-developer"));
        {
            let skills = ctx.skills.get();
            assert_eq!(
                skills.section("roles/role-my-marketing-2", "rules"),
                Some("우리 규칙")
            );
            assert!(!skills.has_user_copy("roles/role-marketing"));
            assert!(skills.has_user_copy("roles/role-developer"));
        }
        let runs = model::list(ctx.app_sqlite().unwrap(), &model::ListFilter::default())
            .await
            .unwrap();
        assert_eq!(runs[0].role.as_deref(), Some("my-marketing-2"));
        let plans = tting_task_manager_runs::schedules(&ctx).await.unwrap();
        assert_eq!(plans[0].role.as_deref(), Some("my-marketing-2"));
    }
}

/// 옮기다 끊긴 자리(설정만 · 일정까지 · 지침까지)마다 다음에 켤 때 이어서 끝낸다. 지운 역할이 남긴 폴더와 실험은 섞이지 않는다.
#[tokio::test]
async fn a_move_that_was_cut_off_is_finished_on_the_next_start() {
    let role = "{ title: 우리 영업, effort: high }";
    for step in 0..4 {
        let mut cfg = format!("roles:\n  sales: {role}\n  pm: {{ effort: low }}\n");
        if step > 0 {
            cfg += &format!("  my-sales-2: {role}\n");
        }
        let Some((ctx, _t)) = env(&cfg).await else {
            return;
        };
        std::fs::write(ctx.paths.config_file(), &cfg).unwrap();
        let folder = if step == 3 { "my-sales-2" } else { "sales" };
        for (role, text) in [("my-sales", "지운 역할"), (folder, "우리 규칙")] {
            let sections = [("rules".to_string(), text.to_string())].into();
            ctx.skills
                .write_user(&format!("roles/role-{role}"), &sections, Some(role))
                .unwrap();
        }
        let named = if step > 1 { "my-sales-2" } else { "sales" };
        let plan = schedules::save(&ctx, every("hr")).await.unwrap().id;
        ctx.app_sqlite()
            .unwrap()
            .write(move |tx| {
                tting_task_manager_db::exec(
                    tx,
                    "UPDATE run_schedules SET role = ?1 WHERE id = ?2",
                    (named, plan),
                )?;
                for (bench, body) in [("sales", "mine"), ("my-sales-2", "stale")] {
                    let row = (format!("role:{bench}"), body);
                    let sql = "INSERT INTO lab_benches (id, body) VALUES (?1, ?2)";
                    tting_task_manager_db::exec(tx, sql, row)?;
                }
                Ok(())
            })
            .await
            .unwrap();

        for _ in 0..2 {
            tting_task_manager_runs::carry_past_roles(&ctx)
                .await
                .unwrap();
        }
        let cfg = ctx.config();
        let names: Vec<&str> = cfg.roles.keys().map(String::as_str).collect();
        assert_eq!(names, ["my-sales-2", "planner"], "{step}");
        {
            let skills = ctx.skills.get();
            assert_eq!(
                skills.section("roles/role-my-sales-2", "rules"),
                Some("우리 규칙"),
                "{step}"
            );
            assert!(!skills.has_user_copy("roles/role-sales"), "{step}");
        }
        let plans = tting_task_manager_runs::schedules(&ctx).await.unwrap();
        assert_eq!(plans[0].role.as_deref(), Some("my-sales-2"), "{step}");
    }
}
