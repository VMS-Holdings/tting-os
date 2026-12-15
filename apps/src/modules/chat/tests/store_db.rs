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

/// 방 목록은 workspace 를 따른다: 할 일 방은 할 일의 workspace, 자유 대화는 자기 workspace(없으면 기본).
#[tokio::test]
async fn rooms_follow_the_workspace() {
    use tting_os_chat::store::{RoomFilter, create, list};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_os_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id, workspace) VALUES ('T1', 'task', 't', 'manual', 'T1', 'side')",
            [],
        )
    })
    .await
    .unwrap();
    let rooms = [
        ("old chat", None, None),
        ("side chat", Some("side"), None),
        ("side task", None, Some("T1")),
    ];
    for (title, workspace, task) in rooms {
        let s = tting_os_chat::NewSession {
            kind: "app".into(),
            title: Some(title.into()),
            workspace: workspace.map(String::from),
            task_id: task.map(String::from),
            ..Default::default()
        };
        create(&db, s).await.unwrap();
    }
    let titles = |workspace: Option<&str>| {
        let f = RoomFilter {
            workspace: workspace.map(|w| (w.to_string(), "main".to_string())),
            ..Default::default()
        };
        let db = db.clone();
        async move {
            let mut v: Vec<String> = list(&db, &f)
                .await
                .unwrap()
                .into_iter()
                .filter_map(|s| s.title)
                .collect();
            v.sort();
            v
        }
    };
    assert_eq!(titles(Some("main")).await, ["old chat"]);
    assert_eq!(titles(Some("side")).await, ["side chat", "side task"]);
    assert_eq!(titles(None).await.len(), 3);
}

/// 종류로 거른다: 할 일 방(`task`)과 할 일 없는 대화 · 터미널 세션(`free`). 거르기를 더해도 있던 대화는 그대로 있다.
#[tokio::test]
async fn rooms_split_into_task_rooms_and_free_chats() {
    use tting_os_chat::store::{RoomFilter, create, list};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_os_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id, workspace) VALUES ('T1', 'task', 't', 'manual', 'T1', 'main')",
            [],
        )
    })
    .await
    .unwrap();
    let rooms = [
        ("task room", "app", Some("T1")),
        ("free chat", "app", None),
        ("terminal", "terminal", None),
        ("run", "run", Some("T1")),
    ];
    for (title, kind, task) in rooms {
        let s = tting_os_chat::NewSession {
            kind: kind.into(),
            title: Some(title.into()),
            task_id: task.map(String::from),
            ..Default::default()
        };
        create(&db, s).await.unwrap();
    }
    let titles = |kind: Option<&str>| {
        let f = RoomFilter {
            kind: kind.map(String::from),
            ..Default::default()
        };
        let db = db.clone();
        async move {
            let mut v: Vec<String> = list(&db, &f)
                .await
                .unwrap()
                .into_iter()
                .filter_map(|s| s.title)
                .collect();
            v.sort();
            v
        }
    };
    assert_eq!(titles(Some("task")).await, ["task room"]);
    assert_eq!(titles(Some("free")).await, ["free chat", "terminal"]);
    // 일반 대화 화면의 대화는 설정의 「일반 대화」 영역을 따른다
    let free = RoomFilter {
        kind: Some("free".into()),
        ..Default::default()
    };
    for s in list(&db, &free).await.unwrap() {
        let area = tting_os_config::WorkArea::of_session(&s.kind, s.task_id.is_some());
        assert_eq!(area, tting_os_config::WorkArea::Chat, "{:?}", s.title);
    }
    assert_eq!(titles(None).await, ["free chat", "task room"]);
    assert_eq!(titles(Some("all")).await.len(), 4);

    let main = RoomFilter {
        kind: Some("free".into()),
        workspace: Some(("main".into(), "main".into())),
        ..Default::default()
    };
    assert_eq!(list(&db, &main).await.unwrap().len(), 2);
    let side = RoomFilter {
        workspace: Some(("side".into(), "main".into())),
        ..main
    };
    assert!(list(&db, &side).await.unwrap().is_empty());
}
