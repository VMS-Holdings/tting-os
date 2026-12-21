//! Watch DB 시험 — 자동 생성 · 기준선 · 변화 댓글 · 상태 불변 · DELETE 비복원 · 실패 상한 · 동기화.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::get;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_db::{Json, all, exec, scalar};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_testkit::TestCtx;
use tting_task_manager_watch::Watcher;

/// 가짜 판정 모델. 부른 (system, input) 을 남긴다.
#[derive(Default)]
struct FakeModel {
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

#[async_trait::async_trait]
impl JsonModel for FakeModel {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        let is_link = c.schema["properties"].get("material").is_none();
        self.calls
            .lock()
            .unwrap()
            .push((c.system.to_string(), c.input.to_string()));
        let value = if is_link {
            json!({"summary": "출시일 1월이라는 문서"})
        } else {
            json!({"material": true, "summary": "배포가 금요일로 잡혔다"})
        };
        Ok(ModelOutput {
            value,
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

async fn site(page: Arc<Mutex<String>>) -> String {
    let app = Router::new()
        .route(
            "/page",
            get(move || {
                let p = page.clone();
                async move { axum::response::Html(p.lock().unwrap().clone()) }
            }),
        )
        .route(
            "/linked",
            get(|| async { axum::response::Html("<p>링크된 문서: 출시일 1월</p>") }),
        )
        .route(
            "/broken",
            get(|| async { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "x") }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

#[tokio::test]
async fn watch_round() {
    let page = Arc::new(Mutex::new(
        "<p>배포 일정 미정</p><script>x=1</script><i>10:00</i>".to_string(),
    ));
    let base = site(page.clone()).await;
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let pool = ctx.app_sqlite().unwrap().clone();
    let model = Arc::new(FakeModel::default());
    let calls = model.calls.clone();
    let w = Watcher::with_model(ctx.clone(), model);

    // 링크 든 할 일 → 자동 Watch
    let task = tting_task_manager_app::tasks::create(
        &pool,
        tting_task_manager_app::tasks::NewTask {
            title: "배포 확인".into(),
            body: Some(format!("{base}/page 참고")),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    w.tick().await.unwrap();
    let watch = tting_task_manager_watch::for_task(&pool, &task.id)
        .await
        .unwrap()
        .expect("자동 watch");
    assert!(watch.auto);
    assert!(watch.last_checked.is_some(), "첫 회차 = 기준선");
    assert!(calls.lock().unwrap().is_empty(), "기준선은 모델 0회");

    // 잡음만 바뀜 → 모델 0회
    *page.lock().unwrap() = "<p>배포  일정 미정</p><script>x=2</script><i>11:30</i>".into();
    let r = w.check(&watch.id).await.unwrap();
    assert_eq!(r.changed, 0);
    assert!(calls.lock().unwrap().is_empty());

    // 실제 변화 + 새 링크
    *page.lock().unwrap() = format!("<p>배포 금요일</p><a href=\"x\">{base}/linked</a>");
    let r = w.check(&watch.id).await.unwrap();
    assert_eq!(r.changed, 1);
    assert_eq!(r.comments, 2, "변화 요약 + 새 링크 요약");
    let tid = task.id.clone();
    let comments: Vec<(String, Value)> = pool
        .read(move |c| {
            all(
                c,
                "SELECT body, meta FROM items WHERE kind = 'comment' AND meta ->> 'task_id' = ?1 ORDER BY seq",
                [tid],
                |r| Ok((r.get(0)?, r.get::<_, Json<Value>>(1)?.0)),
            )
        })
        .await
        .unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].0, "배포가 금요일로 잡혔다");
    assert_eq!(comments[0].1["watch"]["watch_id"], watch.id.as_str());
    let t = tting_task_manager_app::tasks::get(&pool, &task.id)
        .await
        .unwrap();
    assert_eq!(
        t.status.as_deref(),
        Some("todo"),
        "Watch 는 상태를 바꾸지 않는다"
    );
    assert_eq!(t.meta["watch"]["summary"], "배포가 금요일로 잡혔다");
    // 같은 링크는 다시 요약하지 않는다
    *page.lock().unwrap() = format!("<p>배포 금요일 오후</p>{base}/linked");
    let r = w.check(&watch.id).await.unwrap();
    assert_eq!(r.comments, 1);
    let outputs: i64 = pool
        .read(|c| scalar(c, "SELECT count(*) FROM outputs", []))
        .await
        .unwrap();
    assert_eq!(outputs, 0, "외부 출력 없음");

    // 할 일 닫힘 → done, 재오픈 → wait
    tting_task_manager_app::tasks::set_status(&pool, &task.id, "done")
        .await
        .unwrap();
    tting_task_manager_watch::sync_watch_states(&pool)
        .await
        .unwrap();
    assert_eq!(
        tting_task_manager_watch::get(&pool, &watch.id)
            .await
            .unwrap()
            .state,
        "done"
    );
    tting_task_manager_app::tasks::set_status(&pool, &task.id, "in_progress")
        .await
        .unwrap();
    tting_task_manager_watch::sync_watch_states(&pool)
        .await
        .unwrap();
    assert_eq!(
        tting_task_manager_watch::get(&pool, &watch.id)
            .await
            .unwrap()
            .state,
        "wait"
    );

    // DELETE → 안 본 알림 회수, 자동 켜짐으로 되살아나지 않음
    tting_task_manager_watch::set(&pool, &task.id, "delete")
        .await
        .unwrap();
    let tid = task.id.clone();
    let left: i64 = pool
        .read(move |c| {
            scalar(
                c,
                "SELECT count(*) FROM items WHERE kind='comment' AND meta ->> 'task_id' = ?1",
                [tid],
            )
        })
        .await
        .unwrap();
    assert_eq!(left, 0);
    w.tick().await.unwrap();
    assert_eq!(
        tting_task_manager_watch::get(&pool, &watch.id)
            .await
            .unwrap()
            .state,
        "delete"
    );
    assert!(
        tting_task_manager_watch::set(&pool, &task.id, "pause")
            .await
            .is_err()
    );
    assert_eq!(
        tting_task_manager_watch::get(&pool, &watch.id)
            .await
            .unwrap()
            .state,
        "delete",
        "pause 는 delete 를 못 벗어난다"
    );
    // 사람이 다시 켜면 wait
    let back = tting_task_manager_watch::add(&pool, &task.id, Some(&format!("{base}/broken")))
        .await
        .unwrap();
    assert_eq!(back.state, "wait");

    // 실패 상한 → 대상 끔
    for _ in 0..tting_task_manager_watch::FAILURE_CAP {
        w.check(&watch.id).await.unwrap();
    }
    let refs = tting_task_manager_watch::refs(&pool, &watch.id)
        .await
        .unwrap();
    let broken = refs.iter().find(|r| r.url.ends_with("/broken")).unwrap();
    assert!(!broken.enabled);
    assert!(
        refs.iter()
            .find(|r| r.url.ends_with("/page"))
            .unwrap()
            .enabled
    );
}

/// 예전에 web 으로 매겨진 Notion 링크는 확인할 때 notion 으로 다시 매기고 기준선부터 다시 잡는다.
/// 같은 Watch 를 겹쳐 확인하면 뒤의 것은 `conflict`.
#[tokio::test]
async fn reclassifies_kind_and_blocks_overlap() {
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let pool = ctx.app_sqlite().unwrap().clone();
    let w = Arc::new(Watcher::with_model(
        ctx.clone(),
        Arc::new(FakeModel::default()),
    ));
    let task = tting_task_manager_app::tasks::create(
        &pool,
        tting_task_manager_app::tasks::NewTask {
            title: "kind".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let url = "https://app.notion.com/p/0123456789abcdef0123456789abcdef";
    let watch = tting_task_manager_watch::add(&pool, &task.id, Some(url))
        .await
        .unwrap();
    let wid = watch.id.clone();
    pool.write(move |tx| {
        exec(
            tx,
            "UPDATE watch_refs SET kind = 'web', checksum = 'old' WHERE watch_id = ?1",
            [wid],
        )
    })
    .await
    .unwrap();

    let r = w.check(&watch.id).await.unwrap();
    assert_eq!(r.skipped.len(), 1, "notion 계정 없음 → 건너뜀");
    let refs = tting_task_manager_watch::refs(&pool, &watch.id)
        .await
        .unwrap();
    assert_eq!(refs[0].kind, "notion");
    assert_eq!(refs[0].checksum, None);

    let wid = watch.id.clone();
    pool.write(move |tx| {
        exec(
            tx,
            "UPDATE watch_refs SET kind = 'web' WHERE watch_id = ?1",
            [wid],
        )
    })
    .await
    .unwrap();
    tting_task_manager_watch::add(&pool, &task.id, Some(url))
        .await
        .unwrap();
    let refs = tting_task_manager_watch::refs(&pool, &watch.id)
        .await
        .unwrap();
    assert_eq!(refs[0].kind, "notion", "다시 넣으면 kind 도 다시 매긴다");

    // 첫 확인이 페이지 응답을 기다리는 동안 둘째 확인을 부른다. 두 확인을 한꺼번에 poll 하면 DB 호출이
    // 곧바로 끝날 때 첫 확인이 한 번도 양보하지 않고 끝나, 둘째가 겹치지 않을 수 있다(Windows CI).
    let gate = Arc::new(tokio::sync::Notify::new());
    let held = {
        let gate = gate.clone();
        let app = Router::new().route(
            "/held",
            get(move || {
                let gate = gate.clone();
                async move {
                    gate.notified().await;
                    axum::response::Html("<p>held</p>")
                }
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        format!("http://{addr}/held")
    };
    let slow_task = tting_task_manager_app::tasks::create(
        &pool,
        tting_task_manager_app::tasks::NewTask {
            title: "overlap".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let slow = tting_task_manager_watch::add(&pool, &slow_task.id, Some(held.as_str()))
        .await
        .unwrap();
    let first = tokio::spawn({
        let w = w.clone();
        let id = slow.id.clone();
        async move { w.check(&id).await }
    });
    for _ in 0..500 {
        if w.is_running(&slow.id) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(w.is_running(&slow.id), "첫 확인이 시작되지 않음");
    let second = w.check(&slow.id).await;
    assert_eq!(second.err().map(|e| e.code()), Some("conflict"));
    gate.notify_one();
    first.await.unwrap().unwrap();
    assert!(!w.is_running(&slow.id));

    let jira = "https://acme.atlassian.net/browse/OPS-7";
    tting_task_manager_watch::add(&pool, &task.id, Some(jira))
        .await
        .unwrap();
    let refs = tting_task_manager_watch::refs(&pool, &watch.id)
        .await
        .unwrap();
    assert_eq!(refs.iter().find(|r| r.url == jira).unwrap().kind, "jira");
}
