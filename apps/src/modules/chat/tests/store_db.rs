//! 대화 저장 (`app.sqlite`).

use tting_task_manager_testkit::TestCtx;

/// 같은 방에 동시에 써도 순번이 겹치거나 빠지지 않고, 색인 변경 기록이 메시지마다 남는다.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_messages_get_distinct_seq() {
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    let s = tting_task_manager_chat::store::create(
        &db,
        tting_task_manager_chat::NewSession {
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
            tting_task_manager_chat::store::add_message(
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
    use tting_task_manager_chat::store::{RoomFilter, create, list};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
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
        let s = tting_task_manager_chat::NewSession {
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
    use tting_task_manager_chat::store::{RoomFilter, create, list};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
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
        let s = tting_task_manager_chat::NewSession {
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
        let area = tting_task_manager_config::WorkArea::of_session(&s.kind, s.task_id.is_some());
        assert_eq!(
            area,
            tting_task_manager_config::WorkArea::Chat,
            "{:?}",
            s.title
        );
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

/// 할 일 방은 그 할 일의 제목 · 상태를 따르고(고치면 바로), 자유 대화는 처음 보낸 글 그대로다.
#[tokio::test]
async fn task_rooms_take_the_title_and_status_of_the_task() {
    use tting_task_manager_chat::store::{
        RoomFilter, create, get, link_task, list, set_title_if_empty,
    };
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    let task = |sql: &'static str| {
        let db = db.clone();
        async move {
            db.write(move |tx| tting_task_manager_db::exec(tx, sql, []))
                .await
                .unwrap()
        }
    };
    task("INSERT INTO items (id, kind, title, status, source, source_id, workspace) VALUES ('T1', 'task', '정산 자동화', 'todo', 'manual', 'T1', 'main')").await;
    let new = |task: Option<&str>| tting_task_manager_chat::NewSession {
        kind: "app".into(),
        task_id: task.map(String::from),
        ..Default::default()
    };
    let room = create(&db, new(Some("T1"))).await.unwrap();
    assert_eq!(room.task_title.as_deref(), Some("정산 자동화"));
    let free = create(&db, new(None)).await.unwrap();
    for id in [&room.id, &free.id] {
        set_title_if_empty(&db, id, "어디까지 됐어?").await.unwrap();
    }
    let named = || {
        let db = db.clone();
        async move {
            let mut v: Vec<_> = list(&db, &RoomFilter::default())
                .await
                .unwrap()
                .into_iter()
                .map(|s| (s.task_id, s.title, s.task_title, s.task_status))
                .collect();
            v.sort();
            v
        }
    };
    let s = |v: &str| Some(v.to_string());
    let first = s("어디까지 됐어?");
    assert_eq!(
        named().await,
        [
            (None, first.clone(), None, None),
            (s("T1"), first.clone(), s("정산 자동화"), s("todo")),
        ]
    );
    task("UPDATE items SET title = '광고비 정산 자동화', status = 'in_progress' WHERE id = 'T1'")
        .await;
    assert_eq!(
        named().await[1],
        (s("T1"), first, s("광고비 정산 자동화"), s("in_progress"))
    );
    assert_eq!(
        get(&db, &room.id).await.unwrap().to_json()["task_title"],
        "광고비 정산 자동화"
    );

    task("INSERT INTO items (id, kind, title, status, source, source_id, workspace) VALUES ('T2', 'task', '새 할 일', 'todo', 'manual', 'T2', 'main')").await;
    assert!(link_task(&db, &free.id, "T2").await.unwrap());
    assert_eq!(
        get(&db, &free.id).await.unwrap().task_title.as_deref(),
        Some("새 할 일")
    );
}

/// 안 읽은 답: 답이 끝난 때가 그 방을 마지막으로 연 때보다 뒤인 할 일 대화. 방을 열면 읽음이 된다.
#[tokio::test]
async fn an_answer_is_unseen_until_its_room_is_opened() {
    use tting_task_manager_chat::store::{
        create, finish_turn, link_task, mark_answered, mark_seen, soft_delete, unseen_answers,
    };
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id, invalid_at) VALUES
               ('T1', 'task', 't', 'manual', 'T1', NULL),
               ('T2', 'task', 'gone', 'manual', 'T2', 1000)",
            [],
        )
    })
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (kind, task) in [
        ("app", Some("T1")),
        ("app", None),
        ("run", Some("T1")),
        ("app", Some("T2")),
    ] {
        let s = tting_task_manager_chat::NewSession {
            kind: kind.into(),
            task_id: task.map(String::from),
            ..Default::default()
        };
        ids.push(create(&db, s).await.unwrap().id);
    }
    let unseen = || async {
        let rows = db.read(unseen_answers).await.unwrap();
        rows.into_iter().map(|(id, _)| id).collect::<Vec<String>>()
    };
    // 시각은 밀리초라, 이어지는 「열었다」와 「답이 끝났다」가 같은 때로 남지 않게 한다
    let tick = || tokio::time::sleep(std::time::Duration::from_millis(5));

    // 이 열이 생기기 전에 끝난 턴(끝난 때가 없다)은 읽은 것이다
    for id in &ids {
        finish_turn(&db, id, 0.0, false).await.unwrap();
    }
    assert!(unseen().await.is_empty());

    // 답이 끝나면 할 일 대화와 일반 대화가 안 읽은 답이 된다 (Run 기록 · 지운 할 일의 대화는 아니다)
    for id in &ids {
        mark_answered(&db, id, false).await.unwrap();
    }
    assert_eq!(unseen().await, [ids[0].clone(), ids[1].clone()]);
    tick().await;
    mark_seen(&db, &ids[1]).await.unwrap();

    // 방을 열면 읽음. 안 읽은 답이 있었는지 알려 준다
    tick().await;
    assert!(mark_seen(&db, &ids[0]).await.unwrap());
    assert!(unseen().await.is_empty());
    assert!(!mark_seen(&db, &ids[0]).await.unwrap());

    // 그 뒤에 끝난 답은 다시 안 읽은 답이고, 대화를 지우면 빠진다
    tick().await;
    mark_answered(&db, &ids[0], false).await.unwrap();
    assert_eq!(unseen().await, [ids[0].clone()]);
    soft_delete(&db, &ids[0]).await.unwrap();
    assert!(unseen().await.is_empty());

    // 일반 대화에서 할 일이 생겨 그 할 일에 붙은 대화도 그 할 일의 대화다
    mark_answered(&db, &ids[1], false).await.unwrap();
    assert!(link_task(&db, &ids[1], "T1").await.unwrap());
    assert_eq!(unseen().await, [ids[1].clone()]);
    tick().await;
    assert!(mark_seen(&db, &ids[1]).await.unwrap());
    assert!(unseen().await.is_empty());

    assert!(mark_seen(&db, "none").await.is_err());
}

/// 맡긴 일이 할 일이 됐으면 맡긴 대화를 지워도 남고, 주제에 든 대화는 오래돼도 목록에서 빠지지 않는다.
#[tokio::test]
async fn a_delegated_chat_that_became_a_task_outlives_its_parent_and_topic_chats_are_always_listed()
{
    use tting_task_manager_chat::store::{RoomFilter, create, get, link_task, list, soft_delete};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id) VALUES ('T1', 'task', 't', 'manual', 'T1')",
            [],
        )?;
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO chat_topics (id, title, created_at, updated_at) VALUES ('TP', '가을 행사', 1, 1)",
            [],
        )
    })
    .await
    .unwrap();
    let new = |topic: Option<&str>, parent: Option<&str>| {
        create(
            &db,
            tting_task_manager_chat::NewSession {
                kind: "app".into(),
                topic_id: topic.map(String::from),
                parent_session_id: parent.map(String::from),
                ..Default::default()
            },
        )
    };
    let old = new(Some("TP"), None).await.unwrap();
    let mine = new(Some("TP"), Some(&old.id)).await.unwrap();
    let tasked = new(Some("TP"), Some(&old.id)).await.unwrap();
    for _ in 0..3 {
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        new(None, None).await.unwrap();
    }
    let few = RoomFilter {
        kind: Some("free".into()),
        limit: Some(2),
        ..Default::default()
    };
    let rooms = list(&db, &few).await.unwrap();
    assert_eq!(rooms.len(), 5, "최근 둘과 주제에 든 셋");
    assert_eq!(rooms.iter().filter(|r| r.topic_id.is_some()).count(), 3);

    assert!(link_task(&db, &tasked.id, "T1").await.unwrap());
    soft_delete(&db, &old.id).await.unwrap();
    assert!(get(&db, &mine.id).await.unwrap().deleted_at.is_some());
    assert!(get(&db, &tasked.id).await.unwrap().deleted_at.is_none());
}

/// `chat.seen` 은 안 읽은 답이 있었을 때만 표시(`runs.live`)를 다시 읽게 알린다.
#[tokio::test]
async fn opening_a_room_tells_screens_only_when_an_answer_was_unseen() {
    use tting_task_manager_chat::store::{create, mark_answered};
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    let s = tting_task_manager_chat::NewSession {
        kind: "app".into(),
        ..Default::default()
    };
    let id = create(&db, s).await.unwrap().id;
    let rpc = tting_task_manager_chat::rpc(t.ctx.clone());
    let mut rx = t.ctx.events.subscribe();
    let seen = serde_json::json!({ "session": id });
    // 할 일 대화를 숨긴 화면은 `chat.room` 의 `unread` 로 새 답을 안다
    let unread = async || rpc.call("chat.room", seen.clone()).await.unwrap()["unread"].clone();

    assert_eq!(unread().await, false);
    rpc.call("chat.seen", seen.clone()).await.unwrap();
    assert!(rx.try_recv().is_err(), "읽을 답이 없었다");

    // 시각은 밀리초: 답이 끝난 때가 방을 연 때보다 뒤가 되게 한다
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    mark_answered(&db, &id, false).await.unwrap();
    assert_eq!(unread().await, true);
    rpc.call("chat.seen", seen.clone()).await.unwrap();
    assert_eq!(unread().await, false);
    let ev = rx.try_recv().expect("changed");
    assert_eq!(ev.kind, "changed");
    assert_eq!(ev.data["scope"], "chat");

    rpc.call("chat.seen", seen.clone()).await.unwrap();
    assert!(rx.try_recv().is_err(), "이미 읽었다");
}

/// 주제: 이름을 바꾸고 배치를 두고, 지우면 대화는 주제 없이 남는다. 대화를 지우면 맡긴 일도 지운다.
#[tokio::test]
async fn topics_group_general_chats() {
    let t = TestCtx::sqlite("{}").await;
    let rpc = tting_task_manager_chat::rpc(t.ctx.clone());
    let call = async |m: &str, a: serde_json::Value| rpc.call(m, a).await;
    let topic = call(
        "chat.save_topic",
        serde_json::json!({"title": "  가을 행사 "}),
    )
    .await
    .unwrap();
    assert_eq!(topic["title"], "가을 행사");
    assert!(
        call("chat.save_topic", serde_json::json!({"title": " "}))
            .await
            .is_err()
    );
    let id = topic["id"].clone();
    let room = call(
        "chat.create",
        serde_json::json!({"topic": id, "title": "장소"}),
    )
    .await
    .unwrap();
    assert_eq!(room["topic_id"], id);
    let layout = serde_json::json!({"chat": room["id"]});
    call(
        "chat.set_layout",
        serde_json::json!({"id": id, "layout": layout}),
    )
    .await
    .unwrap();
    call(
        "chat.save_topic",
        serde_json::json!({"id": id, "title": "겨울 행사"}),
    )
    .await
    .unwrap();
    let list = call("chat.topics", serde_json::json!({})).await.unwrap();
    assert_eq!(list["items"][0]["title"], "겨울 행사");
    assert_eq!(list["items"][0]["layout"], layout);

    let child = tting_task_manager_chat::store::create(
        t.ctx.app_sqlite().unwrap(),
        tting_task_manager_chat::NewSession {
            kind: "app".into(),
            parent_session_id: room["id"].as_str().map(String::from),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    call("chat.delete_topic", serde_json::json!({"id": id}))
        .await
        .unwrap();
    let after = call("chat.room", serde_json::json!({"session": room["id"]}))
        .await
        .unwrap();
    assert!(after["topic_id"].is_null());
    call("chat.delete", serde_json::json!({"session": room["id"]}))
        .await
        .unwrap();
    let rooms = call("chat.rooms", serde_json::json!({})).await.unwrap();
    assert!(
        !rooms["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == serde_json::json!(child.id))
    );
}
