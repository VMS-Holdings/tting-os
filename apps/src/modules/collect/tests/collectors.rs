//! 수집기 vs 녹화 JSON. DB 시험은 `TTING_OS_TEST_PG_URL` 일 때만.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_collect::fake::{FakeHttp, FakeSecrets, fixture};
use tting_os_collect::{CollectEnv, collect_all};
use tting_os_config::Config;
use tting_os_db::Db;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_store::items;

fn fx() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn config(token_file: &Path) -> Config {
    let y = format!(
        r#"
people:
  - {{handle: me, name: 나, me: true, slack: UME, github: me-gh, linear: me@acme.com, email: me@acme.com}}
  - {{handle: bob, name: Bob, slack: UBOB, github: bob-gh, linear: bob@acme.com, email: bob@acme.com}}
vaults:
  work: {{default: true}}
workspaces:
  - name: acme
    projects:
      - {{name: r, git: {{url: "https://github.com/o/r.git"}}}}
      - {{name: docs, tting: true}}
accounts:
  work_slack: {{source: slack, vault: work, collect_from: "2026-01-01", channels: [C200]}}
  work_github: {{source: github, vault: work, collect_from: "2026-01-01"}}
  work_linear: {{source: linear, vault: work, collect_from: "2026-01-01", review_state_names: [In Review]}}
  work_notion: {{source: notion, vault: work, collect_from: "2026-01-01", meeting_notes: [MEET-DB-1]}}
  work_gmail: {{source: gmail, vault: work, collect_from: "2026-01-01", token_file: "{tf}"}}
  work_cal: {{source: calendar, vault: work, collect_from: "2026-01-01", token_file: "{tf}"}}
  me_naver: {{source: caldav, vault: work, collect_from: "2026-01-01", username: naverid}}
  me_linear: {{source: linear, vault: work, collect_from: "2026-01-01", mcp_url: "https://mcp.linear.app/mcp"}}
  me_notion: {{source: notion, vault: work, collect_from: "2026-01-01", mcp_url: "https://mcp.notion.com/mcp"}}
"#,
        tf = token_file.display()
    );
    serde_yaml::from_str(&y).unwrap()
}

fn http() -> FakeHttp {
    let d = fx();
    FakeHttp::default()
        .route("GET", "is:open+involves:", fixture(&d, "gh_open"))
        .route("GET", "updated:%3E%3D", fixture(&d, "gh_updated"))
        .route("GET", "review-requested", fixture(&d, "gh_review"))
        .route("GET", "search/commits", fixture(&d, "gh_commits"))
        .route("GET", "search.messages", fixture(&d, "slack_search"))
        .route("GET", "conversations.info", fixture(&d, "slack_info"))
        .route("GET", "conversations.history", fixture(&d, "slack_history"))
        .route("GET", "conversations.replies", fixture(&d, "slack_replies"))
        .route(
            "GET",
            "usergroups.users.list",
            fixture(&d, "slack_usergroup"),
        )
        .route("GET", "reactions.list", fixture(&d, "slack_reactions"))
        .route(
            "POST",
            "api.linear.app/oauth/token",
            json!({"access_token": "lin_oauth_new", "refresh_token": "r2", "expires_in": 3600}),
        )
        .route(
            "POST",
            "api.linear.app/graphql",
            fixture(&d, "linear_issues"),
        )
        // Linear MCP: 본문 조각으로 고른다 (주소는 모두 /mcp)
        .route(
            "POST",
            "\"method\":\"initialize\"",
            json!({"__status": 200, "__headers": {"Mcp-Session-Id": "s1"}, "__body": {"jsonrpc": "2.0", "id": 0, "result": {}}}),
        )
        .route("POST", "notifications/initialized", json!({"__status": 202}))
        .route(
            "POST",
            "\"name\":\"list_users\"",
            json!({"__status": 200, "__body": format!("event: message\ndata: {}\n\n", mcp_text(1, &json!({"users": [{"id": "u-bob", "email": "bob@acme.com"}], "hasNextPage": false})))}),
        )
        .route(
            "POST",
            "\"name\":\"list_issues\"",
            json!({"__status": 200, "__body": mcp_text(2, &json!({"issues": [
                {"id": "AX-7", "uuid": "lx7", "title": "MCP 로 온 이슈", "description": "", "url": "https://linear.app/x/issue/AX-7", "createdAt": "2026-12-10T00:00:00Z", "updatedAt": "2026-12-12T00:00:00Z", "status": "In Review", "statusType": "started", "assigneeId": "u-bob", "createdById": "u-none", "projectId": "lp1", "project": "IHMS", "team": "AX"},
                {"id": "AX-8", "uuid": "lx8", "title": "남의 이슈", "updatedAt": "2026-12-12T00:00:00Z", "statusType": "unstarted", "assigneeId": "u-none"}
            ], "hasNextPage": false}))}),
        )
        // Notion MCP: 만든 날짜로 검색, 회의록은 본문까지
        .route(
            "POST",
            "tools/list",
            json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": {"tools": [{"name": "notion-search"}, {"name": "notion-fetch"}]}}}),
        )
        .route(
            "POST",
            "\"name\":\"notion-search\"",
            json!({"__status": 200, "__body": mcp_text(2, &json!({"type": "workspace_search", "results": [
                {"id": "np-1", "title": "주간 회의", "url": "https://app.notion.com/p/np1?pvs=204", "type": "page", "timestamp": "2026-12-11T09:00:00.000Z", "path": "Team Hub / 문서 DB / 회의록"},
                {"id": "np-2", "title": "정책 문서", "url": "https://app.notion.com/p/np2?pvs=204", "type": "page", "timestamp": "2026-12-11T02:24:00.000Z", "path": "Team Hub / 문서 DB"},
                {"id": "db-1", "title": "DB", "type": "database", "timestamp": "2026-12-11T02:24:00.000Z"}
            ]}))}),
        )
        .route(
            "POST",
            "\"name\":\"notion-fetch\"",
            json!({"__status": 200, "__body": mcp_text(3, &json!({"title": "주간 회의", "text": "결정: ENG-1 은 금요일까지"}))}),
        )
        .route(
            "POST",
            "mcp.linear.app/token",
            json!({"access_token": "mcp_new", "refresh_token": "mr2", "expires_in": 3600}),
        )
        .route(
            "POST",
            "api.notion.com/v1/search",
            fixture(&d, "notion_search"),
        )
        .route("GET", "/blocks/", fixture(&d, "notion_blocks"))
        .route("GET", "messages/m1?", fixture(&d, "gmail_m1"))
        .route("GET", "messages/m2?", fixture(&d, "gmail_m2"))
        .route("GET", "messages/m3?", fixture(&d, "gmail_m3"))
        .route("GET", "messages?maxResults", fixture(&d, "gmail_list"))
        .route("GET", "calendar/v3/", fixture(&d, "calendar_events"))
        .route("PROPFIND", "current-user-principal", json!(DAV_PRINCIPAL))
        .route("PROPFIND", "calendar-home-set", json!(DAV_HOME))
        .route("PROPFIND", "resourcetype", json!(DAV_LIST))
        .route("REPORT", "calendar-query", json!(DAV_EVENTS))
}

const DAV_PRINCIPAL: &str = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/</d:href><d:propstat><d:prop><d:current-user-principal><d:href>/principals/users/naverid/</d:href></d:current-user-principal></d:prop></d:propstat></d:response></d:multistatus>"#;
const DAV_HOME: &str = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:response><d:href>/principals/users/naverid/</d:href><d:propstat><d:prop><c:calendar-home-set><d:href>/calendar/naverid/</d:href></c:calendar-home-set></d:prop></d:propstat></d:response></d:multistatus>"#;
const DAV_LIST: &str = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:response><d:href>/calendar/naverid/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response><d:response><d:href>/calendar/naverid/default/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>내 캘린더</d:displayname></d:prop></d:propstat></d:response></d:multistatus>"#;
const DAV_EVENTS: &str = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:response><d:href>/calendar/naverid/default/nv1.ics</d:href><d:propstat><d:prop><c:calendar-data>BEGIN:VCALENDAR&#13;
BEGIN:VEVENT&#13;
UID:nv1&#13;
DTSTART;TZID=Asia/Seoul:20261212T140000&#13;
DTEND;TZID=Asia/Seoul:20261212T150000&#13;
SUMMARY:네이버 일정 &amp; 점심&#13;
END:VEVENT&#13;
END:VCALENDAR</c:calendar-data></d:prop></d:propstat></d:response></d:multistatus>"#;

/// MCP `tools/call` 응답 (글 내용에 JSON).
fn mcp_text(id: u64, v: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": v.to_string()}]}})
}

fn secrets() -> FakeSecrets {
    let s = FakeSecrets::with("work_slack", "xoxb-test-token-000");
    s.values
        .lock()
        .unwrap()
        .insert("work_github".into(), "gh-test-token".into());
    let lin = json!({"access_token": "lin_oauth_old", "refresh_token": "r1", "expires_at": "2020-01-01T00:00:00Z", "client_id": "c", "client_secret": "s"});
    s.values
        .lock()
        .unwrap()
        .insert("work_linear".into(), lin.to_string());
    s.values
        .lock()
        .unwrap()
        .insert("work_notion".into(), "ntn_plain".into());
    s.values
        .lock()
        .unwrap()
        .insert("me_naver".into(), "app-password".into());
    // 계정 연결이 MCP OAuth 로 받아 둔 토큰: 만료돼 있어 그 서버에서 갱신한다
    let mcp = json!({"access_token": "mcp_old", "refresh_token": "mr1", "expires_at": "2020-01-01T00:00:00Z", "client_id": "dyn-1", "token_url": "https://mcp.linear.app/token", "resource": "https://mcp.linear.app/mcp"});
    s.values
        .lock()
        .unwrap()
        .insert("me_linear".into(), mcp.to_string());
    let notion = json!({"access_token": "ntn_mcp", "expires_at": "2099-01-01T00:00:00Z", "client_id": "dyn-n", "token_url": "https://mcp.notion.com/token", "resource": "https://mcp.notion.com/mcp"});
    s.values
        .lock()
        .unwrap()
        .insert("me_notion".into(), notion.to_string());
    s
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sql).fetch_one(pool).await.unwrap();
    n
}

async fn by_source(pool: &PgPool, source: &str, sid: &str) -> items::Item {
    items::find_by_source(pool, source, sid)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("{source}/{sid}"))
}

fn rels(links: &[items::LinkRow], rel: &str) -> usize {
    links
        .iter()
        .filter(|l| l.rel == rel && l.dir == "out")
        .count()
}

#[tokio::test]
async fn all_collectors_against_fixtures() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let tf = tmp.path().join("google.json");
    std::fs::write(&tf, r#"{"access_token":"ya29.test"}"#).unwrap();
    let secrets = Arc::new(secrets());
    let env_http = Arc::new(http());
    let env = CollectEnv {
        pool: pool.clone(),
        config: config(&tf),
        http: env_http.clone(),
        secrets: secrets.clone(),
    };

    let reps = collect_all(&env, None).await.unwrap();
    for r in &reps {
        assert_eq!(r.status, "ok", "{}: {:?}", r.account, r.note);
    }
    let rep = |a: &str| reps.iter().find(|r| r.account == a).unwrap().clone();

    // Slack — DM 두 건은 저장 전에 버림, collect_from 이전 글도 버림
    // 사람 두 명 검색에 DM 두 건씩 + 🤖 반응 단 DM 한 건
    assert_eq!(rep("work_slack").counts["dropped_dm"], 5);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM items WHERE meta->>'channel_id' IN ('D111','G222')"
        )
        .await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM items WHERE body LIKE '%DM%'").await,
        0
    );
    assert!(rep("work_slack").counts["before_collect_from"] >= 1);
    let search = fixture(&fx(), "slack_search");
    let root_ts = search["messages"]["matches"][2]["ts"].as_str().unwrap();
    let m = by_source(&pool, "slack", &format!("C100:{root_ts}")).await;
    assert!(m.body.as_deref().unwrap().contains("[REDACTED]"), "scrub");
    let links = items::links_of(&pool, &m.id).await.unwrap();
    assert_eq!(rels(&links, "from"), 1);
    assert_eq!(
        links
            .iter()
            .filter(|l| l.rel == "mentions" && l.other_kind == "person")
            .count(),
        2,
        "멘션 + 그룹 전개: {links:?}"
    );
    let watched = tting_os_store::ops::watched_threads(&pool, true, 10)
        .await
        .unwrap();
    assert_eq!(watched.len(), 1);
    assert_eq!(watched[0].thread_ts, root_ts);
    assert_eq!(
        items::thread_messages(&pool, &format!("slack:C100:{root_ts}"), 10)
            .await
            .unwrap()
            .len(),
        2,
        "감시 스레드 답글"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM items WHERE meta->>'channel_name' = 'news'"
        )
        .await,
        1
    );

    // Slack 🤖 — 처음 읽은 반응은 baseline, DM · 남의 반응은 제외
    assert_eq!(rep("work_slack").counts["handoffs_baseline"], 1);
    let (payload,): (Value,) = sqlx::query_as(
        "SELECT payload FROM activities WHERE verb = 'handoff' AND source_event_id = 'handoff:C100:1797043204.586978'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payload["baseline"], true);
    assert_eq!(payload["url"], "https://x.slack.com/archives/C100/p1");
    assert!(
        payload["text"].as_str().unwrap().contains("[REDACTED]"),
        "scrub"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM activities WHERE verb = 'handoff'"
        )
        .await,
        1
    );

    // GitHub — 스냅샷 · 리뷰 요청 · 커밋
    let pr = by_source(&pool, "github", "o/r#7").await;
    assert_eq!(pr.status.as_deref(), Some("open"));
    let pl = items::links_of(&pool, &pr.id).await.unwrap();
    assert_eq!(rels(&pl, "review_requested"), 2);
    assert_eq!(rels(&pl, "assigned_to"), 1);
    // 받은 사람(target)이 있는 활동 → 자동 트리거 피드
    let me = items::me_person(&pool).await.unwrap().unwrap();
    let feed = tting_os_store::query::activity_feed(&pool, Some(&me.id), None, 0, 100)
        .await
        .unwrap();
    assert!(
        feed.iter().any(|r| r.verb == "review_requested"
            && r.object_source_id.as_deref() == Some("o/r#7")
            && r.object_url.is_some()),
        "{feed:?}"
    );
    assert!(
        feed.iter()
            .all(|r| r.target_id.as_deref() == Some(me.id.as_str()))
    );
    let after = feed.last().unwrap().seq;
    assert!(
        tting_os_store::query::activity_feed(&pool, Some(&me.id), None, after, 100)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        by_source(&pool, "github", "o/r#8").await.status.as_deref(),
        Some("closed")
    );
    by_source(&pool, "github", "o/r@abc123").await;
    assert!(rep("work_github").counts["seeded"] >= 1);
    let subs = tting_os_store::ops::list_subscriptions(&pool, Some("github"), 10)
        .await
        .unwrap();
    assert!(
        subs.iter()
            .filter(|s| s.kind == "person")
            .all(|s| s.seeded_at.is_some() && s.scope_id.starts_with("o/r:"))
    );

    // Linear — review 정규화 · 명부 밖 제외 · 프로젝트 · 토큰 갱신
    assert_eq!(
        by_source(&pool, "linear", "ENG-1").await.status.as_deref(),
        Some("in_review")
    );
    assert_eq!(
        by_source(&pool, "linear", "ENG-2").await.status.as_deref(),
        Some("in_progress")
    );
    assert!(
        items::find_by_source(&pool, "linear", "ENG-3")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM items WHERE kind='project' AND account='work_linear'"
        )
        .await,
        1
    );
    let tok: Value = serde_json::from_str(&secrets.values.lock().unwrap()["work_linear"]).unwrap();
    assert_eq!(tok["access_token"], "lin_oauth_new");
    assert_eq!(tok["refresh_token"], "r2");

    // Notion — 회의록 본문 · 오래된 것 제외
    let meet = by_source(&pool, "notion", "aaaa-1111").await;
    assert_eq!(meet.meta["meeting"], true);
    assert!(meet.body.as_deref().unwrap().contains("배포는 목요일"));
    assert!(by_source(&pool, "notion", "bbbb-2222").await.body.is_none());
    assert!(
        items::find_by_source(&pool, "notion", "cccc-3333")
            .await
            .unwrap()
            .is_none()
    );

    // Gmail — 타인 PR 코멘트만
    by_source(&pool, "mail", "m1").await;
    assert!(
        items::find_by_source(&pool, "mail", "m2")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        items::find_by_source(&pool, "mail", "m3")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(rep("work_gmail").counts["drop:newsletter"], 1);
    assert_eq!(rep("work_gmail").counts["drop:github_own"], 1);

    // Calendar — 명부 참석자만 연결
    let ev = by_source(&pool, "calendar", "ev1").await;
    assert_eq!(
        rels(&items::links_of(&pool, &ev.id).await.unwrap(), "attendee"),
        2
    );

    let calls = env_http.calls.lock().unwrap().clone();

    // Notion MCP — 새로 만든 문서, 회의록만 본문, 데이터베이스는 건너뜀, 주소의 ?pvs 는 뺀다
    let meet = by_source(&pool, "notion", "np-1").await;
    assert_eq!(meet.body.as_deref(), Some("결정: ENG-1 은 금요일까지"));
    assert_eq!(meet.url.as_deref(), Some("https://app.notion.com/p/np1"));
    assert!(meet.tags.contains(&"meeting".to_string()));
    assert_eq!(by_source(&pool, "notion", "np-2").await.body, None);
    assert!(
        items::find_by_source(&pool, "notion", "db-1")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        calls
            .iter()
            .any(|c| c.contains("notion-search") && c.contains("\"start_date\":\"2025-12-30\"")),
        "만든 날짜 하루 앞부터: {:?}",
        calls.iter().find(|c| c.contains("notion-search"))
    );

    // Linear MCP — 갱신은 MCP 서버로(resource 포함), 담당자는 list_users 로 이메일, 명부 밖은 건너뜀
    let m = by_source(&pool, "linear", "AX-7").await;
    assert_eq!(m.status.as_deref(), Some("in_review"));
    assert_eq!(m.account.as_deref(), Some("me_linear"));
    assert!(
        items::find_by_source(&pool, "linear", "AX-8")
            .await
            .unwrap()
            .is_none()
    );
    let saved: Value = serde_json::from_str(&secrets.values.lock().unwrap()["me_linear"]).unwrap();
    assert_eq!(saved["access_token"], "mcp_new");
    let refresh = calls
        .iter()
        .find(|c| c.contains("mcp.linear.app/token"))
        .unwrap();
    assert!(refresh.contains("resource"), "{refresh}");
    assert!(!refresh.contains("client_secret"), "{refresh}");
    assert!(
        calls.iter().any(|c| c.contains("list_issues")
            && c.contains("\"updatedAt\":\"2025-12-31T15:00:00+00:00\"")),
        "첫 회차는 collect_from(KST 자정) 부터: {:?}",
        calls.iter().find(|c| c.contains("list_issues"))
    );

    // CalDAV (네이버) — principal → home → 캘린더 → 일정
    let n = by_source(&pool, "caldav", "nv1").await;
    assert_eq!(n.title.as_deref(), Some("네이버 일정 & 점심"));
    assert_eq!(n.meta["calendar"], "내 캘린더");
    assert_eq!(n.meta["start"], "2026-12-12T05:00:00Z");
    let report = calls.iter().find(|c| c.starts_with("REPORT ")).unwrap();
    assert!(
        report.starts_with("REPORT https://caldav.calendar.naver.com/calendar/naverid/default/ "),
        "{report}"
    );
    assert!(report.contains("expand"));
    assert_eq!(rep("me_naver").counts["calendars"], 1);

    // 두 번째 회차: 중복 없음, 링크 원문(PR · Linear) 연결 완료
    let acts = count(&pool, "SELECT count(*) FROM activities").await;
    let n_items = count(&pool, "SELECT count(*) FROM items").await;
    collect_all(&env, None).await.unwrap();
    assert_eq!(count(&pool, "SELECT count(*) FROM activities").await, acts);
    assert_eq!(count(&pool, "SELECT count(*) FROM items").await, n_items);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM link_refs WHERE status = 'resolved'"
        )
        .await,
        2
    );
    let commit = by_source(&pool, "github", "o/r@abc123").await;
    assert_eq!(
        rels(
            &items::links_of(&pool, &commit.id).await.unwrap(),
            "implements"
        ),
        1
    );
    assert!(
        count(
            &pool,
            "SELECT count(*) FROM collect_runs WHERE status = 'ok'"
        )
        .await
            >= 12
    );
    assert!(
        count(
            &pool,
            "SELECT count(*) FROM activities WHERE occurred_at < '2026-01-01'"
        )
        .await
            == 0
    );
}

#[tokio::test]
async fn missing_token_skips_cleanly() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let cfg: Config = serde_yaml::from_str("accounts:\n  w_slack: {source: slack}\n  w_linear: {source: linear}\n  w_mail: {source: gmail}\n").unwrap();
    let env = CollectEnv {
        pool: pool.clone(),
        config: cfg,
        http: Arc::new(FakeHttp::default()),
        secrets: Arc::new(FakeSecrets::default()),
    };
    let reps = collect_all(&env, None).await.unwrap();
    assert_eq!(reps.len(), 3);
    for r in &reps {
        assert_eq!(r.status, "skipped", "{r:?}");
    }
    assert!(
        reps.iter()
            .find(|r| r.account == "w_slack")
            .unwrap()
            .note
            .as_deref()
            .unwrap()
            .contains("accounts/w_slack")
    );
    let subs = tting_os_store::ops::list_subscriptions(&pool, None, 10)
        .await
        .unwrap();
    assert!(
        subs.iter()
            .all(|s| s.last_status.as_deref() == Some("skipped"))
    );
    // 소스 필터
    assert_eq!(collect_all(&env, Some("mail")).await.unwrap().len(), 1);
}

/// 가짜 앱 MCP `slack_handoff`.
#[derive(Default)]
struct FakeApp {
    calls: std::sync::Mutex<Vec<Value>>,
    down: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl tting_os_collect::handoff::AppTools for FakeApp {
    async fn slack_handoff(&self, args: Value) -> tting_os_base::AppResult<Value> {
        if self.down.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(tting_os_base::AppError::unavailable("꺼짐"));
        }
        self.calls.lock().unwrap().push(args.clone());
        let outcome = if args["baseline"] == true {
            "baseline"
        } else {
            "queued"
        };
        Ok(json!({"outcome": outcome, "task": "#T1"}))
    }
}

#[tokio::test]
async fn slack_robot_reaction_handoff_pushed_once() {
    let Some(pool) = tting_os_db::testing_db(Db::Memory).await else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let cfg: Config = serde_yaml::from_str(
        "people:\n  - {handle: me, me: true, slack: UME}\naccounts:\n  w_slack: {source: slack, collect_from: \"2026-01-01\"}\n",
    )
    .unwrap();
    let reactions = |items: Value| {
        Arc::new(
            FakeHttp::default()
                .route(
                    "GET",
                    "search.messages",
                    json!({"ok": true, "messages": {"matches": []}}),
                )
                .route("GET", "reactions.list", json!({"ok": true, "items": items})),
        )
    };
    let msg = |ts: &str, text: &str| {
        json!({"type": "message", "channel": "C100", "message": {"ts": ts, "user": "UBOB", "text": text,
               "permalink": format!("https://x.slack.com/archives/C100/p{}", ts.replace('.', "")),
               "reactions": [{"name": "robot_face", "users": ["UME"], "count": 1}]}})
    };
    let mk = |http: Arc<FakeHttp>| CollectEnv {
        pool: pool.clone(),
        config: cfg.clone(),
        http,
        secrets: Arc::new(FakeSecrets::with("w_slack", "xoxb-1")),
    };
    // 1회차: 이미 달린 반응은 baseline
    let env = mk(reactions(json!([msg("1797043204.000001", "옛 맡기기")])));
    let reps = collect_all(&env, None).await.unwrap();
    assert_eq!(reps[0].counts["handoffs_baseline"], 1, "{reps:?}");
    // 2회차: 새로 단 반응은 진짜 맡기기
    let env = mk(reactions(json!([
        msg("1797043204.000001", "옛 맡기기"),
        msg("1797049999.000002", "로그 경로 고쳐 주세요")
    ])));
    let reps = collect_all(&env, None).await.unwrap();
    assert_eq!(reps[0].counts["handoffs"], 1, "{reps:?}");
    assert!(!reps[0].counts.contains_key("handoffs_baseline"));
    let _ = tmp;

    // 앱이 꺼져 있으면 넘기지 않고 남긴다
    let app = FakeApp::default();
    app.down.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        tting_os_collect::handoff::push_pending(&pool, &app)
            .await
            .unwrap(),
        0
    );
    app.down.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        tting_os_collect::handoff::push_pending(&pool, &app)
            .await
            .unwrap(),
        2
    );
    let calls = app.calls.lock().unwrap().clone();
    assert_eq!(calls[0]["baseline"], true);
    assert_eq!(calls[1]["baseline"], false);
    assert_eq!(calls[1]["channel"], "C100");
    assert_eq!(calls[1]["ts"], "1797049999.000002");
    assert_eq!(calls[1]["text"], "로그 경로 고쳐 주세요");
    assert_eq!(calls[1]["author"], "UBOB");
    // 한 번만
    assert_eq!(
        tting_os_collect::handoff::push_pending(&pool, &app)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM handoff_push WHERE outcome = 'queued'"
        )
        .await,
        1
    );
}
