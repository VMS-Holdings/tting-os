//! 일반 대화 기록: 대화 중에 할 일이 생겨 할 일에 붙은 대화도 일반 대화 목록에 남는다.

use proptest::prelude::*;
use serde_json::json;
use tting_task_manager_chat::NewSession;
use tting_task_manager_chat::store::{
    RoomFilter, add_message, create, get, link_task, list, messages,
};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{DbFile, Store, exec};
use tting_task_manager_testkit::TestCtx;

async fn db() -> (TestCtx, Store) {
    let t = TestCtx::sqlite("{}").await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    (t, db)
}

async fn task(db: &Store, id: &'static str) {
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO items (id, kind, title, status, source, source_id, workspace, created_at)
             VALUES (?1, 'task', ?1, 'todo', 'manual', ?1, 'main', 0)",
            [id],
        )
    })
    .await
    .unwrap();
}

fn filter(kind: &str) -> RoomFilter {
    RoomFilter {
        kind: (kind != "default").then(|| kind.to_string()),
        ..Default::default()
    }
}

async fn ids(db: &Store, kind: &str) -> Vec<String> {
    list(db, &filter(kind))
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect()
}

/// 목록 규칙의 오라클.
fn shown(kind: &str, has_task: bool, from_free: bool, deleted: bool, f: &str) -> bool {
    if deleted {
        return false;
    }
    match f {
        "all" => true,
        "task" => kind == "app" && has_task,
        "default" => kind == "app",
        "free" => kind == "terminal" || (kind == "app" && (!has_task || from_free)),
        _ => unreachable!(),
    }
}

/// pairwise.mjs 로 뽑은 조합 (kind · task · from_free · deleted · filter).
#[tokio::test]
async fn list_filters_follow_the_rule_for_every_pairwise_case() {
    let cases: [(&str, bool, bool, bool, &str); 12] = [
        ("app", false, false, false, "free"),
        ("app", true, true, true, "task"),
        ("run", false, true, true, "default"),
        ("run", true, false, false, "all"),
        ("terminal", false, true, false, "task"),
        ("terminal", true, false, true, "free"),
        ("app", true, false, false, "default"),
        ("app", false, true, true, "all"),
        ("run", false, true, false, "free"),
        ("run", false, false, false, "task"),
        ("terminal", false, false, false, "default"),
        ("terminal", false, false, false, "all"),
    ];
    for (kind, has_task, from_free, deleted, f) in cases {
        let (_t, db) = db().await;
        task(&db, "T1").await;
        let s = create(
            &db,
            NewSession {
                kind: kind.into(),
                task_id: has_task.then(|| "T1".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let id = s.id.clone();
        db.write(move |tx| {
            exec(
                tx,
                "UPDATE chat_sessions SET from_free = ?2, deleted_at = CASE WHEN ?3 THEN 1 END WHERE id = ?1",
                params![id, from_free, deleted],
            )
        })
        .await
        .unwrap();
        let got = ids(&db, f).await.contains(&s.id);
        assert_eq!(
            got,
            shown(kind, has_task, from_free, deleted, f),
            "{kind} task={has_task} from_free={from_free} deleted={deleted} filter={f}"
        );
    }
}

/// 사용자가 겪은 일: 일반 대화에서 할 일을 만들고 Run 을 맡겼더니 그 대화가 일반 대화 목록에서 사라졌다.
#[tokio::test]
async fn a_free_chat_that_made_a_task_stays_in_free_chats_with_its_messages() {
    let (_t, db) = db().await;
    let s = create(
        &db,
        NewSession {
            kind: "app".into(),
            title: Some("대출 계획서 PDF".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for (role, text) in [
        ("user", "계획서 채워 줘"),
        ("assistant", "PDF 로 만들었습니다"),
    ] {
        add_message(&db, &s.id, role, Some(text), json!({}))
            .await
            .unwrap();
    }
    task(&db, "T2").await;
    assert!(link_task(&db, &s.id, "T2").await.unwrap());

    let after = get(&db, &s.id).await.unwrap();
    assert!(after.from_free);
    assert_eq!(after.task_id.as_deref(), Some("T2"));
    assert_eq!(after.title.as_deref(), Some("대출 계획서 PDF"));
    assert_eq!(ids(&db, "free").await, std::slice::from_ref(&s.id));
    // 할 일 방 동작은 그대로: 그 할 일의 방이기도 하다
    assert_eq!(ids(&db, "task").await, std::slice::from_ref(&s.id));
    assert_eq!(
        tting_task_manager_chat::store::task_chat(&db, "T2")
            .await
            .unwrap()
            .map(|x| x.id),
        Some(s.id.clone())
    );
    let texts: Vec<_> = messages(&db, &s.id, None, 100)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|m| m.text)
        .collect();
    assert_eq!(texts, ["계획서 채워 줘", "PDF 로 만들었습니다"]);
}

/// 처음부터 할 일 방이었던 대화는 일반 대화 목록에 들어오지 않는다.
#[tokio::test]
async fn a_task_room_is_never_marked_free() {
    let (_t, db) = db().await;
    task(&db, "T1").await;
    let room = create(
        &db,
        NewSession {
            kind: "app".into(),
            task_id: Some("T1".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!room.from_free);
    assert!(!link_task(&db, &room.id, "T1").await.unwrap());
    assert!(!get(&db, &room.id).await.unwrap().from_free);
    assert!(ids(&db, "free").await.is_empty());
}

/// 비서가 연 대화만 표시가 붙는다. 화면은 이것으로 답한 쪽의 이름을 비서 이름으로 보인다.
#[tokio::test]
async fn only_a_chat_the_assistant_opened_is_marked() {
    let (_t, db) = db().await;
    let free = || NewSession {
        kind: "app".into(),
        ..Default::default()
    };
    let called = create(&db, free()).await.unwrap().id;
    let other = create(&db, free()).await.unwrap().id;
    let id = called.clone();
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO assistant_sessions (session_id, at) VALUES (?1, 0)",
            [&id],
        )
    })
    .await
    .unwrap();
    assert!(get(&db, &called).await.unwrap().assistant);
    assert!(!get(&db, &other).await.unwrap().assistant);
    let marked: Vec<_> = list(&db, &filter("free"))
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.assistant)
        .map(|s| s.id)
        .collect();
    assert_eq!(marked, [called]);
}

fn migrations_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../db/sqlite/app")
}

/// 0019 전 모양(v18)의 파일: 이미 할 일에 붙어 버린 일반 대화가 들어 있다.
fn v18_file(path: &std::path::Path) {
    let c = Connection::open(path).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(migrations_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".sql") && n.as_str() < "0019")
        .collect();
    names.sort();
    assert_eq!(names.len(), 18);
    for n in &names {
        c.execute_batch(&std::fs::read_to_string(migrations_dir().join(n)).unwrap())
            .unwrap();
    }
    c.pragma_update(None, "user_version", 18).unwrap();
    c.execute_batch(
        "INSERT INTO items (id, kind, title, status, source, source_id, workspace, created_at) VALUES
           ('T_LATE', 'task', '파일 링크 열기', 'todo', 'manual', 'a', 'main', 2000),
           ('T_EARLY', 'task', '정산', 'todo', 'manual', 'b', 'main', 1000),
           ('T_NOTIME', 'task', '시각 없음', 'todo', 'linear', 'c', 'main', NULL);
         INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, title, started_at, last_at) VALUES
           ('S_LINKED', 'app', 'u1', 'T_LATE', '2026-12-18', '대출 계획서', 1500, 1900),
           ('S_ROOM', 'app', 'u2', 'T_EARLY', '2026-12-18', '정산 방', 1001, 1100),
           ('S_NOTIME', 'app', 'u3', 'T_NOTIME', '2026-12-18', '시각 없는 할 일 방', 10, 20),
           ('S_FREE', 'app', 'u4', NULL, '2026-12-18', '그냥 대화', 5, 6),
           ('S_RUN', 'run', 'u5', 'T_LATE', '2026-12-18', 'Run', 1500, 1600);
         INSERT INTO chat_messages (session_id, seq, role, text, at) VALUES
           ('S_LINKED', 1, 'user', '계획서 채워 줘', 1500),
           ('S_LINKED', 2, 'assistant', '만들었습니다', 1600);",
    )
    .unwrap();
}

/// 이미 붙어 버린 지난 대화도 다시 보인다. 고치기 전 파일은 백업이 남고 대화 · 메시지는 그대로다.
#[tokio::test]
async fn the_migration_brings_back_free_chats_already_attached_to_a_task() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.sqlite");
    v18_file(&path);
    let db = Store::open(DbFile::App, path, dir.path().join("backup"))
        .await
        .unwrap();
    assert!(db.alerts().is_empty(), "{:?}", db.alerts());

    let mut free = ids(&db, "free").await;
    free.sort();
    assert_eq!(free, ["S_FREE", "S_LINKED"]);
    let mut task_rooms = ids(&db, "task").await;
    task_rooms.sort();
    assert_eq!(task_rooms, ["S_LINKED", "S_NOTIME", "S_ROOM"]);
    let linked = get(&db, "S_LINKED").await.unwrap();
    assert_eq!(linked.task_id.as_deref(), Some("T_LATE"));
    assert_eq!(linked.title.as_deref(), Some("대출 계획서"));
    assert_eq!(messages(&db, "S_LINKED", None, 10).await.unwrap().len(), 2);
    assert!(!get(&db, "S_RUN").await.unwrap().from_free);

    let backups: Vec<_> = walk(&dir.path().join("backup"));
    assert!(
        backups.iter().any(|p| p.ends_with("app.v18.sqlite")),
        "{backups:?}"
    );
    let snap = Connection::open(
        backups
            .iter()
            .find(|p| p.ends_with("app.v18.sqlite"))
            .unwrap(),
    )
    .unwrap();
    let n: i64 = snap
        .query_row("SELECT count(*) FROM chat_messages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2);
}

/// 백필을 두 번 돌려도 결과가 같다 (멱등).
#[test]
fn the_backfill_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.sqlite");
    v18_file(&path);
    let c = Connection::open(&path).unwrap();
    let sql = std::fs::read_to_string(migrations_dir().join("0019_chat_from_free.sql")).unwrap();
    c.execute_batch(&sql).unwrap();
    let snapshot = |c: &Connection| -> Vec<(String, i64)> {
        let mut st = c
            .prepare("SELECT id, from_free FROM chat_sessions ORDER BY id")
            .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let once = snapshot(&c);
    let update = sql
        .split_once("UPDATE")
        .map(|(_, u)| format!("UPDATE{u}"))
        .unwrap();
    c.execute_batch(&update).unwrap();
    assert_eq!(snapshot(&c), once);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[derive(Debug, Clone)]
enum Step {
    /// 새 대화 (`task`: 처음부터 할 일 방)
    New {
        kind: u8,
        task: bool,
    },
    /// i 번째 대화에서 할 일이 생겼다
    Link(usize),
    Delete(usize),
    Say(usize, String),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0u8..3, any::<bool>()).prop_map(|(kind, task)| Step::New { kind, task }),
        (0usize..8).prop_map(Step::Link),
        (0usize..8).prop_map(Step::Delete),
        ((0usize..8), "[a-z가-힣 ]{1,12}").prop_map(|(i, t)| Step::Say(i, t)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// 불변: 지우지 않은 대화 중 일반 대화로 시작한 것은 할 일에 붙어도 늘 일반 대화 목록에 있고,
    /// 처음부터 할 일 방인 것은 없다. 할 일 방 목록은 `app` 이면서 할 일이 있는 것뿐이다.
    /// 왕복: 보낸 메시지는 붙은 뒤에도 같은 순서로 다시 읽힌다.
    /// 멱등: 같은 대화를 두 번 붙여도 처음 붙은 할 일 그대로다.
    #[test]
    fn free_chats_never_disappear(steps in prop::collection::vec(step(), 1..24)) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let (_t, db) = db().await;
            task(&db, "TA").await;
            task(&db, "TB").await;
            // (id, kind, 처음부터 할 일 방, 붙은 할 일, 지움, 보낸 글)
            let mut model: Vec<(String, &str, bool, Option<&str>, bool, Vec<String>)> = Vec::new();
            for st in steps {
                match st {
                    Step::New { kind, task } => {
                        let kind = ["app", "terminal", "run"][kind as usize];
                        let task = task || kind == "run";
                        let s = create(&db, NewSession {
                            kind: kind.into(),
                            task_id: task.then(|| "TA".to_string()),
                            ..Default::default()
                        }).await.unwrap();
                        model.push((s.id, kind, task, task.then_some("TA"), false, vec![]));
                    }
                    Step::Link(i) if !model.is_empty() => {
                        let n = model.len();
                        let m = &mut model[i % n];
                        let to = if m.3.is_some() { "TA" } else { "TB" };
                        let ok = link_task(&db, &m.0, to).await.unwrap();
                        let expect = m.1 == "app" && m.3.is_none();
                        assert_eq!(ok, expect);
                        if ok { m.3 = Some(to); }
                        // 두 번째는 바꾸지 않는다
                        assert!(!link_task(&db, &m.0, "TA").await.unwrap() || m.1 != "app");
                        if m.1 == "app" { assert_eq!(get(&db, &m.0).await.unwrap().task_id.as_deref(), m.3); }
                    }
                    Step::Delete(i) if !model.is_empty() => {
                        let n = model.len();
                        let m = &mut model[i % n];
                        tting_task_manager_chat::store::soft_delete(&db, &m.0).await.unwrap();
                        m.4 = true;
                    }
                    Step::Say(i, text) if !model.is_empty() => {
                        let n = model.len();
                        let m = &mut model[i % n];
                        add_message(&db, &m.0, "user", Some(&text), json!({})).await.unwrap();
                        m.5.push(text);
                    }
                    _ => {}
                }
            }
            let free = ids(&db, "free").await;
            let rooms = ids(&db, "task").await;
            for (id, kind, born_task, linked, deleted, said) in &model {
                let in_free = !deleted && (*kind == "terminal" || (*kind == "app" && !born_task));
                assert_eq!(free.contains(id), in_free, "free {id} {kind}");
                let in_rooms = !deleted && *kind == "app" && linked.is_some();
                assert_eq!(rooms.contains(id), in_rooms, "rooms {id} {kind}");
                let got: Vec<String> = messages(&db, id, None, 1000).await.unwrap()
                    .into_iter().filter_map(|m| m.text).collect();
                let want: Vec<String> = said.iter().map(|t| t.trim().to_string()).collect();
                let got: Vec<String> = got.iter().map(|t| t.trim().to_string()).collect();
                assert_eq!(got, want);
            }
        });
    }
}
