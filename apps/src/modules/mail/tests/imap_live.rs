//! 실제 IMAP 서버 시험(기본은 건너뜀). 받은편지함에 메일이 한 통 이상 있어야 한다.
//! `TTING_TASK_MANAGER_IMAP_TEST_SERVER=127.0.0.1:3143 TTING_TASK_MANAGER_IMAP_TEST_USER=.. TTING_TASK_MANAGER_IMAP_TEST_PASSWORD=.. cargo test -p tting-task-manager-mail -- --ignored`

use chrono::{Duration, Utc};
use tting_task_manager_mail::{LiveMailbox, Mailbox, server};

fn var(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"))
}

#[tokio::test]
#[ignore = "needs a live IMAP server"]
async fn reads_inbox_and_resumes() {
    let srv = server(&var("TTING_TASK_MANAGER_IMAP_TEST_SERVER")).unwrap();
    let (user, pw) = (
        var("TTING_TASK_MANAGER_IMAP_TEST_USER"),
        var("TTING_TASK_MANAGER_IMAP_TEST_PASSWORD"),
    );
    let mb = LiveMailbox;
    mb.check(&srv, &user, &pw).await.unwrap();
    let e = mb.check(&srv, &user, "not-the-password").await.unwrap_err();
    assert_eq!(e.code(), "forbidden");

    let since = (Utc::now() - Duration::days(14)).date_naive();
    let first = mb.inbox(&srv, &user, &pw, None, since, 200).await.unwrap();
    assert!(!first.mails.is_empty(), "받은편지함이 비어 있다");
    let m = &first.mails[0];
    assert!(m.from.is_some() && m.message_id.is_some(), "{m:?}");
    let next = mb
        .inbox(
            &srv,
            &user,
            &pw,
            Some((first.uid_validity, first.last_uid)),
            since,
            200,
        )
        .await
        .unwrap();
    assert!(next.mails.is_empty(), "읽은 자리 다음만");
    assert_eq!(next.last_uid, first.last_uid);
}
