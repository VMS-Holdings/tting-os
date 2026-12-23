//! 내 일 읽기(Task MCP) 시험 — 서비스마다 열린 일 · 닫힌 일 · 빠진 일 · 새 댓글.

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_collect::Account;
use tting_task_manager_collect::fake::{FakeHttp, FakeTokens, linear_knowing};
use tting_task_manager_collect::work::{Known, Work, files, inbox, read};
use tting_task_manager_config::Config;
use tting_task_manager_db::DbFile;
use tting_task_manager_store::items::{self, NewAsk, NewItem};

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn known(id: &str) -> Known {
    Known {
        id: id.into(),
        url: Some(format!("https://example.com/{id}")),
        review: false,
        judge: false,
        updated_at: Some(at("2026-12-10T00:00:00Z")),
        seen_at: at("2026-12-10T00:00:00Z"),
    }
}

/// 원격 MCP 세션: 도구 이름(또는 본문 조각)마다 답.
fn mcp(tools: &[&str]) -> FakeHttp {
    let defs: Vec<Value> = tools.iter().map(|t| json!({"name": t})).collect();
    let rpc = |result: Value| json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": result}});
    FakeHttp::default()
        .route("POST", "\"method\":\"initialize\"", rpc(json!({})))
        .route(
            "POST",
            "notifications/initialized",
            json!({"__status": 202}),
        )
        .route("POST", "tools/list", rpc(json!({"tools": defs})))
}

/// 옛 이름만 아는 Linear MCP. 새 이름을 부르면 「없는 도구」라고 답한다.
fn old_linear() -> FakeHttp {
    linear_knowing(false, mcp(&[]))
}

/// 새 이름만 아는 Linear MCP. 옛 이름을 부르면 「없는 도구」라고 답한다.
fn new_linear() -> FakeHttp {
    linear_knowing(true, mcp(&[]))
}

/// 새 도구의 응답: 구조화된 내용으로 온다.
fn structured(v: Value) -> Value {
    let result = json!({"content": [{"type": "text", "text": "(text form)"}], "structuredContent": v, "isError": false});
    json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": result}})
}

fn tool(v: Value) -> Value {
    let text = json!({"content": [{"type": "text", "text": v.to_string()}]});
    json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": text}})
}

fn tool_error(text: &str) -> Value {
    let e = json!({"isError": true, "content": [{"type": "text", "text": text}]});
    json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": e}})
}

/// 오늘에서 `days` 일 전 (나를 부른 글은 최근 것만 읽는다).
fn ago(days: i64) -> String {
    (Utc::now() - Duration::days(days)).to_rfc3339()
}

async fn run(http: &FakeHttp, yml: &str, known: &[Known]) -> AppResult<Vec<Work>> {
    run_since(http, yml, known, None).await
}

async fn run_since(
    http: &FakeHttp,
    yml: &str,
    known: &[Known],
    last_read: Option<DateTime<Utc>>,
) -> AppResult<Vec<Work>> {
    let cfg: Config = tting_task_manager_config::parse(yml).unwrap();
    let (name, a) = cfg.accounts.iter().next().unwrap();
    let tokens = FakeTokens::default().with(name, "tok");
    let acc = Account::from_config(name, a);
    read(http, &tokens, &cfg, None, &acc, known, last_read).await
}

fn brief(found: &[Work]) -> Vec<(&str, &str)> {
    let mut v: Vec<(&str, &str)> = found
        .iter()
        .map(|w| (w.id.as_str(), w.status.as_str()))
        .collect();
    v.sort();
    v
}

const LINEAR: &str =
    "connections: {l: {name: L, provider: linear, identity: {id: 'w1:me-1', label: me}}}
accounts: {a: {source: linear, connection: l, mcp_url: 'https://mcp.linear.app/mcp'}}";

#[tokio::test]
async fn linear_reads_open_issues_and_what_became_of_the_rest() {
    let issue = |id: &str, kind: &str, name: &str| {
        json!({"id": id, "title": format!("{id} 제목"), "url": format!("https://linear.app/x/issue/{id}"),
            "status": name, "statusType": kind, "dueDate": "2026-12-20", "priority": {"value": 2, "name": "High"},
            "createdAt": "2026-11-03T00:00:00Z", "updatedAt": "2026-12-15T00:00:00Z", "assigneeId": "me-1"})
    };
    let page = |v: Vec<Value>| tool(json!({"issues": v, "hasNextPage": false}));
    let mut lost = issue("T-4", "started", "In Progress");
    lost["assigneeId"] = json!("someone-else");
    let http = old_linear()
        .route("POST", "\"state\":\"triage\"", page(vec![]))
        .route("POST", "\"state\":\"backlog\"", page(vec![issue("T-1", "backlog", "Backlog")]))
        .route("POST", "\"state\":\"unstarted\"", page(vec![]))
        .route("POST", "\"state\":\"started\"", page(vec![issue("T-2", "started", "In Review")]))
        .route("POST", "\"id\":\"T-3\"", tool(issue("T-3", "completed", "Done")))
        .route("POST", "\"id\":\"T-4\"", tool(lost))
        .route("POST", "\"id\":\"T-5\"", tool_error("Entity not found: Issue"))
        .route("POST", "\"issueId\":\"T-2\"", tool(json!({"comments": [
            {"id": "c1", "body": "옛 댓글", "createdAt": "2026-12-09T00:00:00Z", "author": {"name": "Bob"}},
            {"id": "c2", "body": "확인 부탁", "createdAt": "2026-12-14T00:00:00Z", "author": {"name": "Bob"}}
        ]})))
        .route("POST", "\"issueId\":\"T-3\"", tool(json!({"comments": []})))
        .route("POST", "get_notifications", tool_error("Forbidden: missing scope"));
    let before: Vec<Known> = ["T-2", "T-3", "T-4", "T-5"].map(known).into();
    let found = run(&http, LINEAR, &before).await.unwrap();
    assert_eq!(
        brief(&found),
        [("T-1", "backlog"), ("T-2", "in_review"), ("T-3", "done")],
        "다른 사람에게 넘어간 것과 지워진 것은 빠진다"
    );
    let w = found.iter().find(|w| w.id == "T-2").unwrap();
    assert_eq!(w.priority.as_deref(), Some("high"));
    assert_eq!(w.due.unwrap().to_string(), "2026-12-20");
    assert_eq!(w.created_at, Some(at("2026-11-03T00:00:00Z")));
    assert_eq!(w.comments.len(), 1, "지난번에 읽은 뒤의 댓글만");
    assert_eq!(w.comments[0].author.as_deref(), Some("Bob"));

    let http = old_linear().route("POST", "list_issues", tool_error("timeout"));
    assert!(
        run(&http, LINEAR, &before).await.is_err(),
        "다 읽지 못하면 오류다"
    );
}

/// 새 이름만 아는 Linear MCP 에서도 같은 일이 같은 모양으로 들어온다 (#367).
#[tokio::test]
async fn linear_reads_the_same_from_the_new_tool_names() {
    let issue = |id: &str, kind: &str, name: &str, who: &str| {
        json!({"id": format!("uuid-{id}"), "type": "Issue", "identifier": id, "title": format!("{id} 제목"), "url": format!("https://linear.app/x/issue/{id}"),
            "status": name, "statusType": kind, "dueDate": "2026-12-20", "priority": "High",
            "createdAt": "2026-11-03T00:00:00Z", "updatedAt": "2026-12-15T00:00:00Z", "assignee": {"id": who, "name": who, "email": null}})
    };
    let one = |v: Value| structured(json!({"entities": [v]}));
    let notice = |id: &str, issue: &str, days: i64| {
        json!({"id": format!("n-{id}"), "category": "mentions", "title": format!("{issue} 제목"), "subtitle": "Bob mentioned you",
            "url": format!("https://linear.app/x/issue/{issue}/slug#comment-{id}"), "createdAt": ago(days)})
    };
    let http = new_linear()
        .route("POST", "\"name\":\"ListIssues\"", structured(json!({"page": {"offset": 0, "count": 2, "hasMore": false}, "issues": [
            issue("T-1", "backlog", "Backlog", "me-1"), issue("T-2", "started", "In Review", "me-1")]})))
        .route("POST", "\"name\":\"ListInboxNotifications\"", structured(json!({"page": {"hasMore": false}, "notifications": [
            notice("a", "T-9", 1), notice("b", "T-1", 1)]})))
        .route("POST", "\"comments\":{", structured(json!({"entities": [{"id": "uuid-T-2", "type": "Issue", "comments": {"page": {"count": 2}, "items": [
            {"id": "c1", "body": "옛 댓글", "createdAt": "2026-12-09T00:00:00Z", "author": {"id": "u-b", "name": "Bob"}, "replies": [
                {"id": "c2", "body": "확인 부탁", "createdAt": "2026-12-14T00:00:00Z", "author": {"id": "u-b", "name": "Bob"}}]}]}}]})))
        .route("POST", "\"id\":\"T-3\"", one(issue("T-3", "completed", "Done", "me-1")))
        .route("POST", "\"id\":\"T-4\"", one(issue("T-4", "started", "In Progress", "someone-else")))
        .route("POST", "\"id\":\"T-5\"", structured(json!({"entities": []})));
    let before: Vec<Known> = ["T-2", "T-4", "T-5"].map(known).into();
    let mut gone = known("T-3");
    gone.updated_at = None;
    let before: Vec<Known> = before.into_iter().chain([gone]).collect();
    let found = run(&http, LINEAR, &before).await.unwrap();
    assert_eq!(
        brief(&found),
        [
            ("T-1", "backlog"),
            ("T-2", "in_review"),
            ("T-3", "done"),
            ("T-9#comment-a", "todo")
        ],
        "다른 사람에게 넘어간 것과 지워진 것, 내 이슈의 알림은 빠진다"
    );
    let w = found.iter().find(|w| w.id == "T-2").unwrap();
    assert_eq!(w.priority.as_deref(), Some("high"));
    assert_eq!(w.due.unwrap().to_string(), "2026-12-20");
    assert_eq!(w.created_at, Some(at("2026-11-03T00:00:00Z")));
    assert_eq!(
        w.comments.len(),
        1,
        "지난번에 읽은 뒤의 댓글만, 답글도 읽는다"
    );
    assert_eq!(w.comments[0].id, "c2");
    assert_eq!(w.comments[0].author.as_deref(), Some("Bob"));
    let called = found.iter().find(|w| w.id == "T-9#comment-a").unwrap();
    assert!(called.judge);
    assert_eq!(called.body.as_deref(), Some("Bob mentioned you"));
    let asked = http.calls.lock().unwrap().join("\n");
    for old in [
        "list_issues",
        "get_issue",
        "list_comments",
        "get_notifications",
    ] {
        assert!(!asked.contains(old), "옛 이름 {old} 은 부르지 않는다");
    }
}

#[tokio::test]
async fn linear_reads_comments_that_call_me() {
    let notice = |id: &str, issue: &str, category: &str, days: i64| {
        json!({"id": format!("n-{id}"), "category": category, "title": format!("{issue} 제목"), "subtitle": "Bob commented: 확인 부탁해요",
            "url": format!("https://linear.app/x/issue/{issue}/slug#comment-{id}"), "createdAt": ago(days)})
    };
    let issue = |id: &str, kind: &str| json!({"id": id, "title": id, "status": kind, "statusType": kind, "assigneeId": "bob"});
    let mine = json!({"id": "T-1", "title": "내 이슈", "status": "Todo", "statusType": "unstarted", "assigneeId": "me-1"});
    let http = old_linear()
        .route(
            "POST",
            "\"state\":\"unstarted\"",
            tool(json!({"issues": [mine]})),
        )
        .route("POST", "\"state\":", tool(json!({"issues": []})))
        .route(
            "POST",
            "get_notifications",
            tool(json!({"notifications": [
                notice("a", "T-9", "mentions", 1),
                notice("b", "T-1", "mentions", 1),
                notice("c", "T-9", "statusChanges", 1),
                notice("d", "T-9", "commentsAndReplies", 30),
                notice("e", "T-7", "mentions", 1),
            ]})),
        )
        .route("POST", "\"id\":\"T-7\"", tool(issue("T-7", "started")))
        .route("POST", "\"id\":\"T-8\"", tool(issue("T-8", "completed")));
    let called = |id: &str| Known {
        judge: true,
        ..known(id)
    };
    let before = [called("T-7#comment-e"), called("T-8#comment-z")];
    let found = run(&http, LINEAR, &before).await.unwrap();
    assert_eq!(
        brief(&found),
        [
            ("T-1", "todo"),
            ("T-7#comment-e", "todo"),
            ("T-8#comment-z", "done"),
            ("T-9#comment-a", "todo"),
        ],
        "내게 배정된 이슈의 댓글과 상태 변경, 오래된 알림은 빠진다"
    );
    let of = |id: &str| found.iter().find(|w| w.id == id).unwrap();
    let new = of("T-9#comment-a");
    assert!(new.judge && !new.status_only && !of("T-1").judge);
    assert_eq!(new.body.as_deref(), Some("Bob commented: 확인 부탁해요"));
    assert!(
        of("T-7#comment-e").status_only,
        "이미 할 일이면 이슈의 상태만 본다"
    );
}

#[tokio::test]
async fn linear_reads_the_same_with_an_api_key() {
    let issue = |id: &str, who: &str, kind: &str| {
        json!({"id": id, "identifier": id, "title": id, "url": format!("https://linear.app/x/issue/{id}/slug"), "priority": 2,
            "state": {"name": kind, "type": kind}, "assignee": {"id": who}, "createdAt": "2026-11-03T00:00:00Z", "updatedAt": ago(1)})
    };
    let notice = json!({"id": "n1", "category": "mentions", "createdAt": ago(1), "actor": {"name": "Bob"},
        "issue": {"title": "남의 이슈", "url": "https://linear.app/x/issue/T-9/slug"},
        "comment": {"body": "@me 확인 부탁", "url": "https://linear.app/x/issue/T-9/slug#comment-a"}});
    let mine = json!({"data": {"viewer": {"id": "me-1", "assignedIssues": {"nodes": [issue("T-1", "me-1", "started")], "pageInfo": {"hasNextPage": false}}}}});
    let http = FakeHttp::default()
        .route("POST", "assignedIssues", mine)
        .route(
            "POST",
            "notifications(first",
            json!({"data": {"notifications": {"nodes": [notice, {}]}}}),
        )
        .route(
            "POST",
            "\"id\":\"T-8\"",
            json!({"data": {"issue": issue("T-8", "bob", "completed")}}),
        );
    let before = [Known {
        judge: true,
        ..known("T-8#comment-z")
    }];
    let found = run(&http, "accounts: {a: {source: linear}}", &before)
        .await
        .unwrap();
    assert_eq!(
        brief(&found),
        [
            ("T-1", "in_progress"),
            ("T-8#comment-z", "done"),
            ("T-9#comment-a", "todo"),
        ]
    );
    let called = found.iter().find(|w| w.judge && !w.status_only).unwrap();
    assert_eq!(called.from.as_deref(), Some("Bob"));
    assert_eq!(called.body.as_deref(), Some("@me 확인 부탁"));
    assert_eq!(found[0].created_at, Some(at("2026-11-03T00:00:00Z")));
    assert!(
        called.created_at.is_some() && called.created_at == called.updated_at,
        "나를 부른 글은 그 글을 쓴 때"
    );
}

#[tokio::test]
async fn github_tells_review_requests_from_my_work() {
    let item = |n: i64, pr: bool| {
        let mut v = json!({"repository_url": "https://api.github.com/repos/acme/app", "number": n, "title": format!("#{n}"),
            "state": "open", "html_url": format!("https://github.com/acme/app/issues/{n}"),
            "created_at": "2026-11-03T00:00:00Z", "updated_at": "2026-12-15T00:00:00Z"});
        if pr {
            v["pull_request"] = json!({"merged_at": null});
        }
        v
    };
    let mut merged = item(4, true);
    merged["state"] = json!("closed");
    merged["pull_request"]["merged_at"] = json!("2026-12-15T00:00:00Z");
    let mut dropped = item(5, false);
    dropped["state"] = json!("closed");
    dropped["state_reason"] = json!("not_planned");
    let mut late = item(7, false);
    late["assignees"] = json!([{"login": "me"}]);
    let list = |v: Vec<Value>| json!({"items": v});
    let http = FakeHttp::default()
        .route("GET", "mentions", list(vec![item(3, true)]))
        .route("GET", "is%3Aissue", list(vec![item(1, false)]))
        .route("GET", "review-requested", list(vec![item(3, true)]))
        .route("GET", "is%3Apr", list(vec![item(2, true)]))
        .route("GET", "requested_reviewers", json!({"users": []}))
        .route("GET", "issues/4?", json!([]))
        .route("GET", "/comments", json!([]))
        .route("GET", "issues/4", merged)
        .route("GET", "issues/5", dropped)
        .route("GET", "issues/6", item(6, true))
        .route("GET", "issues/7", late)
        .route("GET", "issues/8", item(8, false))
        .route("GET", "issues/9", item(9, true))
        .route("GET", "/user", json!({"login": "me"}));
    let mut before: Vec<Known> = [4, 5, 6, 7, 8, 9]
        .map(|n| known(&format!("acme/app#{n}")))
        .into();
    // 6 은 판정이 생기기 전에 바로 할 일이 된 리뷰 요청, 9 는 판정을 거쳐 할 일이 된 리뷰 요청이다
    before[2].review = true;
    before[5].review = true;
    before[5].judge = true;
    let found = run(&http, "accounts: {g: {source: github}}", &before)
        .await
        .unwrap();
    assert_eq!(
        brief(&found),
        [
            ("acme/app#1", "todo"),
            ("acme/app#2", "in_review"),
            ("acme/app#3", "todo"),
            ("acme/app#4", "done"),
            ("acme/app#5", "canceled"),
            ("acme/app#6", "done"),
            ("acme/app#7", "todo"),
            ("acme/app#9", "done"),
        ],
        "리뷰를 마친 요청은 끝난 일이고, 담당이 풀린 이슈는 빠진다"
    );
    let of = |id: &str| found.iter().find(|w| w.id == id).unwrap();
    assert!(of("acme/app#3").review && !of("acme/app#2").review);
    assert!(
        of("acme/app#3").judge && !of("acme/app#3").status_only,
        "리뷰 요청은 할 일인지 판정한다"
    );
    assert_eq!(
        of("acme/app#9").title,
        "#9",
        "리뷰 요청은 PR 을 그대로 다시 읽는다"
    );
    assert_eq!(
        of("acme/app#1").created_at,
        Some(at("2026-11-03T00:00:00Z"))
    );
    assert!(
        found.iter().all(|w| w.review == w.judge),
        "배정된 일은 판정하지 않고, 이미 받은 PR 은 나를 부른 글로 또 세지 않는다"
    );
}

#[tokio::test]
async fn github_reads_what_called_me() {
    let item = |n: i64, body: &str, created: i64, updated: i64| {
        json!({"repository_url": "https://api.github.com/repos/acme/app", "number": n, "title": format!("#{n}"), "body": body,
            "state": "open", "html_url": format!("https://github.com/acme/app/issues/{n}"), "user": {"login": "bob"},
            "created_at": ago(created), "updated_at": ago(updated)})
    };
    let comment = |id: i64, who: &str, text: &str| json!({"id": id, "user": {"login": who}, "body": text, "html_url": "https://github.com/c", "created_at": ago(1)});
    let list = |v: Vec<Value>| json!({"items": v});
    let called = list(vec![
        item(1, "본문", 2, 1),
        item(2, "@Me 봐 주세요", 2, 1),
        item(4, "@me 옛날 글", 90, 1),
        item(5, "@me 그대로인 글", 5, 5),
    ]);
    let closed = json!({"repository_url": "https://api.github.com/repos/acme/app", "number": 6, "title": "#6", "state": "closed"});
    let http = FakeHttp::default()
        .route("GET", "mentions", called)
        .route("GET", "search/issues", list(vec![]))
        .route(
            "GET",
            "issues/1/comments",
            json!([
                comment(11, "eve", "@me 확인 부탁"),
                comment(12, "me", "@me 메모"),
                comment(13, "bob", "네"),
                comment(14, "eve", "@me 이미 할 일")
            ]),
        )
        .route("GET", "/comments", json!([]))
        .route("GET", "issues/1", item(1, "본문", 2, 1))
        .route("GET", "issues/6", closed)
        .route("GET", "/user", json!({"login": "me"}));
    let before = ["acme/app#1#issuecomment-14", "acme/app#6#body"].map(|id| Known {
        judge: true,
        ..known(id)
    });
    let last = Some(Utc::now() - Duration::days(3));
    let found = run_since(&http, "accounts: {g: {source: github}}", &before, last)
        .await
        .unwrap();
    assert_eq!(
        brief(&found),
        [
            ("acme/app#1#issuecomment-11", "todo"),
            ("acme/app#1#issuecomment-14", "todo"),
            ("acme/app#2#body", "todo"),
            ("acme/app#6#body", "done"),
        ],
        "내 메모와 오래전에 부른 글은 받지 않는다"
    );
    let first = found.iter().find(|w| w.id.ends_with("-11")).unwrap();
    assert!(first.judge && !first.status_only);
    assert_eq!(first.body.as_deref(), Some("@me 확인 부탁"));
    assert_eq!(first.from.as_deref(), Some("eve"));
    assert_eq!(first.thread.as_deref(), Some("acme/app#1"));
    assert!(
        first.created_at.is_some() && first.created_at == first.updated_at,
        "이슈가 아니라 나를 부른 댓글을 쓴 때"
    );
    let calls = http.calls.lock().unwrap().join("\n");
    assert!(
        !calls.contains("issues/5/comments"),
        "지난번에 읽은 뒤로 그대로인 글은 다시 읽지 않는다: {calls}"
    );
}

#[tokio::test]
async fn jira_reads_every_site() {
    let issue = |key: &str, category: &str| {
        json!({"key": key, "fields": {"summary": "배포 점검", "status": {"name": "진행 중", "statusCategory": {"key": category}},
            "priority": {"name": "Highest"}, "duedate": "2026-12-19",
            "created": "2026-11-03T09:00:00.000+0900", "updated": "2026-12-15T09:00:00.000+0900",
            "assignee": {"accountId": "712020:me"}}})
    };
    let http = mcp(&["getJiraIssue"])
        .route(
            "POST",
            "getAccessibleAtlassianResources",
            tool(json!([{"id": "c1", "url": "https://acme.atlassian.net"}])),
        )
        .route(
            "POST",
            "searchJiraIssuesUsingJql",
            tool(json!({"issues": [issue("OPS-1", "indeterminate")], "isLast": true})),
        )
        .route("POST", "OPS-2", tool(issue("OPS-2", "done")));
    let yml =
        "connections: {j: {name: J, provider: atlassian, identity: {id: '712020:me', label: me}}}
accounts: {a: {source: jira, connection: j, mcp_url: 'https://mcp.atlassian.com/v2/mcp'}}";
    let mut k = known("c1:OPS-2");
    k.updated_at = Some(at("2026-12-15T00:00:00Z"));
    let found = run(&http, yml, &[k]).await.unwrap();
    assert_eq!(
        brief(&found),
        [("c1:OPS-1", "in_progress"), ("c1:OPS-2", "done")]
    );
    assert_eq!(found[0].title, "OPS-1 배포 점검");
    assert_eq!(found[0].priority.as_deref(), Some("urgent"));
    assert_eq!(found[0].created_at, Some(at("2026-11-03T00:00:00Z")));
    assert_eq!(
        found[0].url.as_deref(),
        Some("https://acme.atlassian.net/browse/OPS-1")
    );
}

const FIGMA: &str = "connections: {f: {name: F, provider: figma, identity: {id: '77', label: 'Jin · jin@acme.test'}}}
accounts: {a: {source: figma, connection: f, task_links: ['https://www.figma.com/design/AbCdEfGhIjKlMnOpQrStUv/Home']}}";

#[tokio::test]
async fn figma_turns_mentions_into_work() {
    let c = |id: &str, parent: &str, user: &str, text: &str, resolved: Option<&str>, day: &str| {
        json!({"id": id, "parent_id": parent, "user": {"id": user, "handle": user}, "message": text,
            "resolved_at": resolved, "created_at": format!("2026-12-{day}T00:00:00Z")})
    };
    let http = FakeHttp::default().route(
        "GET",
        "files/AbCdEfGhIjKlMnOpQrStUv/comments",
        json!({"comments": [
            c("1", "", "bob", "@Jin 여백 확인 부탁", None, "09"),
            c("2", "1", "bob", "급합니다", None, "14"),
            c("3", "", "77", "@Jin 혼잣말", None, "14"),
            c("4", "", "bob", "그냥 댓글", None, "14"),
            c("5", "", "bob", "@Jin 끝난 일", Some("2026-12-14T00:00:00Z"), "09"),
            c("6", "", "bob", "@Jin 옛날 일", Some("2026-12-01T00:00:00Z"), "01"),
            {"id": "7", "parent_id": "", "user": {"id": "bob", "handle": "bob"}, "message": "@Jin 색 확인", "created_at": ago(1)},
            {"id": "8", "parent_id": "", "user": {"id": "bob", "handle": "bob"}, "message": "@Jin 묵은 글", "created_at": ago(60)}
        ]}),
    );
    let file = "AbCdEfGhIjKlMnOpQrStUv";
    let before = [known(&format!("{file}:1")), known(&format!("{file}:5"))];
    let found = run(&http, FIGMA, &before).await.unwrap();
    assert_eq!(
        brief(&found),
        [
            (format!("{file}:1").as_str(), "todo"),
            (format!("{file}:5").as_str(), "done"),
            (format!("{file}:7").as_str(), "todo")
        ],
        "새로 받는 것은 최근 글만"
    );
    assert!(found[0].judge && found[0].from.as_deref() == Some("bob"));
    assert_eq!(found[0].created_at, Some(at("2026-12-09T00:00:00Z")));
    assert_eq!(found[0].comments.len(), 1);
    assert_eq!(found[0].comments[0].body, "급합니다");
}

/// `figma` 에서 부른 파일 순서. 부른 파일마다 나를 언급한 댓글 하나가 있다.
fn figma_files(http: &FakeHttp) -> Vec<String> {
    let calls = http.calls.lock().unwrap();
    let file = |c: &String| Some(c.split_once("/files/")?.1.split('/').next()?.to_string());
    calls.iter().filter_map(file).collect()
}

fn mention(at: String) -> Value {
    json!({"comments": [{"id": "1", "parent_id": "", "user": {"id": "bob", "handle": "bob"}, "message": "@Jin 확인 부탁", "created_at": at}]})
}

#[tokio::test]
async fn figma_finds_the_files_by_itself() {
    let file = |n: usize| format!("{n}bCdEfGhIjKlMnOpQrStUv");
    let link = |n: usize| format!("https://www.figma.com/design/{}/Home?node-id=1-2", file(n));
    let ts = |days: i64| format!("{}.000100", (Utc::now() - Duration::days(days)).timestamp());
    let t = tting_task_manager_testkit::sqlite(DbFile::Memory).await;
    let mail = NewItem {
        kind: "mail".into(),
        source: "imap".into(),
        source_id: "m1".into(),
        body: Some(format!("시안입니다. {}", link(4))),
        created_at: Some(Utc::now() - Duration::days(9)),
        ..Default::default()
    };
    items::upsert_item(&t.store, mail).await.unwrap();
    let cfg: Config = tting_task_manager_config::parse(
        "connections: {f: {name: F, provider: figma, identity: {id: '77', label: 'Jin · jin@acme.test'}}}
accounts:
  figma_find: {source: figma, connection: f}
  l: {source: linear, mcp_url: 'https://mcp.linear.app/mcp'}
  s: {source: slack}
  s_off: {source: slack}",
    )
    .unwrap();
    let tokens = ["figma_find", "l", "s"]
        .iter()
        .fold(FakeTokens::default(), |t, a| t.with(a, "tok"));
    let acc = Account::from_config("figma_find", &cfg.accounts["figma_find"]);
    let page = |matches: Value| json!({"ok": true, "messages": {"paging": {"pages": 2}, "matches": matches}});
    let mut http = old_linear()
        .route(
            "GET",
            "&page=2",
            page(json!([{"ts": ts(5), "text": format!("<{}|시안>", link(3))}])),
        )
        .route(
            "GET",
            "search.messages",
            page(json!([
                {"ts": ts(1), "text": "링크 참고", "attachments": [{"from_url": link(1)}]},
                {"ts": ts(2), "text": "https://www.figma.com/files/team/1"}
            ])),
        )
        .route(
            "POST",
            "list_issues",
            tool(json!({"issues": [
                {"id": "T-1", "updatedAt": ago(3)}
            ]})),
        )
        .route("POST", "get_issue", tool(json!({"id": "T-1", "description": format!("[시안]({})", link(2)), "updatedAt": ago(3)})));
    for n in 1..=3 {
        http = http.route("GET", &format!("{}/comments", file(n)), mention(ago(1)));
    }
    let gone = json!({"__status": 404, "__body": {"status": 404, "err": "Not found"}});
    let http = http.route("GET", &format!("{}/comments", file(4)), gone);
    let ask = || read(&http, &tokens, &cfg, Some(&t.store), &acc, &[], None);

    assert_eq!(files("figma", "figma_find"), None, "아직 찾지 않았다");
    let found = ask().await.unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(
        figma_files(&http),
        [file(1), file(2), file(3), file(4)],
        "링크가 최근에 올라온 파일부터"
    );
    assert_eq!(
        files("figma", "figma_find"),
        Some(3),
        "열지 못한 파일은 빼고 센다"
    );

    http.calls.lock().unwrap().clear();
    ask().await.unwrap();
    let calls = http.calls.lock().unwrap().join("\n");
    assert!(
        !calls.contains("&page=2") && !calls.contains("get_issue"),
        "한 번 다 찾은 뒤에는 새 글만 본다"
    );
    assert_eq!(figma_files(&http).len(), 4);
}

#[tokio::test]
async fn figma_keeps_the_tasks_of_files_it_could_not_read() {
    let file = |n: usize| format!("{n}cCdEfGhIjKlMnOpQrStUv");
    let links = |of: &[usize]| {
        let link = |n: &usize| format!("'https://www.figma.com/design/{}'", file(*n));
        of.iter().map(link).collect::<Vec<_>>().join(", ")
    };
    let yml = |account: &str, of: &[usize]| {
        format!(
            "connections: {{f: {{name: F, provider: figma, identity: {{id: '77', label: 'Jin · jin@acme.test'}}}}}}
accounts: {{{account}: {{source: figma, connection: f, task_links: [{}]}}}}",
            links(of)
        )
    };
    let busy = json!({"__status": 429, "__headers": {"Retry-After": "600", "X-Figma-Rate-Limit-Type": "low"}, "__body": ""});
    let mut http = FakeHttp::default().route("GET", &format!("{}/comments", file(2)), busy);
    for n in [1, 3, 4, 5] {
        http = http.route("GET", &format!("{}/comments", file(n)), mention(ago(1)));
    }
    let of = yml("figma_busy", &[1, 2, 3, 4, 5]);
    let before = [1, 2, 5].map(|n| known(&format!("{}:9", file(n))));
    let found = run(&http, &of, &before).await.unwrap();
    let ids: Vec<String> = found.iter().map(|w| w.id.clone()).collect();
    let want = [(1, 1), (3, 1), (4, 1), (2, 9), (5, 9)].map(|(f, c)| format!("{}:{c}", file(f)));
    assert_eq!(ids, want, "읽은 파일에서 지워진 것만 빠진다");
    let still: Vec<bool> = found.iter().map(|w| w.status_only).collect();
    assert_eq!(still, [false, false, false, true, true]);
    assert_eq!(
        figma_files(&http),
        [1, 2, 3, 4].map(file),
        "한도에 걸리면 멈춘다"
    );

    http.calls.lock().unwrap().clear();
    run(&http, &of, &before).await.unwrap();
    assert_eq!(figma_files(&http)[0], file(5), "못 읽은 것부터 읽는다");

    let e = run(&http, &yml("figma_all_busy", &[2]), &[])
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.figma_busy_view"));
}

#[tokio::test]
async fn trello_reads_my_cards() {
    let card = |id: &str, list: &str, done: bool| {
        json!({"id": format!("ari:cloud:trello::card/workspace/w1/{id}"), "name": format!("카드 {id}"), "url": format!("https://trello.com/c/{id}"),
            "list": {"name": list}, "due": {"date": "2026-12-20T03:00:00.000Z", "complete": done}})
    };
    let yml = "accounts: {t: {source: trello, mcp_url: 'https://mcp.trello.com/v1'}}";
    let http = mcp(&[])
        .route("POST", "get_me", tool(json!({"id": "ari:cloud:trello::user/u1", "username": "jin"})))
        .route("POST", "member:jin", tool(json!({"cards": [card("c1", "진행 중", false), card("c2", "Done", true), card("c3", "To do", true)]})))
        .route("POST", "\"action\":\"get\"", tool(json!({"card": card("c4", "To do", true)})));
    let found = run(&http, yml, &[known("c3"), known("c4")]).await.unwrap();
    assert_eq!(
        brief(&found),
        [("c1", "in_progress"), ("c3", "done"), ("c4", "done")]
    );
    assert_eq!(found[0].due.unwrap().to_string(), "2026-12-20");

    let http = mcp(&[])
        .route("POST", "get_me", tool(json!({"username": "jin"})))
        .route(
            "POST",
            "member:jin",
            tool(json!({"cards": [{"cardRef": "c1"}]})),
        );
    assert!(
        run(&http, yml, &[]).await.is_err(),
        "모르는 모양이면 빈 목록이 아니라 오류다"
    );
}

const SCHEMA: &str = r#"<data-source url="collection://d1"><data-source-state>
{"name":"할 일","schema":{"Name":{"type":"title"},"담당자":{"type":"person"},"Status":{"type":"status","groups":{"to_do":[{"name":"Not started"}],"in_progress":[{"name":"In progress"}],"complete":[{"name":"Done"}]}},"기한":{"type":"date"}},"url":"collection://d1"}
</data-source-state></data-source>"#;

#[tokio::test]
async fn notion_reads_rows_assigned_to_me() {
    let page = |status: &str, who: &str| {
        let props =
            json!({"Name": "끝낸 일", "Status": status, "담당자": [format!("user://{who}")]});
        json!({"text": format!("<parent-data-source url=\"collection://d1\"/><properties>\n{props}\n</properties>")})
    };
    let http = mcp(&["notion-fetch", "notion-query-data-sources"])
        .route("POST", "3809afa079ae80e18231f255763d2742", tool(json!({"text": SCHEMA})))
        .route("POST", "notion-query-data-sources", tool(json!({"results": [
            {"Name": "시안 확인", "Status": "In progress", "담당자": "[\"user://me\"]", "date:기한:start": "2026-12-20",
             "url": "https://app.notion.com/p/41a9afa079ae80f0aea0d75e9d78c0d0"}
        ], "has_more": false})))
        .route("POST", "00000000-0000-0000-0000-000000000001", tool(page("Done", "me")))
        .route("POST", "00000000-0000-0000-0000-000000000002", tool(page("In progress", "other")));
    let yml = "connections: {n: {name: N, provider: notion, identity: {id: 'w1:me', label: me}}}
accounts: {a: {source: notion, connection: n, mcp_url: 'https://mcp.notion.com/mcp', task_links: ['https://app.notion.com/p/3809afa079ae80e18231f255763d2742?v=1']}}";
    let before = [
        known("00000000-0000-0000-0000-000000000001"),
        known("00000000-0000-0000-0000-000000000002"),
    ];
    let found = run(&http, yml, &before).await.unwrap();
    assert_eq!(
        brief(&found),
        [
            ("00000000-0000-0000-0000-000000000001", "done"),
            ("41a9afa0-79ae-80f0-aea0-d75e9d78c0d0", "in_progress"),
        ],
        "담당이 바뀐 항목은 빠진다"
    );
    let calls = http.calls.lock().unwrap().join("\n");
    assert!(calls.contains("\"property\":\"담당자\""), "{calls}");
}

#[tokio::test]
async fn notion_without_a_status_is_an_error() {
    let plain = SCHEMA.replace("\"type\":\"status\"", "\"type\":\"text\"");
    let http = mcp(&["notion-fetch", "notion-query-data-sources"]).route(
        "POST",
        "notion-fetch",
        tool(json!({"text": plain})),
    );
    let yml = "accounts: {a: {source: notion, mcp_url: 'https://mcp.notion.com/mcp', task_links: ['https://notion.so/3809afa079ae80e18231f255763d2742']}}";
    let e = run(&http, yml, &[]).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.task_notion_no_status"));
}

#[tokio::test]
async fn what_came_to_me_is_read_from_the_store() {
    let t = tting_task_manager_testkit::sqlite(DbFile::Memory).await;
    let cfg: Config = tting_task_manager_config::parse(
        "people: [{handle: me, name: Me, me: true, slack: U1}, {handle: bob, name: Bob, slack: U2}]",
    )
    .unwrap();
    items::seed_roster(&t, &cfg.people).await.unwrap();
    let me = items::me_person(&t).await.unwrap().unwrap().id;
    let bob = items::person_by_handle(&t, "bob").await.unwrap().unwrap();
    let put = |id: &str, kind: &str, days: i64, from: &str, to_me: bool, meta: Value| {
        let (t, me, from) = (t.clone(), me.clone(), from.to_string());
        let item = NewItem {
            kind: kind.into(),
            title: (kind == "mail").then(|| "견적서".into()),
            body: Some(format!("{id} 검토 부탁드려요\n둘째 줄")),
            source: if kind == "mail" { "imap" } else { "slack" }.into(),
            source_id: id.into(),
            account: Some("w_slack".into()),
            url: Some("https://acme.slack.com/archives/C1/p1".into()),
            meta,
            created_at: Some(at(&ago(days))),
            ..Default::default()
        };
        async move {
            let id = items::upsert_item(&t, item).await.unwrap().item.id;
            items::add_link(&t, &id, &from, "from", "collect", None)
                .await
                .unwrap();
            if to_me {
                items::add_link(&t, &id, &me, "mentions", "collect", None)
                    .await
                    .unwrap();
            }
            id
        }
    };
    let thread = |t: &str| json!({"thread_key": t});
    put("call", "message", 1, &bob, true, thread("t1")).await;
    put("talk", "message", 1, &bob, false, thread("t3")).await;
    put("mine", "message", 1, &me, true, thread("t4")).await;
    put("old", "message", 30, &bob, true, thread("t5")).await;
    put("mail", "mail", 1, &bob, false, json!({})).await;
    put("bulk", "mail", 1, &bob, false, json!({"automated": true})).await;
    let notion = json!({"automated": true, "from": {"name": "Notion Team", "email": "notify@mail.notion.com"}});
    put("notion", "mail", 1, &bob, false, notion).await;
    put("sent", "mail", 1, &bob, false, json!({"sent": true})).await;
    let mut asks = Vec::new();
    for (id, thread_key) in [("closed", "t6"), ("kept", "t7")] {
        let ask = NewAsk {
            origin_item_id: put(id, "message", 20, &bob, true, thread(thread_key)).await,
            thread_key: thread_key.into(),
            title: format!("{id} 정리한 제목"),
            assignee: Some(me.clone()),
            account: Some("w_slack".into()),
            ..Default::default()
        };
        asks.push(items::save_ask(&t, ask).await.unwrap().0.id);
    }
    items::close_ask(&t, &asks[0], "answered", true)
        .await
        .unwrap();
    put("reply", "message", 0, &bob, false, thread("t7")).await;

    let found = inbox::mine(&t, "w_slack", &[known("closed"), known("kept")])
        .await
        .unwrap();
    assert_eq!(
        brief(&found),
        [
            ("call", "todo"),
            ("closed", "done"),
            ("kept", "todo"),
            ("mail", "todo"),
            ("notion", "todo"),
        ],
        "내가 쓴 것 · 남의 대화 · 자동 메일 · 보낸 메일 · 오래된 것은 빠진다"
    );
    let of = |id: &str| found.iter().find(|w| w.id == id).unwrap();
    assert!(of("call").judge);
    assert_eq!(of("call").title, "call 검토 부탁드려요");
    assert_eq!(of("call").from.as_deref(), Some("Bob"));
    assert_eq!(of("call").thread.as_deref(), Some("t1"));
    assert!(
        of("call")
            .created_at
            .is_some_and(|c| Utc::now() - c >= Duration::hours(23)),
        "가져온 때가 아니라 그 글을 쓴 때"
    );
    assert_eq!(of("mail").origin.as_ref().unwrap()["kind"], "mail");
    assert!(of("notion").judge && !of("notion").digest);
    assert_eq!(of("kept").title, "kept 정리한 제목");
    assert_eq!(of("kept").comments[0].id, "reply");
    let found = inbox::mine(&t, "w_slack", &[]).await.unwrap();
    assert!(found.iter().all(|w| w.id != "closed" && w.id != "old"));
    assert!(inbox::mine(&t, "other", &[]).await.unwrap().is_empty());
}
