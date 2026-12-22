//! 알림 목록: 남기기 · 설정으로 거르기 · 답해야 하던 일이 풀리면 읽음.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_app::notices;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoticeLevel, ReceivedNotice, Rpc};
use tting_task_manager_testkit::TestCtx;

async fn env(cfg: &str) -> (Arc<Ctx>, Rpc, TestCtx) {
    let t = TestCtx::sqlite(cfg).await;
    let ctx = t.ctx.clone();
    notices::install(&ctx);
    let rpc = notices::rpc(ctx.clone());
    (ctx, rpc, t)
}

/// 알림은 따로 도는 일이 쓰므로 목록이 기대한 모양이 될 때까지 잠깐 기다린다.
async fn until(rpc: &Rpc, total: usize, unread: i64) -> Value {
    for _ in 0..200 {
        let v = rpc.call("notices.list", json!({})).await.unwrap();
        if v["items"].as_array().unwrap().len() == total && v["unread"] == unread {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("notices never reached {total} items / {unread} unread");
}

#[tokio::test]
async fn notices_are_kept_with_their_kind_and_read_one_by_one_or_all() {
    let (ctx, rpc, _t) = env("{}").await;
    let mut bus = ctx.events.subscribe();
    let route = json!({"screen": "settings", "tab": "batch"});
    ctx.events.notice(
        NoticeLevel::Ok,
        "server.notice.job_done",
        json!({"title": "아침 요약"}),
        Some(route.clone()),
    );
    ctx.events.notice(
        NoticeLevel::Warn,
        "server.notice.storage_full",
        json!({"file": "app.sqlite"}),
        None,
    );
    let sent = bus.recv().await.unwrap();
    assert_eq!(sent.kind, "notice");
    assert_eq!(
        (&sent.data["kind"], &sent.data["app"], &sent.data["os"]),
        (&json!("work"), &json!(true), &json!(false))
    );

    let v = until(&rpc, 2, 2).await;
    let first = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "work")
        .unwrap();
    assert_eq!(first["id"], sent.data["id"]);
    assert_eq!(first["route"], route);
    assert_eq!(first["vars"]["title"], "아침 요약");
    assert_eq!(first["read"], false);

    let one = rpc
        .call("notices.read", json!({"id": first["id"]}))
        .await
        .unwrap();
    assert_eq!(one["read"], 1);
    let told = loop {
        let e = bus.recv().await.unwrap();
        if !e.data["read"].is_null() {
            break e;
        }
    };
    assert_eq!(
        told.data,
        json!({"scope": "notices", "read": [first["id"]]})
    );
    until(&rpc, 2, 1).await;
    rpc.call("notices.read", json!({})).await.unwrap();
    until(&rpc, 2, 0).await;
}

#[tokio::test]
async fn a_kind_turned_off_is_dropped_and_app_only_kinds_skip_the_os() {
    let cfg =
        "notifications:\n  work: { app: false, os: false }\n  system: { app: false, os: true }\n";
    let (ctx, rpc, _t) = env(cfg).await;
    let mut bus = ctx.events.subscribe();
    ctx.events
        .notice(NoticeLevel::Ok, "server.notice.job_done", json!({}), None);
    ctx.events.notice(
        NoticeLevel::Warn,
        "server.notice.storage_full",
        json!({}),
        None,
    );
    ctx.events.notice(
        NoticeLevel::Info,
        "server.notice.mail_draft_ready",
        json!({"subject": "Q1"}),
        None,
    );
    let os_only = bus.recv().await.unwrap();
    assert_eq!(
        (
            &os_only.data["kind"],
            &os_only.data["app"],
            &os_only.data["os"]
        ),
        (&json!("system"), &json!(false), &json!(true))
    );
    let mail = bus.recv().await.unwrap();
    assert_eq!(
        (&mail.data["kind"], &mail.data["os"]),
        (&json!("mail"), &json!(false))
    );
    let v = until(&rpc, 1, 1).await;
    assert_eq!(v["items"][0]["kind"], "mail");
}

#[tokio::test]
async fn a_notice_says_whether_it_goes_to_tting() {
    let cfg = "notifications:\n  work: { app: false, os: false, tting: true }\n  quiet: { enabled: true, from: \"00:00\", to: \"23:59\" }\n";
    let (ctx, rpc, _t) = env(cfg).await;
    let mut bus = ctx.events.subscribe();
    let send = |key: &str| ctx.events.notice(NoticeLevel::Ok, key, json!({}), None);
    send("server.notice.run_result");
    send("server.notice.storage_full");
    send("server.notice.job_done");
    let mut flags = Vec::new();
    for _ in 0..3 {
        let d = bus.recv().await.unwrap().data;
        flags.push([&d["app"], &d["os"], &d["tting"]].map(|v| v == true));
    }
    assert_eq!(
        flags,
        [
            [true, false, true],
            [true, false, false],
            [false, false, true]
        ]
    );
    until(&rpc, 2, 2).await;
}

#[tokio::test]
async fn a_received_notice_is_kept_once_and_never_goes_back_to_tting() {
    let cfg = "notifications:\n  tting: { app: true, os: true, tting: true }\n";
    let (ctx, rpc, _t) = env(cfg).await;
    let mut bus = ctx.events.subscribe();
    let route = json!({"url": "https://app.tting.ai/notifications"});
    for quiet in [false, true] {
        ctx.events.notice_received(&ReceivedNotice {
            id: "tting:n1",
            key: "server.notice.tting_message",
            vars: json!({"title": "t", "body": "b"}),
            route: route.clone(),
            at: "2026-12-18T01:02:03Z",
            quiet,
        });
        let d = bus.recv().await.unwrap().data;
        assert_eq!(
            (&d["kind"], &d["os"], &d["tting"]),
            (&json!("tting"), &json!(!quiet), &json!(false))
        );
    }
    let v = until(&rpc, 1, 1).await;
    let n = &v["items"][0];
    assert_eq!((&n["id"], &n["route"]), (&json!("tting:n1"), &route));
    assert_eq!(n["at"], "2026-12-18T01:02:03Z");
}

#[tokio::test]
async fn quiet_hours_block_only_the_os_notification() {
    let cfg = "notifications:\n  quiet: { enabled: true, from: \"00:00\", to: \"23:59\" }\n";
    let (ctx, rpc, _t) = env(cfg).await;
    let mut bus = ctx.events.subscribe();
    ctx.events.notice(
        NoticeLevel::Info,
        "server.notice.run_waiting",
        json!({}),
        None,
    );
    let e = bus.recv().await.unwrap();
    assert_eq!(
        (&e.data["app"], &e.data["os"]),
        (&json!(true), &json!(false))
    );
    until(&rpc, 1, 1).await;
}

#[tokio::test]
async fn an_answered_request_reads_its_notice_and_is_not_listed_twice() {
    let (ctx, rpc, _t) = env("{}").await;
    let ask = || {
        ctx.events.notice_about(
            "approval:S1:r1",
            NoticeLevel::Info,
            "server.notice.approval_needed",
            json!({"tool": "Bash"}),
            Some(json!({"screen": "rooms", "session": "S1"})),
        )
    };
    ask();
    ask();
    let v = until(&rpc, 1, 1).await;
    assert_eq!(v["items"][0]["kind"], "approval");
    ctx.events.resolved("approval:S1:r1");
    until(&rpc, 1, 0).await;
    ctx.events.resolved("approval:S1:unknown");
    ask();
    until(&rpc, 2, 1).await;
}

#[tokio::test]
async fn a_run_that_stops_waiting_reads_its_notice() {
    let (ctx, rpc, _t) = env("{}").await;
    let db = ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id, workspace) VALUES ('T1', 'task', 't', 'manual', 'T1', 'default')",
            [],
        )?;
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO runs (id, task_id, state, pending_result, started_at, updated_at) VALUES ('R1', 'T1', 'waiting', 1, 0, 0)",
            [],
        )
    })
    .await
    .unwrap();
    for (subject, key) in [
        ("run:R1:waiting", "server.notice.run_waiting"),
        ("run:R1:result", "server.notice.run_result"),
    ] {
        ctx.events
            .notice_about(subject, NoticeLevel::Info, key, json!({}), None);
    }
    until(&rpc, 2, 2).await;
    ctx.events.changed("tasks");
    tokio::time::sleep(Duration::from_millis(50)).await;
    until(&rpc, 2, 2).await;

    db.write(|tx| {
        tting_task_manager_db::exec(tx, "UPDATE runs SET state = 'working' WHERE id = 'R1'", [])
    })
    .await
    .unwrap();
    ctx.events.emit(
        "run",
        json!({"run": "R1", "task": "#T1", "state": "working"}),
    );
    let v = until(&rpc, 2, 1).await;
    let open = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["read"] == false)
        .unwrap();
    assert_eq!(open["subject"], "run:R1:result");

    db.write(|tx| {
        tting_task_manager_db::exec(tx, "UPDATE runs SET pending_result = 0 WHERE id = 'R1'", [])
    })
    .await
    .unwrap();
    ctx.events.changed("tasks");
    until(&rpc, 2, 0).await;
}

/// 읽음 처리가 끼어들어도 줄의 읽음 표시와 안 읽은 수가 같은 때의 것이다 (#327).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rows_and_the_unread_count_are_read_together() {
    let (ctx, _rpc, _t) = env("{}").await;
    let db = ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO notices (id, kind, key, vars, level, created_at) VALUES ('N1', 'work', 'server.notice.job_done', '{}', 'ok', 0)",
            [],
        )
    })
    .await
    .unwrap();
    let flips = db.clone();
    let flipping = tokio::spawn(async move {
        for i in 0..400 {
            let sql = if i % 2 == 0 {
                "UPDATE notices SET read_at = 1"
            } else {
                "UPDATE notices SET read_at = NULL"
            };
            flips
                .write(move |tx| tting_task_manager_db::exec(tx, sql, []))
                .await
                .unwrap();
        }
    });
    while !flipping.is_finished() {
        let v = notices::list(&db, None).await.unwrap();
        let unread_rows = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["read"] == false)
            .count();
        assert_eq!(v["unread"], unread_rows);
    }
    flipping.await.unwrap();
}
