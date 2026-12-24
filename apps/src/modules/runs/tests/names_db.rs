//! Run 이름 짓기. 모델은 가짜.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::json;
use tting_task_manager_app::tasks;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::testing::names::{Job, LiveNamer, Namer, drain, max_chars};
use tting_task_manager_runs::{NewRun, Run, TICKET_WAIT, model, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

/// 앞에서부터 하나씩 답한다. `None` 은 실패다.
struct Fake {
    says: Mutex<Vec<Option<&'static str>>>,
    asked: Mutex<Vec<(Job, Option<String>)>>,
}

impl Fake {
    fn new(says: &[Option<&'static str>]) -> Arc<Self> {
        Arc::new(Self {
            says: Mutex::new(says.to_vec()),
            asked: Mutex::default(),
        })
    }
}

#[async_trait]
impl Namer for Fake {
    async fn name(
        &self,
        _: &Arc<Ctx>,
        job: &Job,
        _: usize,
        too_long: Option<&str>,
    ) -> AppResult<String> {
        self.asked
            .lock()
            .unwrap()
            .push((job.clone(), too_long.map(str::to_owned)));
        let said = self.says.lock().unwrap().remove(0);
        said.map(str::to_owned)
            .ok_or_else(|| AppError::unavailable("not signed in"))
    }
}

async fn rig() -> (TestCtx, String) {
    let t = TestCtx::sqlite("language: ko").await;
    service_with(&t.ctx, Arc::new(FakeDriver::default()), TICKET_WAIT);
    let new = tasks::NewTask {
        title: "문의 응대".into(),
        ..Default::default()
    };
    let id = tasks::create(t.ctx.app_sqlite().unwrap(), new)
        .await
        .unwrap()
        .id;
    (t, id)
}

async fn add(t: &TestCtx, task: &str, note: &str) -> String {
    let new = NewRun {
        task_id: task.into(),
        note: note.into(),
        origin: "app".into(),
        ..Default::default()
    };
    model::insert(t.ctx.app_sqlite().unwrap(), &new)
        .await
        .unwrap()
        .id
}

async fn run(t: &TestCtx, id: &str) -> Run {
    model::get(t.ctx.app_sqlite().unwrap(), id).await.unwrap()
}

async fn go(t: &TestCtx, fake: &Arc<Fake>) -> usize {
    let namer: Arc<dyn Namer> = fake.clone();
    drain(&t.ctx, &namer).await.unwrap()
}

#[tokio::test]
async fn runs_of_one_task_are_named_apart() {
    let (t, task) = rig().await;
    let a = add(&t, &task, "문의가 늘어난 까닭을 찾는다").await;
    let b = add(&t, &task, "답장 초안을 쓴다").await;
    assert_eq!(run(&t, &a).await.name, None);
    let fake = Fake::new(&[Some("「원인 조사」"), Some("답장\n초안.")]);
    assert_eq!(go(&t, &fake).await, 2);
    assert_eq!(run(&t, &a).await.name.as_deref(), Some("원인 조사"));
    assert_eq!(run(&t, &b).await.name.as_deref(), Some("답장 초안"));
    let asked = fake.asked.lock().unwrap();
    assert_eq!(asked[0].0.task, "문의 응대");
    assert!(asked[0].0.others.is_empty());
    assert_eq!(asked[1].0.others, ["원인 조사"]);
}

#[tokio::test]
async fn a_long_name_is_asked_again_and_then_cut() {
    let (t, task) = rig().await;
    let long = "문의가 늘어난 까닭을 모두 찾기";
    let a = add(&t, &task, "까닭을 찾는다").await;
    let fake = Fake::new(&[Some(long), Some(long)]);
    assert_eq!(go(&t, &fake).await, 1);
    assert_eq!(fake.asked.lock().unwrap()[1].1.as_deref(), Some(long));
    let name = run(&t, &a).await.name.unwrap();
    assert!(
        name.starts_with("문의가") && name.chars().count() <= max_chars("ko") + 1,
        "{name}"
    );
}

#[tokio::test]
async fn a_name_in_another_language_is_asked_again() {
    let (t, task) = rig().await;
    let a = add(&t, &task, "画像を直す").await;
    let fake = Fake::new(&[Some("画像のなおし"), Some("그림 고치기")]);
    assert_eq!(go(&t, &fake).await, 1);
    assert_eq!(fake.asked.lock().unwrap()[1].1, None);
    assert_eq!(run(&t, &a).await.name.as_deref(), Some("그림 고치기"));
}

#[tokio::test]
async fn a_failure_is_not_retried_and_an_edited_goal_is_named_again() {
    let (t, task) = rig().await;
    let a = add(&t, &task, "까닭을 찾는다").await;
    let at = run(&t, &a).await.updated_at;
    assert_eq!(go(&t, &Fake::new(&[None])).await, 1);
    assert_eq!(run(&t, &a).await.name, None);
    assert_eq!(go(&t, &Fake::new(&[])).await, 0);

    let rpc = tting_task_manager_runs::rpc(t.ctx.clone());
    let edit = |note: &str| json!({"run": a, "note": note});
    rpc.call("runs.set_note", edit("답장을 쓴다"))
        .await
        .unwrap();
    assert_eq!(go(&t, &Fake::new(&[Some("답장 쓰기")])).await, 1);
    let named = run(&t, &a).await;
    assert_eq!(named.name.as_deref(), Some("답장 쓰기"));
    assert!(named.updated_at >= at);

    // 다시 짓는 동안과 실패했을 때는 지난 이름이 남는다
    rpc.call("runs.set_note", edit("표를 만든다"))
        .await
        .unwrap();
    assert_eq!(run(&t, &a).await.name.as_deref(), Some("답장 쓰기"));
    assert_eq!(go(&t, &Fake::new(&[None])).await, 1);
    assert_eq!(run(&t, &a).await.name.as_deref(), Some("답장 쓰기"));
}

/// 짓는 사이 목표를 고치면 늦게 온 이름을 버리고 새 목표로 다시 짓는다.
struct Edits {
    rpc: tting_task_manager_server_kit::Rpc,
}

#[async_trait]
impl Namer for Edits {
    async fn name(&self, _: &Arc<Ctx>, job: &Job, _: usize, _: Option<&str>) -> AppResult<String> {
        if job.goal != "옛 목표" {
            return Ok("새 이름".into());
        }
        let edit = json!({"run": job.id, "note": "새 목표"});
        self.rpc.call("runs.set_note", edit).await?;
        Ok("옛 이름".into())
    }
}

#[tokio::test]
async fn a_name_for_an_old_goal_is_dropped() {
    let (t, task) = rig().await;
    let a = add(&t, &task, "옛 목표").await;
    let namer: Arc<dyn Namer> = Arc::new(Edits {
        rpc: tting_task_manager_runs::rpc(t.ctx.clone()),
    });
    assert_eq!(drain(&t.ctx, &namer).await.unwrap(), 2);
    assert_eq!(run(&t, &a).await.name.as_deref(), Some("새 이름"));
}

/// 실제 모델로 이름의 길이와 내용을 본다: `cargo test -p tting-task-manager-runs --test names_db -- --ignored --nocapture`
#[tokio::test]
#[ignore = "calls the real model"]
async fn live_names_fit() {
    for lang in ["ko", "ja", "zh-Hans", "en", "es", "fr", "pt-BR"] {
        let t = TestCtx::sqlite(&format!("language: {lang}")).await;
        service_with(&t.ctx, Arc::new(FakeDriver::default()), TICKET_WAIT);
        let new = tasks::NewTask {
            title: "광고 정산 리포트 자동화".into(),
            ..Default::default()
        };
        let db = t.ctx.app_sqlite().unwrap();
        let task = tasks::create(db, new).await.unwrap().id;
        let goals = [
            "지난주부터 노출 수가 두 번씩 잡히는 까닭을 로그에서 찾아 적는다. 코드는 고치지 않는다.",
            "광고주에게 보낼 정산 지연 안내 메일 초안을 쓴다. 완료 조건: 초안 1건.",
            "매일 09:00 에 집계 결과를 Slack 채널에 올리는 배치 작업을 만들고 PR 을 낸다.",
        ];
        for g in goals {
            add(&t, &task, g).await;
        }
        let namer: Arc<dyn Namer> = Arc::new(LiveNamer);
        assert_eq!(drain(&t.ctx, &namer).await.unwrap(), goals.len());
        let f = model::ListFilter {
            task: Some(task),
            ..Default::default()
        };
        for r in model::list(db, &f).await.unwrap() {
            let name = r.name.unwrap_or_default();
            println!("{lang}: {name} ({})", name.chars().count());
            assert!(!name.is_empty());
        }
    }
}
