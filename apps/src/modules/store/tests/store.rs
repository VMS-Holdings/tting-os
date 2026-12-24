//! store 시험. memory.sqlite 를 임시 폴더에 새로 만들어 돈다.

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppError;
use tting_task_manager_db::Store;
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_store::items::{self, NewActivity, NewAsk, NewItem};
use tting_task_manager_store::ops;
use tting_task_manager_testkit::{TestCtx, repo_root, walk};

/// 원문·활동 삭제 경로가 없어야 한다 (append-only, 경계 2).
#[test]
fn no_delete_paths_for_items_or_activities() {
    let root = repo_root();
    let banned = [
        "DELETE FROM items",
        "DELETE FROM activities",
        "UPDATE activities",
        "TRUNCATE",
        "DROP TABLE",
    ];
    for c in ["store", "collect", "enrich"] {
        let files = walk(&root.join("src/modules").join(c).join("src"));
        for e in files
            .iter()
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        {
            let text = std::fs::read_to_string(e).unwrap();
            for b in banned {
                assert!(
                    !text.to_uppercase().contains(&b.to_uppercase()),
                    "{} 에 `{b}`",
                    e.display()
                );
            }
            for line in text.lines() {
                let l = line.trim_start();
                assert!(
                    !(l.starts_with("pub async fn delete") || l.starts_with("pub fn delete")),
                    "{}: 삭제 메서드 `{l}`",
                    e.display()
                );
            }
        }
    }
}

const MEMORY_TOOLS: [&str; 16] = [
    "search_items",
    "get_item",
    "list_activities",
    "list_open_asks",
    "get_thread",
    "list_people",
    "get_person",
    "list_topics",
    "get_topic",
    "list_projects",
    "search_channel_messages",
    "list_recent_changes",
    "get_day_digest",
    "list_watched_threads",
    "get_collect_status",
    "list_subscriptions",
];

const VAULTS: &str = "vaults:
  work:
    default: true
";

async fn memory() -> (TestCtx, Store) {
    let t = TestCtx::sqlite(VAULTS).await;
    let store = t.ctx.memory_sqlite().unwrap().clone();
    (t, store)
}

/// 실제 skills/ 로 16도구가 읽기 전용 레지스트리에 등록된다.
#[test]
fn sixteen_read_only_tools_register() {
    let t = TestCtx::new(VAULTS);
    let ctx = t.ctx.clone();
    let mut reg = ToolRegistry::new(
        "tting-task-manager-memory",
        &["app-sessions/memory-mcp-tools"],
    )
    .read_only();
    tting_task_manager_store::memory_tools(ctx, &mut reg).unwrap();
    let mut names = reg.names();
    names.sort();
    let mut want = MEMORY_TOOLS.to_vec();
    want.sort();
    assert_eq!(names, want);
    assert_eq!(names.len(), 16);
    for t in reg.tools() {
        assert!(!t.description.is_empty());
        let props = t.input_schema["properties"].as_object().unwrap();
        for (k, v) in props {
            assert!(
                v["description"].as_str().is_some_and(|d| !d.is_empty()),
                "{}.{k}",
                t.name
            );
        }
        if t.name.starts_with("list_") || t.name.starts_with("search_") {
            assert!(props.contains_key("limit"), "{} limit", t.name);
        }
    }
}

async fn msg(store: &Store, sid: &str, thread: &str) -> items::Item {
    items::upsert_item(
        store,
        NewItem {
            kind: "message".into(),
            title: Some(format!("글 {sid}")),
            body: Some("본문 xoxb-1234567890-abcdefghij".into()),
            source: "slack".into(),
            source_id: sid.into(),
            meta: json!({"thread_key": thread, "channel_id": "C1", "channel_name": "dev"}),
            created_at: Some(Utc::now()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item
}

/// 명부 id 칸마다 사람을 찾고, 명부에서 지우거나 바꾼 id 로는 더 찾지 않는다.
#[tokio::test]
async fn roster_ids_follow_config() {
    let (_t, store) = memory().await;
    let mut kim = tting_task_manager_config::Person {
        handle: "kim".into(),
        github: Some("kim-gh".into()),
        notion: Some("338d872b-594c".into()),
        atlassian: Some("acc-kim".into()),
        ..Default::default()
    };
    items::seed_roster(&store, std::slice::from_ref(&kim))
        .await
        .unwrap();
    let pid = items::person_for(&store, "notion", "338d872b-594c")
        .await
        .unwrap()
        .expect("notion");
    for (src, v) in [("github", "kim-gh"), ("atlassian", "acc-kim")] {
        assert_eq!(
            items::person_for(&store, src, v).await.unwrap(),
            Some(pid.clone())
        );
    }

    kim.notion = None;
    kim.github = Some("kim2".into());
    items::seed_roster(&store, &[kim]).await.unwrap();
    assert_eq!(
        items::person_for(&store, "notion", "338d872b-594c")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        items::person_for(&store, "github", "kim-gh").await.unwrap(),
        None
    );
    assert_eq!(
        items::person_for(&store, "github", "kim2").await.unwrap(),
        Some(pid.clone())
    );
    assert_eq!(
        items::person_for(&store, "atlassian", "acc-kim")
            .await
            .unwrap(),
        Some(pid)
    );
}

#[tokio::test]
async fn open_ask_unique_per_thread() {
    let (_t, store) = memory().await;
    let a = msg(&store, "C1:1", "slack:C1:1").await;
    let b = msg(&store, "C1:2", "slack:C1:1").await;
    // 저장 시 비밀값은 가려진다
    assert!(a.body.as_deref().unwrap().contains("[REDACTED]"));
    let me = items::ensure_person(&store, "me", Some("나"), true)
        .await
        .unwrap();
    let ask = |origin: &str| NewAsk {
        origin_item_id: origin.into(),
        thread_key: "slack:C1:1".into(),
        title: "리뷰하기".into(),
        assignee: Some(me.id.clone()),
        ..Default::default()
    };
    let (first, created) = items::save_ask(&store, ask(&a.id)).await.unwrap();
    assert!(created);
    let (second, created2) = items::save_ask(&store, ask(&b.id)).await.unwrap();
    assert!(!created2);
    assert_eq!(first.id, second.id);
    // DB 부분 유일 색인도 막는다
    let dup = items::upsert_item(
        &store,
        NewItem {
            kind: "task".into(),
            source: "agent".into(),
            source_id: "x".into(),
            status: Some("todo".into()),
            tags: vec!["ask".into()],
            meta: json!({"thread_key": "slack:C1:1"}),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(dup, Err(AppError::Conflict(_))));
    // 닫으면 새 요청 가능
    items::close_ask(&store, &first.id, "답함", true)
        .await
        .unwrap();
    let (third, created3) = items::save_ask(&store, ask(&b.id)).await.unwrap();
    assert!(created3);
    assert_ne!(third.id, first.id);
    assert_eq!(
        items::open_asks(&store, Some(&me.id), 10)
            .await
            .unwrap()
            .len(),
        1
    );
    let links = items::links_of(&store, &third.id).await.unwrap();
    assert!(
        links
            .iter()
            .any(|l| l.rel == "follow_up" && l.other_id == b.id)
    );
}

#[tokio::test]
async fn collect_from_gate_and_idempotent_activity() {
    let (_t, store) = memory().await;
    let from = Utc::now() - Duration::days(1);
    let ev = |sec: i64, id: &str| NewActivity {
        source: "slack".into(),
        source_event_id: id.into(),
        verb: "post".into(),
        occurred_at: Utc::now() - Duration::seconds(sec),
        ..Default::default()
    };
    assert!(matches!(
        items::insert_activity(&store, ev(3 * 86400, "old"), Some(from)).await,
        Err(AppError::Invalid(_))
    ));
    assert!(
        items::insert_activity(&store, ev(10, "new"), Some(from))
            .await
            .unwrap()
    );
    assert!(
        !items::insert_activity(&store, ev(10, "new"), Some(from))
            .await
            .unwrap()
    );
    let parsed = tting_task_manager_store::parse_collect_from(Some("2026-12-01")).unwrap();
    assert_eq!(parsed.to_rfc3339(), "2026-11-30T15:00:00+00:00");
}

#[tokio::test]
async fn links_checked_and_one_replaces() {
    let (_t, store) = memory().await;
    let m = msg(&store, "C1:9", "t").await;
    let p1 = items::ensure_person(&store, "a", None, false)
        .await
        .unwrap();
    let p2 = items::ensure_person(&store, "b", None, false)
        .await
        .unwrap();
    assert!(
        items::add_link(&store, &m.id, &p1.id, "from", "collect", None)
            .await
            .unwrap()
    );
    items::add_link(&store, &m.id, &p2.id, "from", "collect", None)
        .await
        .unwrap();
    let froms: Vec<_> = items::links_of(&store, &m.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|l| l.rel == "from" && l.dir == "out")
        .collect();
    assert_eq!(froms.len(), 1);
    assert_eq!(froms[0].other_id, p2.id);
    let src = m.id.clone();
    let queued: i64 = store
        .read(move |c| {
            tting_task_manager_db::scalar(
                c,
                "SELECT count(*) FROM outbox WHERE table_name = 'items' AND row_key = ?1",
                [src],
            )
        })
        .await
        .unwrap();
    assert!(queued >= 3, "each link change re-indexes the src item");
    // kind 불일치
    assert!(matches!(
        items::add_link(&store, &m.id, &p1.id, "attendee", "collect", None).await,
        Err(AppError::Invalid(_))
    ));
    assert!(matches!(
        items::add_link(&store, &m.id, &p1.id, "nope", "collect", None).await,
        Err(AppError::Invalid(_))
    ));
}

#[tokio::test]
async fn tools_answer_against_db() {
    let (t, store) = memory().await;
    let ctx = t.ctx.clone();
    let m = msg(&store, "C1:5", "slack:C1:5").await;
    ops::ensure_subscription(&store, "work_slack", "slack", "channel", "C1", None)
        .await
        .unwrap();
    ops::watch_thread(
        &store,
        "C1",
        "5",
        Some("work_slack"),
        None,
        Utc::now() + Duration::days(2),
    )
    .await
    .unwrap();
    let day = tting_task_manager_base::time::today_kst().to_string();
    let dir = t.paths().vault_root().join("work/episodic/day").join(&day);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("digest.md"), "# 오늘\n- 한 줄").unwrap();
    let mut reg = ToolRegistry::new(
        "tting-task-manager-memory",
        &["app-sessions/memory-mcp-tools"],
    )
    .read_only();
    tting_task_manager_store::memory_tools(ctx.clone(), &mut reg).unwrap();
    let call = |n: &'static str, a: Value| {
        let reg = reg.clone();
        async move { reg.call(n, a, ToolCtx::default()).await.unwrap().result }
    };
    assert_eq!(
        call("search_items", json!({"q": "글 C1"})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("get_item", json!({"id": m.id})).await["thread"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("search_channel_messages", json!({"channel": "#dev"})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("list_watched_threads", json!({})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("list_subscriptions", json!({"source": "slack"})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("get_day_digest", json!({})).await["files"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call("get_collect_status", json!({})).await["items"]["message"],
        1
    );
    assert_eq!(
        call("list_recent_changes", json!({"hours": 1})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for n in [
        "list_open_asks",
        "list_people",
        "list_topics",
        "list_projects",
        "list_activities",
    ] {
        call(n, json!({"limit": 5})).await;
    }
    // RPC
    let rpc = tting_task_manager_store::memory_rpc(ctx);
    assert!(rpc.call("memory.status", json!({})).await.unwrap()["subscriptions"].is_array());
}

/// 원문을 바꾸는 쓰기는 같은 트랜잭션에 검색 색인용 outbox 줄을 남긴다. 운영 표 쓰기는 남기지 않는다.
#[tokio::test]
async fn item_writes_leave_outbox_rows() {
    let (_t, store) = memory().await;
    let m = msg(&store, "C1:7", "slack:C1:7").await;
    items::merge_meta(&store, &m.id, &json!({"summary": "요약"}))
        .await
        .unwrap();
    ops::ensure_subscription(&store, "work_slack", "slack", "channel", "C1", None)
        .await
        .unwrap();
    let rows = store.outbox_since(0, 100).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r.table == items::ITEMS_TABLE && r.key == m.id)
    );
    let again = items::get_item(&store, &m.id).await.unwrap();
    assert_eq!(again.meta["summary"], "요약");
    assert_eq!(again.meta["channel_id"], "C1");
    // 본문이 바뀌면 보강 결과 키를 지우고 태그는 합친다
    let up = items::upsert_item(
        &store,
        NewItem {
            kind: "message".into(),
            body: Some("다른 본문".into()),
            source: "slack".into(),
            source_id: "C1:7".into(),
            tags: vec!["x".into()],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(up.changed && !up.inserted);
    assert!(up.item.meta.get("summary").is_none());
    assert_eq!(up.item.meta["thread_key"], "slack:C1:7");
    assert_eq!(up.item.tags, ["x"]);
}

/// 오늘 화면의 일정: 그 날에 걸친 것만, 하루 종일 일정이 먼저. 거둔 일정은 빠진다.
#[tokio::test]
async fn events_rpc_returns_the_events_of_the_range() {
    let (t, store) = memory().await;
    let mut gone = String::new();
    for (sid, start, end, all_day) in [
        (
            "standup",
            "2026-12-15T01:30:00Z",
            Some("2026-12-15T02:00:00Z"),
            false,
        ),
        (
            "holiday",
            "2026-12-14T15:00:00Z",
            Some("2026-12-15T15:00:00Z"),
            true,
        ),
        (
            "yesterday",
            "2026-12-14T05:00:00Z",
            Some("2026-12-14T06:00:00Z"),
            false,
        ),
        ("cancelled", "2026-12-15T05:00:00Z", None, false),
    ] {
        let start_at: chrono::DateTime<Utc> = start.parse().unwrap();
        let up = items::upsert_item(
            &store,
            NewItem {
                kind: "event".into(),
                title: Some(sid.into()),
                source: "caldav".into(),
                source_id: sid.into(),
                account: Some("work_cal".into()),
                meta: json!({"start": start, "end": end, "all_day": all_day, "attendees": ["sam@acme.example"]}),
                created_at: Some(start_at),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        if sid == "cancelled" {
            gone = up.item.id;
        }
    }
    items::retire(&store, &gone, "cancelled").await.unwrap();
    let rpc = tting_task_manager_store::memory_rpc(t.ctx.clone());
    let range = json!({"from": "2026-12-14T15:00:00Z", "to": "2026-12-15T15:00:00Z"});
    let v = rpc.call("memory.events", range).await.unwrap();
    let titles: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["holiday", "standup"]);
    assert_eq!(v["items"][1]["attendees"], json!(["sam@acme.example"]));
    assert_eq!(v["items"][1]["account"], "work_cal");
}

/// `heads` 는 제목 · 보낸 사람에서만 찾는다 (⌘K). 비우면 본문까지 (메일 화면).
#[tokio::test]
async fn mails_rpc_searches_heads_or_everything() {
    let (t, store) = memory().await;
    for (sid, title, body, name) in [
        ("m1", "견적서", "수량은 40", "Mina Park"),
        ("m2", "주말 사진", "견적 얘기는 다음에", "Jo"),
    ] {
        items::upsert_item(
            &store,
            NewItem {
                kind: "mail".into(),
                title: Some(title.into()),
                body: Some(body.into()),
                source: "imap".into(),
                source_id: sid.into(),
                account: Some("work_mail".into()),
                meta: json!({"from": {"name": name, "email": format!("{sid}@acme.example")}}),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    let rpc = tting_task_manager_store::memory_rpc(t.ctx.clone());
    let found = async |args: Value| {
        let v = rpc.call("memory.mails", args).await.unwrap();
        let items = v["items"].as_array().unwrap().clone();
        let mut ids: Vec<String> = items
            .iter()
            .map(|i| i["source_id"].as_str().unwrap().to_string())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(found(json!({"q": "견적"})).await, ["m1", "m2"]);
    assert_eq!(found(json!({"q": "견적", "heads": true})).await, ["m1"]);
    assert_eq!(found(json!({"q": "mina", "heads": true})).await, ["m1"]);
}

/// 자동 메일 가운데 Notion 이 알린 것만 보인다.
#[tokio::test]
async fn notion_notices_stay_among_the_mails_people_sent() {
    let (_t, store) = memory().await;
    for (sid, title, from) in [
        (
            "call",
            "Bob mentioned you in Weekly",
            "notify@mail.notion.com",
        ),
        (
            "digest",
            "Bob and 2 others made updates in Acme",
            "notify@mail.notion.so",
        ),
        ("pick", "For you in Acme: Weekly", "notify@mail.notion.com"),
        (
            "popular",
            "Trending in Acme: Weekly",
            "notify@mail.notion.com",
        ),
        ("promo", "Introducing Notion", "team@mail.notion.so"),
        ("news", "Weekly news", "news@news.example"),
    ] {
        let item = NewItem {
            kind: "mail".into(),
            title: Some(title.into()),
            source: "imap".into(),
            source_id: sid.into(),
            account: Some("work_mail".into()),
            meta: json!({"automated": true, "from": {"name": null, "email": from}}),
            ..Default::default()
        };
        items::upsert_item(&store, item).await.unwrap();
    }
    let found = tting_task_manager_store::query::received_mails(&store, None, false, 10)
        .await
        .unwrap();
    let mut ids: Vec<_> = found.iter().map(|m| m.source_id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["call", "digest"]);
    let digests: Vec<_> = found
        .iter()
        .filter(|m| tting_task_manager_store::notices::is_digest(m))
        .map(|m| m.source_id.as_str())
        .collect();
    assert_eq!(digests, ["digest"]);
}

/// 서버가 꺼져 끊긴 회차는 다음에 뜰 때 닫혀, 도는 수집으로 보이지 않는다.
#[tokio::test]
async fn boot_closes_runs_cut_off_by_a_restart() {
    let (t, store) = memory().await;
    let sub = ops::ensure_subscription(&store, "work_slack", "slack", "account", "a", None)
        .await
        .unwrap();
    ops::start_collect_run(&store, &sub.id).await.unwrap();
    let done = ops::start_enrich_run(&store, "summary").await.unwrap();
    ops::finish_enrich_run(&store, done, 1, 0.1, "ok", None)
        .await
        .unwrap();
    ops::start_enrich_run(&store, "day").await.unwrap();
    assert_eq!(ops::collecting(&store).await.unwrap().len(), 1);

    tting_task_manager_store::boot(&t.ctx).await;

    assert!(ops::collecting(&store).await.unwrap().is_empty());
    let s = ops::status_snapshot(&store).await.unwrap();
    let runs = [
        (&s["collect_runs"][0], "error", "error"),
        (&s["enrich_runs"][0], "error", "note"),
    ];
    for (run, status, why) in runs {
        assert_eq!(run["status"], status, "{run}");
        assert_eq!(run[why], "interrupted by a server restart", "{run}");
        assert!(run["finished_at"].is_string(), "{run}");
    }
    assert_eq!(s["enrich_runs"][1]["status"], "ok");
}

#[tokio::test]
async fn links_wait_for_the_original_then_go_missing() {
    let (_t, store) = memory().await;
    let original = |source: &str, id: &str, url: &str| NewItem {
        kind: "issue".into(),
        source: source.into(),
        source_id: id.into(),
        url: Some(url.into()),
        ..Default::default()
    };
    let reply = "https://acme.slack.com/archives/C1/p1765700000000100";
    let slack = original(
        "slack",
        "C1:1765700000.000100",
        &format!("{reply}?thread_ts=1765600000.000200"),
    );
    let linear = original(
        "linear",
        "OPS-7",
        "https://linear.app/acme/issue/OPS-7/title",
    );
    let slack = items::upsert_item(&store, slack).await.unwrap().item;
    items::upsert_item(&store, linear).await.unwrap();
    let m = msg(&store, "C1:5", "slack:C1:5").await;
    let elsewhere = "https://linear.app/other/issue/OPS-7";
    let pr = "https://github.com/o/r/pull/12/files";
    for url in [reply, elsewhere, pr] {
        ops::add_link_ref(&store, &m.id, url, None).await.unwrap();
    }
    let found = || async {
        let refs = ops::resolvable_link_refs(&store).await.unwrap();
        refs.into_iter()
            .map(|r| (r.url, r.target_item_id.unwrap()))
            .collect::<Vec<_>>()
    };
    assert_eq!(found().await, [(reply.to_owned(), slack.id.clone())]);
    ops::add_link_ref(&store, &m.id, reply, Some(&slack.id))
        .await
        .unwrap();

    let stop = |before| ops::stop_waiting_for_links(&store, before);
    assert_eq!(stop(Utc::now() - Duration::days(1)).await.unwrap(), 0);
    assert_eq!(stop(Utc::now() + Duration::days(1)).await.unwrap(), 2);
    let status = |url: &'static str| {
        let (store, id) = (store.clone(), m.id.clone());
        async move {
            let refs = ops::link_refs_of(&store, &id).await.unwrap();
            refs.into_iter().find(|r| r.url == url).unwrap().status
        }
    };
    assert_eq!(status(pr).await.as_deref(), Some("missing"));

    let late = original("github", "o/r#12", "https://github.com/o/r/pull/12");
    let late = items::upsert_item(&store, late).await.unwrap().item;
    assert_eq!(found().await, [(pr.to_owned(), late.id.clone())]);
    ops::add_link_ref(&store, &m.id, pr, Some(&late.id))
        .await
        .unwrap();
    assert_eq!(status(pr).await.as_deref(), Some("resolved"));
    assert_eq!(status(reply).await.as_deref(), Some("resolved"));
    assert_eq!(status(elsewhere).await.as_deref(), Some("missing"));
}

/// 명부에 없는 계정도 사람마다 노드가 생기고, 같은 사람의 여러 계정은 한 노드에 모인다.
#[tokio::test]
async fn seen_accounts_become_people_and_merge() {
    use tting_task_manager_store::people::{self, SeenAccount};
    let t = TestCtx::sqlite("people:\n  - {handle: alex, name: Alex Morgan, me: true, slack: U1, email: alex@acme.test}\n").await;
    let store = t.ctx.memory_sqlite().unwrap();
    items::seed_roster(store, &t.ctx.config().people)
        .await
        .unwrap();
    let seen =
        |source: &str, id: &str, handle: Option<&str>, name: Option<&str>, email: Option<&str>| {
            SeenAccount {
                source: source.into(),
                account_id: id.into(),
                handle: handle.map(str::to_string),
                name: name.map(str::to_string),
                email: email.map(str::to_string),
                ..Default::default()
            }
        };
    let alex = items::person_for(store, "slack", "U1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        people::person_seen(store, seen("slack", "U1", None, None, None))
            .await
            .unwrap(),
        Some(alex.clone())
    );
    assert_eq!(
        people::person_seen(
            store,
            seen(
                "github",
                "alex-m",
                Some("alex-m"),
                None,
                Some("ALEX@acme.test")
            )
        )
        .await
        .unwrap(),
        Some(alex.clone()),
        "명부 사람과 메일이 같으면 그 사람이다"
    );
    assert_eq!(
        people::person_seen(store, seen("slack", "U9", None, None, None))
            .await
            .unwrap(),
        None,
        "이름으로 쓸 것이 없으면 만들지 않는다"
    );

    let gh = people::person_seen(store, seen("github", "dana-k", Some("dana-k"), None, None))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        people::person_seen(store, seen("github", "dana-k", Some("dana-k"), None, None))
            .await
            .unwrap(),
        Some(gh.clone())
    );
    let linear = people::person_seen(
        store,
        seen(
            "linear",
            "dana@acme.test",
            None,
            Some("Dana Kim"),
            Some("dana@acme.test"),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_ne!(gh, linear);
    assert_eq!(
        people::person_seen(
            store,
            seen("slack", "U7", None, Some("Dana"), Some("dana@acme.test"))
        )
        .await
        .unwrap(),
        Some(linear.clone()),
        "메일이 같은 계정은 한 사람에 모인다"
    );
    assert_eq!(
        items::get_item(store, &linear)
            .await
            .unwrap()
            .title
            .as_deref(),
        Some("Dana Kim")
    );

    let issue = items::upsert_item(
        store,
        NewItem {
            kind: "issue".into(),
            title: Some("Report export".into()),
            source: "github".into(),
            source_id: "acme/ads#1".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    items::add_link(store, &issue.id, &gh, "from", "collect", None)
        .await
        .unwrap();
    people::mark_distinct(store, &gh, &alex).await.unwrap();
    let cards = people::people(store).await.unwrap();
    let card = |id: &str| cards.iter().find(|c| c.id == id).unwrap();
    assert_eq!(card(&gh).distinct_from, vec![alex.clone()]);
    assert_eq!(
        card(&linear).accounts,
        vec!["linear: Dana Kim (acme.test)", "slack: Dana (acme.test)"]
    );
    assert!(card(&alex).roster && !card(&gh).roster);

    people::merge_person(store, &linear, &gh).await.unwrap();
    let links = items::links_of(store, &issue.id).await.unwrap();
    assert_eq!(
        links
            .iter()
            .map(|l| l.other_id.as_str())
            .collect::<Vec<_>>(),
        vec![linear.as_str()]
    );
    assert_eq!(
        people::person_seen(store, seen("github", "dana-k", None, None, None))
            .await
            .unwrap(),
        Some(linear.clone())
    );
    assert_eq!(
        items::person_for(store, "github", "dana-k").await.unwrap(),
        None,
        "명부 사람만 찾는다"
    );
    assert_eq!(
        people::people(store).await.unwrap().len(),
        2,
        "거둔 노드는 사람 목록에서 빠진다"
    );
    assert!(
        people::merge_person(store, &linear, &alex).await.is_err(),
        "명부 사람은 거두지 않는다"
    );
}
