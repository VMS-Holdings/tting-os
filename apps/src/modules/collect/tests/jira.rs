//! Jira 수집기 vs 녹화 MCP 응답: 사이트 → JQL 검색 → `issue` · 담당자 `assigned_to` · 보고자 `from`,
//! 바뀐 이슈의 댓글 → 같은 스레드의 `message` · 작성자 `from`. 사람은 연결한 계정(나) · 명부 `atlassian` 계정 id ·
//! 이메일 순으로 잇고, 수집 뒤 대기 링크를 푼다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_store::items::{self, NewItem};
use tting_task_manager_store::{ops, query};

const CONFIG: &str = r#"
people:
  - {handle: me, name: 나, me: true, email: me@acme.com}
  - {handle: bob, name: Bob, email: bob@acme.com}
  - {handle: kim, name: Kim, atlassian: acc-kim}
vaults:
  work: {default: true}
accounts:
  work_jira: {source: jira, provider: atlassian, method: dcr, vault: work, mcp_url: "https://mcp.atlassian.com/v2/mcp", identity: {id: "acc-me", label: "me@acme.com"}}
"#;

fn tool(v: &Value) -> Value {
    let rpc = json!({"jsonrpc": "2.0", "id": 1, "result": {"content": [{"type": "text", "text": v.to_string()}]}});
    json!({"__status": 200, "__body": rpc})
}

fn tools(defs: Value) -> Value {
    json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": {"tools": defs}}})
}

fn session() -> FakeHttp {
    FakeHttp::default()
        .route(
            "POST",
            "\"method\":\"initialize\"",
            json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 0, "result": {}}}),
        )
        .route("POST", "notifications/initialized", json!({"__status": 202}))
        .route(
            "POST",
            "\"name\":\"getAccessibleAtlassianResources\"",
            tool(&json!([{"id": "cloud-1", "url": "https://acme.atlassian.net", "name": "acme", "scopes": ["read:jira-work"]}])),
        )
}

fn env(db: &tting_task_manager_testkit::TestStore, fake: &Arc<FakeHttp>) -> CollectEnv {
    CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: fake.clone(),
        tokens: Arc::new(FakeTokens::default().with("work_jira", "atl-token")),
        mailbox: Arc::new(FakeMailbox::new("")),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    }
}

fn calls(fake: &FakeHttp, tool: &str) -> usize {
    let needle = format!("\"name\":\"{tool}\"");
    fake.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.contains(&needle))
        .count()
}

#[tokio::test]
async fn jira_issues_link_roster() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let fake = Arc::new(
        session()
            .route(
                "POST",
                "\"name\":\"searchJiraIssuesUsingJql\"",
                tool(&json!({"issues": [
                    {"key": "OPS-7", "fields": {
                        "summary": "배포 점검", "updated": "2026-12-14T10:00:00.000+0900", "created": "2026-12-01T10:00:00.000+0900",
                        "status": {"name": "진행 중", "statusCategory": {"key": "indeterminate"}},
                        "assignee": {"accountId": "acc-me", "displayName": "나"},
                        "reporter": {"accountId": "acc-bob", "emailAddress": "Bob@Acme.com"},
                        "project": {"name": "운영"}, "issuetype": {"name": "작업"}
                    }},
                    {"key": "OPS-8", "fields": {
                        "summary": "로그 정리", "updated": "2026-12-14T11:00:00.000+0900",
                        "status": {"name": "할 일", "statusCategory": {"key": "new"}},
                        "assignee": {"accountId": "acc-kim", "displayName": "Kim"},
                        "reporter": {"accountId": "acc-stranger", "displayName": "?"}
                    }}
                ], "isLast": true})),
            )
            .route(
                "POST",
                "\"method\":\"tools/list\"",
                tools(json!([
                    {"name": "searchJiraIssuesUsingJql"},
                    {"name": "listJiraIssueComments", "inputSchema": {"type": "object", "properties": {
                        "cloudId": {"type": "string"}, "issueIdOrKey": {"type": "string"},
                        "maxResults": {"type": "number"}, "orderBy": {"type": "string"}
                    }}}
                ])),
            )
            .route(
                "POST",
                "\"issueIdOrKey\":\"OPS-7\"",
                tool(&json!({"comments": [
                    {"id": "10001", "created": "2026-12-14T09:00:00.000+0900",
                     "author": {"accountId": "acc-kim", "displayName": "Kim"},
                     "body": {"type": "doc", "version": 1, "content": [{"type": "paragraph", "content": [
                        {"type": "text", "text": "같이 봐요 "},
                        {"type": "inlineCard", "attrs": {"url": "https://acme.atlassian.net/browse/OPS-8"}}
                     ]}]}},
                    {"id": 10002, "created": "2026-12-14T09:30:00.000+0900",
                     "author": {"accountId": "acc-bob", "emailAddress": "bob@acme.com"}, "body": "금요일로"},
                    {"id": "10003", "created": "2026-12-14T09:40:00.000+0900",
                     "author": {"accountId": "acc-me"}, "body": "네"},
                    {"author": {"accountId": "acc-kim"}, "body": "id 없음"}
                ]})),
            )
            .route(
                "POST",
                "\"issueIdOrKey\":\"OPS-8\"",
                json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": {"isError": true, "content": [{"type": "text", "text": "Issue does not exist"}]}}}),
            ),
    );
    let msg = items::upsert_item(
        &db.store,
        NewItem {
            kind: "message".into(),
            source: "slack".into(),
            source_id: "C1:1765700000.000100".into(),
            body: Some("봐 주세요 https://acme.atlassian.net/browse/OPS-8".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    ops::add_link_ref(
        &db.store,
        &msg.id,
        "https://acme.atlassian.net/browse/OPS-8",
        None,
    )
    .await
    .unwrap();
    let env = env(&db, &fake);
    let reps = collect_all(&env, Some("jira")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    let i = items::find_by_source(&db.store, "jira", "cloud-1:OPS-7")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(i.kind, "issue");
    assert_eq!(i.title.as_deref(), Some("OPS-7 배포 점검"));
    assert_eq!(
        i.url.as_deref(),
        Some("https://acme.atlassian.net/browse/OPS-7")
    );
    assert_eq!(i.status.as_deref(), Some("in_progress"));
    let links = items::links_of(&db.store, &i.id).await.unwrap();
    assert_eq!(
        links.iter().filter(|l| l.rel == "assigned_to").count(),
        1,
        "나"
    );
    assert_eq!(
        links.iter().filter(|l| l.rel == "from").count(),
        1,
        "보고자 bob"
    );

    let kim = items::person_for(&db.store, "atlassian", "acc-kim")
        .await
        .unwrap()
        .expect("명부 atlassian 칸");
    let bob = items::person_for(&db.store, "email", "bob@acme.com")
        .await
        .unwrap()
        .unwrap();
    let me = items::me_person(&db.store).await.unwrap().unwrap().id;
    let logs = items::find_by_source(&db.store, "jira", "cloud-1:OPS-8")
        .await
        .unwrap()
        .unwrap();
    let links = items::links_of(&db.store, &logs.id).await.unwrap();
    assert!(
        links
            .iter()
            .any(|l| l.rel == "assigned_to" && l.other_id == kim),
        "{links:?}"
    );
    assert!(links.iter().all(|l| l.rel != "from"), "명부 밖 보고자");

    let thread = items::thread_messages(&db.store, "jira:cloud-1:OPS-7", 30)
        .await
        .unwrap();
    assert_eq!(thread.len(), 3, "{thread:?}");
    let c1 = &thread[0];
    assert_eq!(c1.source_id, "cloud-1:OPS-7/comment/10001");
    assert_eq!(
        c1.title.as_deref(),
        Some("같이 봐요 https://acme.atlassian.net/browse/OPS-8")
    );
    assert_eq!(
        c1.url.as_deref(),
        Some("https://acme.atlassian.net/browse/OPS-7?focusedCommentId=10001")
    );
    let authors: Vec<String> = {
        let mut v = Vec::new();
        for c in &thread {
            v.push(
                items::author_of(&db.store, &c.id)
                    .await
                    .unwrap()
                    .unwrap()
                    .id,
            );
        }
        v
    };
    assert_eq!(authors, [kim.clone(), bob.clone(), me.clone()]);
    let c1_links = items::links_of(&db.store, &c1.id).await.unwrap();
    assert!(
        c1_links
            .iter()
            .any(|l| l.rel == "part_of" && l.other_id == i.id),
        "{c1_links:?}"
    );
    assert!(
        c1_links
            .iter()
            .any(|l| l.rel == "mentions" && l.other_id == logs.id),
        "{c1_links:?}"
    );
    let posts = query::activities(&db.store, Some(&kim), None, Some("post"), 10)
        .await
        .unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].object_kind.as_deref(), Some("message"));
    let counts = &reps[0].counts;
    assert_eq!(counts["comments"], 3);
    assert_eq!(counts["comments_skipped"], 1, "id 없는 댓글");
    assert_eq!(counts["comments_failed"], 1, "OPS-8");
    assert!(
        reps[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("does not exist"),
        "{:?}",
        reps[0].note
    );

    assert_eq!(counts["link_refs_resolved"], 1);
    let refs = ops::link_refs_of(&db.store, &msg.id).await.unwrap();
    assert_eq!(refs[0].target_item_id.as_deref(), Some(logs.id.as_str()));
    let mentions = items::links_of(&db.store, &msg.id).await.unwrap();
    assert!(
        mentions
            .iter()
            .any(|l| l.rel == "mentions" && l.other_id == logs.id),
        "{mentions:?}"
    );

    let all = fake.calls.lock().unwrap().join("\n");
    assert!(all.contains("currentUser()"), "{all}");
    assert!(all.contains("\"cloudId\":\"cloud-1\""));
    assert!(all.contains("\"orderBy\":\"-created\""), "{all}");
    assert_eq!(calls(&fake, "listJiraIssueComments"), 2);

    let reps = collect_all(&env, Some("jira")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(
        calls(&fake, "listJiraIssueComments"),
        2,
        "지난 수집 뒤 바뀌지 않은 이슈의 댓글은 다시 읽지 않는다"
    );
}

/// 전용 댓글 도구가 없으면 `getJiraIssue` 의 comment 필드로 읽고, 한 번에 읽는 이슈 수를 넘으면 다음 수집이 잇는다.
#[tokio::test]
async fn jira_comments_fallback_and_cap() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let issues: Vec<Value> = (0..30)
        .map(|n| {
            json!({"key": format!("OPS-{n}"), "fields": {
                "summary": "s", "updated": format!("2026-12-14T10:{n:02}:00.000+0900"),
                "status": {"statusCategory": {"key": "new"}}
            }})
        })
        .collect();
    let fake = Arc::new(
        session()
            .route(
                "POST",
                "\"name\":\"searchJiraIssuesUsingJql\"",
                tool(&json!({"issues": issues, "isLast": true})),
            )
            .route(
                "POST",
                "\"method\":\"tools/list\"",
                tools(json!([{"name": "getJiraIssue", "inputSchema": {"properties": {
                    "cloudId": {}, "issueIdOrKey": {}, "fields": {}
                }}}])),
            )
            .route(
                "POST",
                "\"name\":\"getJiraIssue\"",
                tool(&json!({"fields": {"comment": {"comments": [
                    {"id": "1", "created": "2026-12-14T09:00:00.000+0900", "author": {"accountId": "acc-me"}, "body": "확인"}
                ]}}})),
            ),
    );
    let env = env(&db, &fake);
    let reps = collect_all(&env, Some("jira")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(calls(&fake, "getJiraIssue"), 25);
    assert_eq!(reps[0].counts["comments"], 25);
    assert_eq!(reps[0].counts["comments_deferred"], 5);
    let all = fake.calls.lock().unwrap().join("\n");
    assert!(all.contains("\"fields\":[\"comment\"]"), "{all}");
    assert!(
        items::find_by_source(&db.store, "jira", "cloud-1:OPS-0/comment/1")
            .await
            .unwrap()
            .is_some(),
        "오래된 것부터"
    );

    let reps = collect_all(&env, Some("jira")).await.unwrap();
    assert_eq!(calls(&fake, "getJiraIssue"), 30);
    assert_eq!(reps[0].counts["comments"], 5);
    assert!(!reps[0].counts.contains_key("comments_deferred"));
    collect_all(&env, Some("jira")).await.unwrap();
    assert_eq!(calls(&fake, "getJiraIssue"), 30);
}
