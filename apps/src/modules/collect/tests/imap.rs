//! IMAP 수집기 vs 가짜 받은편지함: 메일 → `mail` · 보낸 사람 → 명부 사람 `from`, UID 커서로 이어 읽기.

use std::sync::Arc;

use chrono::Duration;
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_store::items;

const CONFIG: &str = r#"
people:
  - {handle: me, name: 나, me: true, email: me@acme.com}
  - {handle: bob, name: Bob, email: Bob@Acme.com}
vaults:
  work: {default: true}
accounts:
  work_imap: {source: imap, provider: naver, method: password, vault: work, username: me, server: "imap.naver.com:993"}
"#;

fn mail(id: &str, from: &str, subject: &str, extra: &str) -> String {
    let date = (chrono::Utc::now() - Duration::hours(1)).to_rfc2822();
    format!(
        "Message-ID: <{id}>\r\nFrom: {from}\r\nTo: me@acme.com\r\nSubject: {subject}\r\nDate: {date}\r\n{extra}Content-Type: text/plain; charset=utf-8\r\n\r\n본문 {subject}\r\n"
    )
}

#[tokio::test]
async fn mails_link_sender_to_roster() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let mailbox = Arc::new(FakeMailbox::new("app-password"));
    mailbox.deliver(&mail("m1@acme.com", "Bob <bob@acme.com>", "견적 회신", ""));
    mailbox.deliver(&mail(
        "m2@news.example",
        "news@news.example",
        "주간 소식",
        "List-Unsubscribe: <mailto:u@news.example>\r\n",
    ));
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: Arc::new(FakeHttp::default()),
        tokens: Arc::new(FakeTokens::default().with("work_imap", "app-password")),
        mailbox: mailbox.clone(),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };
    let reps = collect_all(&env, Some("imap")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(reps[0].counts["inserted"], 2);
    assert_eq!(reps[0].counts["automated"], 1);
    assert_eq!(
        mailbox.logins.lock().unwrap()[0],
        ("imap.naver.com".to_string(), "me".to_string())
    );

    let m1 = items::find_by_source(&db.store, "imap", "m1@acme.com")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(m1.kind, "mail");
    assert_eq!(m1.title.as_deref(), Some("견적 회신"));
    let from: Vec<_> = items::links_of(&db.store, &m1.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|l| l.rel == "from" && l.dir == "out")
        .collect();
    assert_eq!(from.len(), 1, "명부의 bob");
    let m2 = items::find_by_source(&db.store, "imap", "m2@news.example")
        .await
        .unwrap()
        .unwrap();
    assert!(
        items::links_of(&db.store, &m2.id)
            .await
            .unwrap()
            .iter()
            .all(|l| l.rel != "from"),
        "명부에 없는 보낸 사람은 잇지 않는다"
    );

    mailbox.deliver(&mail("m3@acme.com", "bob@acme.com", "다시", ""));
    mailbox.deliver(&mail(
        "m4@partner.example",
        "Dana Kim <dana@partner.example>",
        "일정 문의",
        "",
    ));
    mailbox.deliver(&mail(
        "m5@partner.example",
        "dana@partner.example",
        "일정 문의 2",
        "",
    ));
    let reps = collect_all(&env, Some("imap")).await.unwrap();
    assert_eq!(reps[0].counts.get("inserted"), Some(&3), "새 메일만");
    let mut senders = Vec::new();
    for id in ["m4@partner.example", "m5@partner.example"] {
        let m = items::same_key(&db.store, "message_id", "mail", id)
            .await
            .unwrap()
            .remove(0);
        let links = items::links_of(&db.store, &m.id).await.unwrap();
        let from: Vec<_> = links.iter().filter(|l| l.rel == "from").collect();
        assert_eq!(from.len(), 1, "명부에 없는 사람도 노드가 생긴다: {links:?}");
        assert_eq!(from[0].other_title.as_deref(), Some("Dana Kim"));
        senders.push(from[0].other_id.clone());
    }
    assert_eq!(senders[0], senders[1], "같은 주소는 한 사람");

    // 예전에 모아 둔 메일(보낸 사람을 잇지 않던 때의 것)도 다음 회차에 이어진다
    let old = items::upsert_item(
        &db.store,
        items::NewItem {
            kind: "mail".into(),
            title: Some("예전 문의".into()),
            source: "imap".into(),
            source_id: "old-1".into(),
            meta: serde_json::json!({"from": {"name": "Robin Park", "email": "robin@partner.example"}}),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    collect_all(&env, Some("imap")).await.unwrap();
    let links = items::links_of(&db.store, &old.id).await.unwrap();
    assert_eq!(
        links.iter().filter(|l| l.rel == "from").count(),
        1,
        "{links:?}"
    );
    assert_eq!(links[0].other_title.as_deref(), Some("Robin Park"));
    assert_eq!(
        reps[0].counts.get("seen"),
        None,
        "읽은 메일은 다시 받지 않는다"
    );

    let today = tting_task_manager_base::time::today_kst();
    let conns = tting_task_manager_store::query::connections(
        &db.store,
        today - Duration::days(1),
        today,
        50,
    )
    .await
    .unwrap();
    assert!(
        conns
            .iter()
            .any(|c| c.item_kind == "mail" && c.handles.contains(&"bob".to_string())),
        "{conns:?}"
    );
}

#[tokio::test]
async fn wrong_password_is_reported() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: Arc::new(FakeHttp::default()),
        tokens: Arc::new(FakeTokens::default().with("work_imap", "old")),
        mailbox: Arc::new(FakeMailbox::new("new")),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };
    let reps = collect_all(&env, Some("imap")).await.unwrap();
    assert_ne!(reps[0].status, "ok");
}
