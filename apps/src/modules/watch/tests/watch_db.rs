//! Watch DB 시험 — 자동 생성 · 기준선 · 변화 댓글 · 상태 불변 · DELETE 비복원 · 실패 상한 · 동기화.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::get;
use serde_json::{Value, json};
use tting_os_config::{Config, Paths};
use tting_os_db::Db;
use tting_os_db::sqlx;
use tting_os_runtime::Ctx;
use tting_os_watch::{JudgeCall, Watcher};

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
    let Some(pool) = tting_os_db::testing_db(Db::App).await else {
        return;
    };
    let page = Arc::new(Mutex::new(
        "<p>배포 일정 미정</p><script>x=1</script><i>10:00</i>".to_string(),
    ));
    let base = site(page.clone()).await;
    let home = tempfile::tempdir().unwrap();
    let repo = tting_os_testkit::repo_root();
    let ctx = Ctx::for_test(
        Paths::at(home.path(), &repo),
        Config::default(),
        Some(pool.clone()),
        None,
        None,
    );
    let calls: Arc<Mutex<Vec<JudgeCall>>> = Arc::default();
    let cl = calls.clone();
    let w = Watcher {
        ctx: ctx.clone(),
        judge: Arc::new(move |c: JudgeCall| {
            let cl = cl.clone();
            Box::pin(async move {
                let is_link = c.system.contains("처음 나온 링크");
                cl.lock().unwrap().push(c);
                Ok(if is_link {
                    json!({"summary": "출시일 1월이라는 문서"})
                } else {
                    json!({"material": true, "summary": "배포가 금요일로 잡혔다"})
                })
            })
        }),
    };

    // 링크 든 할 일 → 자동 Watch
    let task = tting_os_app::tasks::create(
        &pool,
        tting_os_app::tasks::NewTask {
            title: "배포 확인".into(),
            body: Some(format!("{base}/page 참고")),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    w.tick().await.unwrap();
    let watch = tting_os_watch::for_task(&pool, &task.id)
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
    let comments: Vec<(String, Value)> =
        sqlx::query_as("SELECT body, meta FROM items WHERE kind = 'comment' AND meta->>'task_id' = $1 ORDER BY seq")
            .bind(&task.id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].0, "배포가 금요일로 잡혔다");
    assert_eq!(comments[0].1["watch"]["watch_id"], watch.id.as_str());
    let t = tting_os_app::tasks::get(&pool, &task.id).await.unwrap();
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
    let outputs: i64 = sqlx::query_scalar("SELECT count(*) FROM outputs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(outputs, 0, "외부 출력 없음");

    // 할 일 닫힘 → done, 재오픈 → wait
    tting_os_app::tasks::set_status(&pool, &task.id, "done")
        .await
        .unwrap();
    tting_os_watch::sync_watch_states(&pool).await.unwrap();
    assert_eq!(
        tting_os_watch::get(&pool, &watch.id).await.unwrap().state,
        "done"
    );
    tting_os_app::tasks::set_status(&pool, &task.id, "in_progress")
        .await
        .unwrap();
    tting_os_watch::sync_watch_states(&pool).await.unwrap();
    assert_eq!(
        tting_os_watch::get(&pool, &watch.id).await.unwrap().state,
        "wait"
    );

    // DELETE → 안 본 알림 회수, 자동 켜짐으로 되살아나지 않음
    tting_os_watch::set(&pool, &task.id, "delete")
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM items WHERE kind='comment' AND meta->>'task_id' = $1",
    )
    .bind(&task.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
    w.tick().await.unwrap();
    assert_eq!(
        tting_os_watch::get(&pool, &watch.id).await.unwrap().state,
        "delete"
    );
    assert!(tting_os_watch::set(&pool, &task.id, "pause").await.is_err());
    assert_eq!(
        tting_os_watch::get(&pool, &watch.id).await.unwrap().state,
        "delete",
        "pause 는 delete 를 못 벗어난다"
    );
    // 사람이 다시 켜면 wait
    let back = tting_os_watch::add(&pool, &task.id, Some(&format!("{base}/broken")))
        .await
        .unwrap();
    assert_eq!(back.state, "wait");

    // 실패 상한 → 대상 끔
    for _ in 0..tting_os_watch::FAILURE_CAP {
        w.check(&watch.id).await.unwrap();
    }
    let refs = tting_os_watch::refs(&pool, &watch.id).await.unwrap();
    let broken = refs.iter().find(|r| r.url.ends_with("/broken")).unwrap();
    assert!(!broken.enabled);
    assert!(
        refs.iter()
            .find(|r| r.url.ends_with("/page"))
            .unwrap()
            .enabled
    );
}
