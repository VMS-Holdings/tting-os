//! 작업 설계 · 배치 작업 DB 시험 (내 역할 · 여러 할 일에 Run · 예약 프롬프트 작업 · N분마다 예약).
//! `TTING_OS_TEST_PG_URL` 일 때만 돈다. Run 엔진은 가짜, 프롬프트 작업의 claude CLI 는 가짜 스크립트.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_config::{Config, Paths};
use tting_os_db::Db;
use tting_os_runs::recur::Recur;
use tting_os_runs::{Driver, jobs, model, schedules, service};
use tting_os_runtime::Ctx;
use tting_os_testkit::repo_root;

struct Idle;

#[async_trait]
impl Driver for Idle {
    async fn send(&self, _session: &str, _text: &str, _meta: Value) -> AppResult<()> {
        Ok(())
    }
    fn stop(&self, _session: &str) -> bool {
        true
    }
    fn is_busy(&self, _session: &str) -> bool {
        false
    }
    async fn restart(&self, _session: &str, _message: Option<&str>) -> AppResult<bool> {
        Ok(false)
    }
    async fn handoff(&self, _session: &str, _model: &str) -> AppResult<()> {
        Ok(())
    }
}

async fn env(cfg: Config) -> Option<(Arc<Ctx>, tempfile::TempDir)> {
    let pool = tting_os_db::testing_db(Db::App).await?;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path().join("home"), repo_root());
    let ctx = Ctx::for_test(paths, cfg, Some(pool), None, None);
    service(&ctx).set_driver(Arc::new(Idle));
    Some((ctx, tmp))
}

async fn task(ctx: &Arc<Ctx>, title: &str) -> String {
    tting_os_app::tasks::create(
        ctx.app().unwrap(),
        tting_os_app::tasks::NewTask {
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
    let cfg: Config =
        serde_yaml::from_str("roles:\n  reviewer: { title: 리뷰어, model: claude-sonnet-5-5 }\n")
            .unwrap();
    let Some((ctx, _tmp)) = env(cfg).await else {
        return;
    };
    for t in ["정산 A", "정산 B", "다른 일"] {
        task(&ctx, t).await;
    }
    let args = |role: &str| tting_os_runs::bulk::StartManyArgs {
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
    let out = tting_os_runs::bulk::start_many(&ctx, args("reviewer"))
        .await
        .unwrap();
    assert_eq!(out["started"].as_array().unwrap().len(), 2, "{out}");
    assert!(out["skipped"].as_array().unwrap().is_empty());
    // 같은 명세의 살아 있는 Run 이 있으면 건너뛴다
    let again = tting_os_runs::bulk::start_many(&ctx, args("reviewer"))
        .await
        .unwrap();
    assert_eq!(again["skipped"].as_array().unwrap().len(), 2, "{again}");
    // 모르는 역할은 통째로 거절
    assert!(
        tting_os_runs::bulk::start_many(&ctx, args("ghost"))
            .await
            .is_err()
    );
    let runs = model::list(ctx.app().unwrap(), &model::ListFilter::default())
        .await
        .unwrap();
    assert!(runs.iter().all(|r| r.role.as_deref() == Some("reviewer")));
}

#[tokio::test]
async fn every_n_minutes_schedule() {
    let Some((ctx, _tmp)) = env(Config::default()).await else {
        return;
    };
    let s = schedules::save(
        &ctx,
        schedules::SaveArgs {
            id: None,
            title: "점검".into(),
            note: "알림 큐 길이 확인".into(),
            weekdays: vec![],
            at_minute: 0,
            enabled: true,
            role: None,
            model: None,
            recur: Some(Recur::Every { minutes: 30 }),
        },
    )
    .await
    .unwrap();
    assert!(s.weekdays.is_empty());
    let v = s.view();
    assert_eq!(v["recur"], json!({"kind": "every", "minutes": 30}));
    let due = s.created_at + chrono::Duration::minutes(30);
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
            weekdays: vec![],
            at_minute: 0,
            enabled: true,
            role: None,
            model: None,
            recur: Some(Recur::Cron {
                expr: "61 * * * *".into(),
            }),
        },
    )
    .await;
    assert!(bad.is_err());
}

#[tokio::test]
async fn prompt_job_runs_with_read_tools_and_skips_missed() {
    if !tting_os_platform::runs_shebang_scripts() {
        return;
    }
    let Some((ctx, tmp)) = env(Config::default()).await else {
        return;
    };
    let bin = tmp.path().join("fake-claude");
    let log = tmp.path().join("args.txt");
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
    unsafe { std::env::set_var("TTING_OS_CLAUDE_BIN", &bin) };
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
    let pool = ctx.app().unwrap();

    // 2시간 전이 기준이면 회차를 놓친 것 → 건너뜀
    tting_os_db::sqlx::query(
        "UPDATE batch_jobs SET last_at = now() - interval '2 hours' WHERE id = $1",
    )
    .bind(&id)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(jobs::tick(&ctx, Utc::now()).await.unwrap(), 0);
    let h = jobs::history(&ctx, &id, None).await.unwrap();
    assert_eq!(h[0].state, "skipped");

    // 막 때가 되면 돈다
    tting_os_db::sqlx::query(
        "UPDATE batch_jobs SET last_at = now() - interval '61 minutes' WHERE id = $1",
    )
    .bind(&id)
    .execute(pool)
    .await
    .unwrap();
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
    assert!(args.contains("mcp__tting-os__list_tasks"));
    assert!(!args.contains("mcp__tting-os__create_task"));
    assert!(args.contains("--permission-prompts\nnone"));
    // 도는 중에 또 누르면 거절, 끝난 뒤에는 된다
    let manual = jobs::run_now(&ctx, &id).await.unwrap();
    assert_eq!(manual.origin, "manual");
    let list = jobs::list(&ctx).await.unwrap();
    assert_eq!(list[0]["last"]["id"], json!(manual.id));
    jobs::delete(&ctx, &id).await.unwrap();
    assert!(jobs::list(&ctx).await.unwrap().is_empty());
}
