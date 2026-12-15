//! Jira 수집기 vs 녹화 MCP 응답: 사이트 → JQL 검색 → `issue` · 담당자 `assigned_to` · 보고자 `from`.
//! 사람은 연결한 계정(나) · 명부 `atlassian` 계정 id · 이메일 순으로 잇고, 수집 뒤 대기 링크를 푼다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_os_collect::{CollectEnv, collect_all};
use tting_os_store::items::{self, NewItem};
use tting_os_store::ops;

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

#[tokio::test]
async fn jira_issues_link_roster() {
    let db = tting_os_testkit::sqlite(tting_os_db::DbFile::Memory).await;
    let fake = Arc::new(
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
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: fake.clone(),
        tokens: Arc::new(FakeTokens::default().with("work_jira", "atl-token")),
        mailbox: Arc::new(FakeMailbox::new("")),
    };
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

    assert_eq!(reps[0].counts["link_refs_resolved"], 1);
    let refs = ops::link_refs_of(&db.store, &msg.id).await.unwrap();
    assert_eq!(refs[0].target_item_id.as_deref(), Some(logs.id.as_str()));
    let mentions = items::links_of(&db.store, &msg.id).await.unwrap();
    assert!(
        mentions
            .iter()
            .any(|l| l.rel == "mentions" && l.other_id == logs.id),
        "{mentions:?}"
    );

    let calls = fake.calls.lock().unwrap().join("\n");
    assert!(calls.contains("currentUser()"), "{calls}");
    assert!(calls.contains("\"cloudId\":\"cloud-1\""));
}
