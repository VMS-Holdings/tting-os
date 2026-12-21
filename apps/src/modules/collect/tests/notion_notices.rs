//! 데이터베이스 링크 없이 Notion 알림을 찾는 시험.

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_collect::Account;
use tting_task_manager_collect::fake::{FakeHttp, FakeTokens};
use tting_task_manager_collect::work::{Event, Known, Work, hurry, read};
use tting_task_manager_config::Config;

const ROADMAP: &str = "00000000-0000-0000-0000-00000000000a";
const PROPOSAL: &str = "00000000-0000-0000-0000-00000000000b";
const SYNC: &str = "00000000-0000-0000-0000-00000000000c";
const DB: &str = "00000000-0000-0000-0000-0000000000db";
const ME: &str = "user://me";
const HANA: &str = "user://hana";

fn ago(hours: i64) -> String {
    (Utc::now() - Duration::hours(hours)).to_rfc3339()
}

fn link(id: &str) -> String {
    format!("https://app.notion.com/p/{}", id.replace('-', ""))
}

fn rpc(result: Value) -> Value {
    json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": result}})
}

fn tool(v: Value) -> Value {
    rpc(json!({"content": [{"type": "text", "text": v.to_string()}]}))
}

fn mcp() -> FakeHttp {
    let tools = [
        "notion-list-pages",
        "notion-search",
        "notion-get-version-changes",
        "notion-get-comments",
        "notion-get-users",
        "notion-fetch",
        "notion-query-data-sources",
    ];
    let defs: Vec<Value> = tools.iter().map(|t| json!({"name": t})).collect();
    FakeHttp::default()
        .route("POST", "\"method\":\"initialize\"", rpc(json!({})))
        .route(
            "POST",
            "notifications/initialized",
            json!({"__status": 202}),
        )
        .route("POST", "tools/list", rpc(json!({"tools": defs})))
}

fn change(kind: &str, by: &[&str], hours: i64, more: Value) -> Value {
    let who: Vec<Value> = by.iter().map(|b| json!({"author": b})).collect();
    let mut v = json!({"type": kind, "action": "edited", "contributors": who, "first_edit_time": ago(hours), "last_edit_time": ago(hours)});
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn changes(url: &str, list: Vec<Value>) -> Value {
    let authors = json!([{"url": ME, "name": "나"}, {"url": HANA, "name": "김하나"}]);
    tool(json!({"type": "changes", "url": url, "authors": authors, "changes": list}))
}

fn comment(id: &str, by: &str, hours: i64, text: &str) -> String {
    format!(
        r#"<comment id="{id}" url="https://app.notion.com/p/x?d=1&amp;pvs=42#{id}" user-url="{by}/x@acme.test" datetime="{}">{text}</comment>"#,
        ago(hours)
    )
}

fn discussion(id: &str, comments: &[String]) -> String {
    format!(
        r#"<discussion id="discussion://p/b/{id}" comment-count="1" type="comment" text-context="예산 &gt; 표">{}</discussion>"#,
        comments.concat()
    )
}

fn comments(list: &[String]) -> Value {
    tool(json!({"text": format!("<discussions>{}</discussions>", list.concat())}))
}

/// 내가 만든 「제안서」와 최근에 본 「로드맵」, 「로드맵」이 든 데이터베이스.
fn workspace(proposal: &[String]) -> FakeHttp {
    let recent = json!({"results": [
        {"type": "page", "url": format!("{}?pvs=204", link(ROADMAP)), "title": "로드맵", "parent_data_source_url": "collection://d1"},
        {"type": "database", "url": link(DB), "title": "문서"},
    ]});
    let made = json!({"results": [{"type": "page", "id": PROPOSAL, "url": link(PROPOSAL), "title": "제안서", "timestamp": ago(24 * 30)}]});
    let people = |list: &[&str]| json!(json!(list).to_string());
    mcp()
        .route("POST", "\"source\":\"recent\"", tool(recent))
        .route("POST", "created_by_user_ids", tool(made))
        .route("POST", "notion-get-users", tool(json!({"results": [{"id": "me", "name": "나"}, {"id": "hana", "name": "김하나"}], "has_more": false})))
        .route("POST", "\"page\":\"collection://d1\"", changes(&link(DB), vec![
            change("properties", &[HANA, ME], 5, json!({"last_edit_time": ago(1), "url": link(SYNC), "title": "싱크 미팅", "data_source_url": "collection://d2",
                "after": {"Status": "In progress", "담당자": people(&[HANA, ME, "user://gone"])}})),
            change("properties", &[HANA], 6, json!({"url": link(ROADMAP), "title": "로드맵", "data_source_url": "collection://d1",
                "before": {"담당자": people(&[ME])}, "after": {"담당자": people(&[ME, HANA])}})),
            change("properties", &[ME], 7, json!({"url": link(PROPOSAL), "title": "제안서", "data_source_url": "collection://d1",
                "before": {"담당자": null}, "after": {"담당자": people(&[ME])}})),
        ]))
        .route("POST", &format!("\"page\":\"{ROADMAP}\""), changes(&link(ROADMAP), vec![
            change("block", &[HANA], 3, json!({"after": "- [ ] 일정 확인 <mention-user url=\"user://me\">나</mention-user> \\~금요일"})),
            change("block", &[HANA], 3, json!({"after": "| | |\n| --- | --- |\n"})),
            change("block", &[ME], 2, json!({"after": "내가 쓴 줄"})),
        ]))
        .route("POST", &format!("\"page_id\":\"{ROADMAP}\""), comments(&[
            discussion("t1", &[comment("c1", HANA, 4, "남의 이야기")]),
            discussion("t2", &[comment("c2", HANA, 4, "<mention url=\"user://me/x@acme.test\">나</mention> 봐 주세요<br />급해요")]),
        ]))
        .route("POST", &format!("\"page_id\":\"{PROPOSAL}\""), comments(proposal))
}

fn asked() -> Vec<String> {
    vec![
        discussion("t3", &[comment("c3", HANA, 2, "언제까지 볼까요?")]),
        discussion(
            "t4",
            &[
                comment("c4", HANA, 3, "좋네요"),
                comment("c5", ME, 1, "고마워요"),
            ],
        ),
        discussion("t5", &[comment("c6", HANA, 24 * 20, "오래된 댓글")]),
    ]
}

async fn run(http: &FakeHttp, account: &str, known: &[Known]) -> AppResult<Vec<Work>> {
    let yml = format!(
        "connections: {{n: {{name: N, provider: notion, identity: {{id: 'w1:me', label: me}}}}}}
accounts: {{{account}: {{source: notion, connection: n, mcp_url: 'https://mcp.notion.com/mcp'}}}}"
    );
    let cfg: Config = tting_task_manager_config::parse(&yml).unwrap();
    let tokens = FakeTokens::default().with(account, "tok");
    let acc = Account::from_config(account, &cfg.accounts[account]);
    read(http, &tokens, &cfg, None, &acc, known, None).await
}

#[tokio::test]
async fn notices_are_found_without_a_database_link() {
    let http = workspace(&asked());
    let found = run(&http, "n_find", &[]).await.unwrap();
    let brief: Vec<(&str, Option<Event>, &str)> = found
        .iter()
        .map(|w| (w.title.as_str(), w.event, w.from.as_deref().unwrap()))
        .collect();
    let calls = http.calls.lock().unwrap().join("\n");
    assert_eq!(
        brief,
        [
            ("싱크 미팅", Some(Event::Assigned), "김하나"),
            ("로드맵", Some(Event::Mentioned), "김하나"),
            ("로드맵", Some(Event::Mentioned), "김하나"),
            ("로드맵", Some(Event::Edited), "김하나"),
            ("제안서", Some(Event::Commented), "김하나"),
        ],
        "내가 한 일 · 이미 있던 담당자 · 남의 대화 · 내가 답한 댓글 · 오래된 댓글은 빠진다\n{calls}"
    );
    assert!(found.iter().all(|w| w.judge && w.status == "todo"));
    let since = Utc::now() - found[0].updated_at.unwrap();
    assert_eq!(since.num_hours(), 5, "그 뒤에 문서를 고친 때가 아니다");
    assert_eq!(found[0].body.as_deref(), Some("담당자 (김하나, 나, ?)"));
    assert_eq!(
        found[1].body.as_deref(),
        Some("@나 봐 주세요\n급해요\n\n> 예산 > 표")
    );
    assert_eq!(
        found[1].url.as_deref(),
        Some("https://app.notion.com/p/x?d=1&pvs=42#c2")
    );
    assert_eq!(
        found[2].body.as_deref(),
        Some("- [ ] 일정 확인 @나 ~금요일")
    );
    assert!(found[3].digest && !found[2].digest);
    assert_eq!(found[3].body.as_deref(), Some("+ 일정 확인 @나 ~금요일"));
    assert_eq!(found[4].id, format!("{PROPOSAL}#t3#c3"));
    assert_eq!(found[4].thread.as_deref(), Some("t3"));
    assert!(
        !calls.contains(&format!("\"page\":\"{PROPOSAL}\"")),
        "한 달 전에 마지막으로 고친 문서의 변경은 읽지 않는다"
    );
}

#[tokio::test]
async fn it_rests_between_rounds_and_brings_replies_to_a_task() {
    let http = workspace(&asked());
    assert_eq!(run(&http, "n_rest", &[]).await.unwrap().len(), 5);
    let id = format!("{PROPOSAL}#t3#c3");
    let known = [Known {
        id: id.clone(),
        url: None,
        review: false,
        judge: true,
        updated_at: None,
        seen_at: Utc::now(),
    }];
    let http = workspace(&[discussion(
        "t3",
        &[
            comment("c3", HANA, 2, "언제까지 볼까요?"),
            comment("c7", HANA, 1, "금요일까지면 돼요"),
        ],
    )]);
    let still = run(&http, "n_rest", &known).await.unwrap();
    assert_eq!(still.len(), 1, "쉬는 동안에도 만든 할 일은 남는다");
    assert!(still[0].status_only && still[0].comments.is_empty());
    assert!(http.calls.lock().unwrap().is_empty());

    hurry("notion", "n_rest").await;
    let found = run(&http, "n_rest", &known).await.unwrap();
    let task = found.iter().find(|w| w.id == id).unwrap();
    assert!(task.status_only);
    let replies: Vec<&str> = task.comments.iter().map(|c| c.body.as_str()).collect();
    assert_eq!(replies, ["금요일까지면 돼요"]);
}

#[tokio::test]
async fn a_rate_limit_waits_and_a_lost_login_is_an_error() {
    let busy = json!({"__status": 429, "__body": "slow down"});
    let http = mcp().route("POST", "notion-", busy);
    assert_eq!(run(&http, "n_busy", &[]).await.unwrap(), []);
    let calls = http.calls.lock().unwrap().len();
    assert_eq!(run(&http, "n_busy", &[]).await.unwrap(), []);
    assert_eq!(http.calls.lock().unwrap().len(), calls);

    // 문서를 보다가 걸려도 쉰다. 남은 문서가 있다고 1분마다 다시 부르지 않는다
    let recent = json!({"results": [{"type": "page", "url": link(ROADMAP), "title": "로드맵"}]});
    let http = mcp()
        .route("POST", "\"source\":\"recent\"", tool(recent))
        .route(
            "POST",
            "\"page_id\"",
            json!({"__status": 429, "__body": "slow down"}),
        );
    assert_eq!(run(&http, "n_page", &[]).await.unwrap(), []);
    let calls = http.calls.lock().unwrap().len();
    assert_eq!(run(&http, "n_page", &[]).await.unwrap(), []);
    assert_eq!(http.calls.lock().unwrap().len(), calls);

    let gone = json!({"__status": 401, "__body": "expired"});
    let http = mcp().route("POST", "notion-", gone);
    assert!(run(&http, "n_gone", &[]).await.is_err());
}
