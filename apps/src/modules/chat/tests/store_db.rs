//! 대화 저장 (`app.sqlite`).

use tting_os_testkit::TestCtx;

/// 같은 방에 동시에 써도 순번이 겹치거나 빠지지 않고, 색인 변경 기록이 메시지마다 남는다.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_messages_get_distinct_seq() {
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    let s = tting_os_chat::store::create(
        &db,
        tting_os_chat::NewSession {
            kind: "app".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut jobs = Vec::new();
    for i in 0..20 {
        let (db, id) = (db.clone(), s.id.clone());
        jobs.push(tokio::spawn(async move {
            tting_os_chat::store::add_message(
                &db,
                &id,
                "user",
                Some(&format!("m{i}")),
                serde_json::json!({}),
            )
            .await
            .unwrap()
        }));
    }
    let mut seqs = Vec::new();
    for j in jobs {
        seqs.push(j.await.unwrap());
    }
    seqs.sort();
    assert_eq!(seqs, (1..=20).collect::<Vec<i64>>());
    let keys: Vec<String> = db
        .outbox_since(0, 100)
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.table == "chat_messages")
        .map(|r| r.key)
        .collect();
    assert_eq!(keys.len(), 20);
    assert!(keys.contains(&format!("{}/20", s.id)));
}
