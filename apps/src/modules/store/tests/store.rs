//! store 시험. DB 시험은 `TTING_OS_TEST_PG_URL` 일 때만 돈다.

use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_os_base::AppError;
use tting_os_config::{Config, Paths};
use tting_os_db::Db;
use tting_os_mcp::{ToolCtx, ToolRegistry};
use tting_os_runtime::Ctx;
use tting_os_store::items::{self, NewActivity, NewAsk, NewItem};
use tting_os_store::{MEMORY_TOOLS, ops};
use tting_os_testkit::repo_root;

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
        for e in walk(&root.join("src/modules").join(c).join("src")) {
            let text = std::fs::read_to_string(&e).unwrap();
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

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out
}

fn test_ctx(memory: Option<tting_os_db::sqlx::PgPool>, home: &Path) -> std::sync::Arc<Ctx> {
    let cfg: Config = serde_yaml::from_str("vaults:\n  work:\n    default: true\n").unwrap();
    Ctx::for_test(
        Paths {
            home: home.into(),
            apps_home: repo_root(),
        },
        cfg,
        None,
        memory,
        None,
    )
}

/// 실제 skills/ 로 16도구가 읽기 전용 레지스트리에 등록된다.
#[test]
fn sixteen_read_only_tools_register() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = test_ctx(None, tmp.path());
    let mut reg =
        ToolRegistry::new("tting-os-memory", &["app-sessions/memory-mcp-tools"]).read_only();
    tting_os_store::memory_tools(ctx, &mut reg).unwrap();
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

async fn msg(pool: &tting_os_db::sqlx::PgPool, sid: &str, thread: &str) -> items::Item {
    items::upsert_item(
        pool,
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

#[tokio::test]
async fn open_ask_unique_per_thread() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let a = msg(&pool, "C1:1", "slack:C1:1").await;
    let b = msg(&pool, "C1:2", "slack:C1:1").await;
    // 저장 시 비밀값은 가려진다
    assert!(a.body.as_deref().unwrap().contains("[REDACTED]"));
    let me = items::ensure_person(&pool, "me", Some("나"), true)
        .await
        .unwrap();
    let ask = |origin: &str| NewAsk {
        origin_item_id: origin.into(),
        thread_key: "slack:C1:1".into(),
        title: "리뷰하기".into(),
        assignee: Some(me.id.clone()),
        ..Default::default()
    };
    let (first, created) = items::save_ask(&pool, ask(&a.id)).await.unwrap();
    assert!(created);
    let (second, created2) = items::save_ask(&pool, ask(&b.id)).await.unwrap();
    assert!(!created2);
    assert_eq!(first.id, second.id);
    // DB 부분 유일 색인도 막는다
    let dup = items::upsert_item(
        &pool,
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
    // 닫으면 새 요청 가능, 옛 것 다시 열기는 충돌
    items::close_ask(&pool, &first.id, "답함", true)
        .await
        .unwrap();
    let (third, created3) = items::save_ask(&pool, ask(&b.id)).await.unwrap();
    assert!(created3);
    assert_ne!(third.id, first.id);
    assert!(matches!(
        items::reopen_ask(&pool, &first.id).await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        items::open_asks(&pool, Some(&me.id), 10)
            .await
            .unwrap()
            .len(),
        1
    );
    let links = items::links_of(&pool, &third.id).await.unwrap();
    assert!(
        links
            .iter()
            .any(|l| l.rel == "follow_up" && l.other_id == b.id)
    );
}

#[tokio::test]
async fn collect_from_gate_and_idempotent_activity() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let from = Utc::now() - Duration::days(1);
    let ev = |sec: i64, id: &str| NewActivity {
        source: "slack".into(),
        source_event_id: id.into(),
        verb: "post".into(),
        occurred_at: Utc::now() - Duration::seconds(sec),
        ..Default::default()
    };
    assert!(matches!(
        items::insert_activity(&pool, ev(3 * 86400, "old"), Some(from)).await,
        Err(AppError::Invalid(_))
    ));
    assert!(
        items::insert_activity(&pool, ev(10, "new"), Some(from))
            .await
            .unwrap()
    );
    assert!(
        !items::insert_activity(&pool, ev(10, "new"), Some(from))
            .await
            .unwrap()
    );
    let parsed = tting_os_store::parse_collect_from(Some("2026-12-01")).unwrap();
    assert_eq!(parsed.to_rfc3339(), "2026-11-30T15:00:00+00:00");
}

#[tokio::test]
async fn links_checked_and_one_replaces() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let m = msg(&pool, "C1:9", "t").await;
    let p1 = items::ensure_person(&pool, "a", None, false).await.unwrap();
    let p2 = items::ensure_person(&pool, "b", None, false).await.unwrap();
    assert!(
        items::add_link(&pool, &m.id, &p1.id, "from", "collect", None)
            .await
            .unwrap()
    );
    items::add_link(&pool, &m.id, &p2.id, "from", "collect", None)
        .await
        .unwrap();
    let froms: Vec<_> = items::links_of(&pool, &m.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|l| l.rel == "from" && l.dir == "out")
        .collect();
    assert_eq!(froms.len(), 1);
    assert_eq!(froms[0].other_id, p2.id);
    // kind 불일치
    assert!(matches!(
        items::add_link(&pool, &m.id, &p1.id, "attendee", "collect", None).await,
        Err(AppError::Invalid(_))
    ));
    assert!(matches!(
        items::add_link(&pool, &m.id, &p1.id, "nope", "collect", None).await,
        Err(AppError::Invalid(_))
    ));
}

#[tokio::test]
async fn tools_answer_against_db() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let m = msg(&pool, "C1:5", "slack:C1:5").await;
    ops::ensure_subscription(&pool, "work_slack", "slack", "channel", "C1", None)
        .await
        .unwrap();
    ops::watch_thread(
        &pool,
        "C1",
        "5",
        Some("work_slack"),
        None,
        Utc::now() + Duration::days(2),
    )
    .await
    .unwrap();
    let day = tting_os_base::time::today_kst().to_string();
    let dir = tmp.path().join("vault/work/episodic/day").join(&day);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("digest.md"), "# 오늘\n- 한 줄").unwrap();
    let ctx = test_ctx(Some(pool.clone()), tmp.path());
    let mut reg =
        ToolRegistry::new("tting-os-memory", &["app-sessions/memory-mcp-tools"]).read_only();
    tting_os_store::memory_tools(ctx.clone(), &mut reg).unwrap();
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
    let rpc = tting_os_store::memory_rpc(ctx);
    assert_eq!(
        rpc.call("memory.status", json!({})).await.unwrap()["db"],
        true
    );
}
