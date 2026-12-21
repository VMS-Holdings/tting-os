//! app RPC · MCP 도구 시험.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Ms, Store, all, exec, scalar};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

const CONFIG: &str = "people:
  - {handle: alex, name: Alex, me: true}
  - {handle: mina, name: Mina}
outputs:
  slack_dm_user: U0ME
";

fn ctx() -> TestCtx {
    TestCtx::new(CONFIG)
}

async fn db_ctx() -> (TestCtx, Store) {
    let t = TestCtx::sqlite(CONFIG).await;
    let db = t.ctx.app_sqlite().unwrap().clone();
    (t, db)
}

fn registry(c: &Arc<Ctx>) -> ToolRegistry {
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-tasks"]);
    tting_task_manager_app::tools(c.clone(), &mut reg).expect("도구 등록 (스킬 설명 필요)");
    reg
}

#[test]
fn tools_register_against_real_skills() {
    let t = ctx();
    let c = t.ctx.clone();
    let reg = registry(&c);
    let mut names = reg.names();
    names.sort();
    assert_eq!(
        names,
        vec![
            "capture",
            "decide",
            "get_item",
            "list_tasks",
            "report",
            "search",
            "today",
            "update_item"
        ]
    );
    for t in reg.tools() {
        assert!(!t.description.is_empty());
        for (k, v) in t.input_schema["properties"].as_object().unwrap() {
            assert!(
                v["description"].as_str().is_some_and(|d| !d.is_empty()),
                "{}.{k}",
                t.name
            );
        }
    }
    let rpc = tting_task_manager_app::rpc(c);
    for m in [
        "app.today",
        "app.tasks",
        "app.item",
        "app.capture",
        "app.update",
        "app.move",
        "app.decide",
        "app.undo",
        "app.delete",
        "app.finish",
        "app.memos",
        "app.notes",
        "app.timeline",
        "app.people",
        "app.person_group",
        "app.person_id",
        "app.connections",
        "app.scrum",
        "app.scrum_save",
        "app.search",
        "workspaces.list",
    ] {
        assert!(rpc.names().contains(&m), "{m}");
    }
    assert!(!rpc.names().contains(&"app.merge"));
}

#[tokio::test]
async fn workspaces_list_falls_back_to_default() {
    let t = ctx();
    let c = t.ctx.clone();
    let w = call(&c, "workspaces.list", json!({})).await;
    assert_eq!(w["items"], json!([{"name": "default", "projects": []}]));
}

async fn call(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_task_manager_app::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e}"))
}

#[tokio::test]
async fn capture_decide_undo_move_delete() {
    let (t, pool) = db_ctx().await;
    let c = t.ctx.clone();
    let mut rx = c.events.subscribe();
    let t = call(&c, "app.capture", json!({"title": "캐시 점검 https://linear.app/x/issue/AD-7.", "body": "참고 https://github.com/a/b/pull/3"})).await;
    assert_eq!(t["status"], "todo");
    assert_eq!(
        t["meta"]["links"],
        json!([
            "https://linear.app/x/issue/AD-7",
            "https://github.com/a/b/pull/3"
        ])
    );
    let ev = rx.try_recv().expect("changed 이벤트");
    assert_eq!(ev.kind, "changed");
    let r = t["ref"].as_str().unwrap().to_string();

    // 내일로 → Waiting, 되돌리면 그대로
    let d = call(&c, "app.decide", json!({"ref": r, "action": "tomorrow"})).await;
    assert_eq!(d["decision"]["prev"]["status"], "todo");
    let today = call(&c, "app.today", json!({})).await;
    assert_eq!(today["summary"]["waiting"], 1);
    assert_eq!(today["waiting"][0]["ref"], r);
    assert!(today["board"]["todo"].as_array().unwrap().is_empty());
    // 결정을 바꿔도 prev 는 첫 결정 직전
    let d2 = call(&c, "app.decide", json!({"ref": r, "action": "done"})).await;
    assert_eq!(d2["item"]["status"], "done");
    assert_eq!(d2["decision"]["prev"]["status"], "todo");
    let u = call(&c, "app.undo", json!({"ref": r})).await;
    assert_eq!(u["status"], "todo");
    assert!(u["done_at"].is_null());

    // 원문 상태가 바뀌면 결정 무효
    let ext = tting_task_manager_app::tasks::create(
        &pool,
        tting_task_manager_app::tasks::NewTask {
            title: "슬랙 요청".into(),
            source: Some("slack".into()),
            source_id: Some("C1/p1".into()),
            meta: Some(json!({"source_status": "open"})),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    call(
        &c,
        "app.decide",
        json!({"ref": ext.r#ref(), "action": "ignore"}),
    )
    .await;
    let today = call(&c, "app.today", json!({})).await;
    assert!(
        !today["board"]["todo"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == ext.id.as_str())
    );
    tting_task_manager_app::tasks::set_meta(
        &pool,
        &ext.id,
        "source_status",
        Some(json!("reopened")),
    )
    .await
    .unwrap();
    let today = call(&c, "app.today", json!({})).await;
    assert!(
        today["board"]["todo"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == ext.id.as_str())
    );
    assert_eq!(today["summary"]["requests"], 1);
    let item = call(&c, "app.item", json!({"ref": ext.r#ref()})).await;
    assert_eq!(item["decision"]["effective"], false);

    // Move · Reopen (자동 닫힘)
    tting_task_manager_app::tasks::set_meta(&pool, &ext.id, "auto_closed", Some(json!(true)))
        .await
        .unwrap();
    call(
        &c,
        "app.move",
        json!({"ref": ext.r#ref(), "status": "done"}),
    )
    .await;
    let today = call(&c, "app.today", json!({})).await;
    assert_eq!(today["board"]["done"][0]["auto_closed"], true);
    let re = call(
        &c,
        "app.move",
        json!({"ref": ext.r#ref(), "status": "todo"}),
    )
    .await;
    assert!(re["meta"].get("auto_closed").is_none());
    assert!(call(&c, "app.item", json!({"ref": ext.r#ref()})).await["decision"].is_null());

    // 지우기 — 원문 있는 할 일은 묘비
    let del = call(&c, "app.delete", json!({"ref": ext.r#ref()})).await;
    assert_eq!(del["result"], "deleted");
    let n: i64 = pool
        .read(|c| {
            scalar(
                c,
                "SELECT count(*) FROM task_tombstones WHERE source='slack' AND source_id='C1/p1'",
                [],
            )
        })
        .await
        .unwrap();
    assert_eq!(n, 1);
    let del = call(&c, "app.delete", json!({"ref": r})).await;
    assert_eq!(del["result"], "deleted");
    let n: i64 = pool
        .read(|c| scalar(c, "SELECT count(*) FROM task_tombstones", []))
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn finish_enqueues_outputs_once() {
    let (t, pool) = db_ctx().await;
    let c = t.ctx.clone();
    let t = call(&c, "app.capture", json!({"title": "광고 리포트 수정"})).await;
    let id = t["id"].as_str().unwrap().to_string();
    tting_task_manager_app::tasks::set_meta(&pool, &id, "ticket_ref", Some(json!("AD-12")))
        .await
        .unwrap();
    tting_task_manager_app::tasks::set_status(&pool, &id, "in_review")
        .await
        .unwrap();
    tting_task_manager_app::tasks::set_meta(&pool, &id, "finish_ask", Some(json!({"at": "x"})))
        .await
        .unwrap();
    let task = id.clone();
    pool.write(move |tx| {
        exec(
            tx,
            "INSERT INTO runs (id, task_id, state, note, summary, pr_url, started_at, updated_at, finished_at)
             VALUES ('R1', ?1, 'done', '리포트 고치기', '쿼리 수정', 'https://github.com/a/b/pull/9', ?2, ?2, ?2)",
            params![task, Ms::now()],
        )
    })
    .await
    .unwrap();
    let f = call(&c, "app.finish", json!({"ref": t["ref"]})).await;
    assert_eq!(f["item"]["status"], "done");
    assert!(f["item"]["meta"].get("finish_ask").is_none());
    assert_eq!(f["outputs"].as_array().unwrap().len(), 3);
    // 두 번 눌러도 한 번만
    call(&c, "app.finish", json!({"ref": t["ref"]})).await;
    let rows: Vec<(String, Value)> = pool
        .read(|c| {
            all(
                c,
                "SELECT kind, payload FROM outputs ORDER BY kind",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, tting_task_manager_db::Json<Value>>(1)?.0,
                    ))
                },
            )
        })
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].0, "linear_comment");
    assert!(rows[0].1["body"].as_str().unwrap().contains("pull/9"));
    assert_eq!(rows[1].1, json!({"issue_id": "AD-12", "state": "done"}));
    assert_eq!(rows[2].0, "slack_dm");
    for (k, p) in &rows {
        let target = if k == "slack_dm" { "slack" } else { "linear" };
        tting_task_manager_outputs::testing::check(target, k, p, Some("U0ME")).unwrap();
    }

    // item 상세: runs · live_runs
    let d = call(&c, "app.item", json!({"ref": t["ref"]})).await;
    assert_eq!(d["runs"].as_array().unwrap().len(), 1);
    assert!(d["live_runs"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn memos_notes_timeline_keep_to_the_workspace() {
    let (t, _pool) = db_ctx().await;
    let c = t.ctx.clone();
    for ws in ["acme", "home"] {
        call(
            &c,
            "app.capture",
            json!({"kind": "note", "title": format!("{ws} 메모"), "workspace": ws}),
        )
        .await;
        let task = call(
            &c,
            "app.capture",
            json!({"title": format!("{ws} 일"), "workspace": ws}),
        )
        .await;
        call(
            &c,
            "app.move",
            json!({"ref": task["ref"], "status": "done"}),
        )
        .await;
    }
    let titles = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|i| i["title"].as_str().unwrap().to_string())
            .collect()
    };

    let m = call(&c, "app.memos", json!({"workspace": "acme"})).await;
    assert_eq!(titles(&m["inbox"]), ["acme 메모"]);
    let all = call(&c, "app.memos", json!({})).await;
    assert_eq!(all["inbox"].as_array().unwrap().len(), 2);

    let n = call(
        &c,
        "app.notes",
        json!({"period": "weekly", "workspace": "home"}),
    )
    .await;
    let text = n.to_string();
    assert!(
        text.contains("home 일") && !text.contains("acme 일"),
        "{text}"
    );

    let today = tting_task_manager_base::time::today_kst().to_string();
    let tl = call(
        &c,
        "app.timeline",
        json!({"from": today, "to": today, "workspace": "acme"}),
    )
    .await;
    let text = tl.to_string();
    assert!(
        text.contains("acme 일") && !text.contains("home 일"),
        "{text}"
    );
    assert!(
        text.contains("acme 메모") && !text.contains("home 메모"),
        "{text}"
    );
}

#[tokio::test]
async fn memos_notes_people_search_and_tools() {
    let (t, pool) = db_ctx().await;
    let c = t.ctx.clone();
    let t = call(
        &c,
        "app.capture",
        json!({"title": "광고 캐시 TTL 조정", "body": "Redis 만료를 300초로", "priority": "P1"}),
    )
    .await;
    let r = t["ref"].as_str().unwrap().to_string();
    call(
        &c,
        "app.capture",
        json!({"kind": "note", "title": "그냥 메모"}),
    )
    .await;
    call(
        &c,
        "app.capture",
        json!({"kind": "note", "title": "캐시 메모", "context_ref": r}),
    )
    .await;
    let m = call(&c, "app.memos", json!({})).await;
    assert_eq!(m["inbox"].as_array().unwrap().len(), 1);
    assert_eq!(m["with_context"][0]["task"]["ref"], r);
    let d = call(&c, "app.item", json!({"ref": r})).await;
    assert_eq!(d["comments"].as_array().unwrap().len(), 1);

    let mina = call(&c, "app.capture", json!({"title": "미나 일"})).await;
    tting_task_manager_app::tasks::set_meta(
        &pool,
        mina["id"].as_str().unwrap(),
        "assignee",
        Some(json!("mina")),
    )
    .await
    .unwrap();
    let mem = call(&c, "app.people", json!({})).await;
    assert_eq!(mem["people"][0]["open"].as_array().unwrap().len(), 1);
    assert_eq!(mem["people"][1]["open"][0]["title"], "미나 일");

    call(&c, "app.move", json!({"ref": r, "status": "done"})).await;
    let n = call(&c, "app.notes", json!({"period": "weekly"})).await;
    assert_eq!(n["sections"][0]["heading"], "Done");
    assert_eq!(n["sections"][0]["lines"].as_array().unwrap().len(), 1);
    assert!(
        n["slack_text"]
            .as_str()
            .unwrap()
            .contains("광고 캐시 TTL 조정")
    );
    let today = tting_task_manager_base::time::today_kst().to_string();
    let tl = call(&c, "app.timeline", json!({"from": today, "to": today})).await;
    assert!(tl["days"][0]["entries"].as_array().unwrap().len() >= 4);
    let s = call(&c, "app.scrum", json!({"kind": "evening"})).await;
    assert!(s["text"].as_str().unwrap().contains("광고 캐시 TTL 조정"));

    let s = call(&c, "app.search", json!({"q": "캐시"})).await;
    assert_eq!(s["sections"]["tasks"][0]["ref"], r);
    assert_eq!(s["sections"]["memos"].as_array().unwrap().len(), 1);
    assert!(s["sections"]["knowledge"].as_array().unwrap().is_empty());
    let s = call(
        &c,
        "app.search",
        json!({"q": "300초", "sections": ["tasks"]}),
    )
    .await;
    assert!(
        s["sections"]["tasks"][0]["snippet"]
            .as_str()
            .unwrap()
            .contains("300초")
    );
    assert!(s["sections"].get("memos").is_none());

    // MCP 도구
    let reg = registry(&c);
    let tc = ToolCtx::default();
    let cap = reg
        .call(
            "capture",
            json!({"title": "도구로 만든 일 https://x.slack.com/archives/C1/p2"}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert_eq!(cap.result["source"], "agent");
    let cr = cap.result["ref"].as_str().unwrap().to_string();
    let g = reg
        .call("get_item", json!({"ref": cr}), tc.clone())
        .await
        .unwrap();
    assert!(g.result["live_runs"].is_array());
    let up = reg
        .call(
            "update_item",
            json!({"ref": cr, "priority": "P0", "status": "in_progress"}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert_eq!(up.result["status"], "in_progress");
    assert_eq!(up.result["priority"], "P0");
    assert!(
        reg.call(
            "update_item",
            json!({"ref": cr, "status": "done"}),
            tc.clone()
        )
        .await
        .is_err()
    );
    let rp = reg
        .call(
            "report",
            json!({"ref": cr, "kind": "blocked", "text": "권한이 없어 막힘"}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert!(rp.result["item"]["meta"]["blocked"].is_object());
    let rp = reg
        .call(
            "report",
            json!({"ref": cr, "kind": "done", "text": "다 했음"}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert_eq!(rp.result["item"]["status"], "done");
    let l = reg
        .call(
            "list_tasks",
            json!({"status": "open", "limit": 5}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert!(l.result["items"].as_array().unwrap().len() <= 5);
    let td = reg.call("today", json!({}), tc.clone()).await.unwrap();
    assert!(td.summary.starts_with("Requests "));
    let de = reg
        .call(
            "decide",
            json!({"ref": mina["ref"], "action": "date", "until": "2099-01-01"}),
            tc.clone(),
        )
        .await
        .unwrap();
    assert_eq!(de.result["decision"]["action"], "date");
    let se = reg
        .call("search", json!({"q": "도구로"}), tc)
        .await
        .unwrap();
    assert_eq!(se.result["sections"]["tasks"][0]["ref"], cr);
}

/// 화면에 보이는 스크럼 글의 머리말은 화면 언어를 따른다 (오늘 · 다시 만들기 · 사람).
#[tokio::test]
async fn scrum_headings_follow_the_screen_language() {
    let t = TestCtx::sqlite(&format!("language: ko\n{CONFIG}")).await;
    let c = t.ctx.clone();
    let today = call(&c, "app.today", json!({})).await;
    assert_eq!(
        today["scrum"]["morning"],
        "*어제 한 일*\n• -\n*오늘 할 일*\n• -\n*막힌 일*\n• -"
    );
    assert_eq!(
        today["scrum"]["evening"],
        "*오늘 한 일*\n• -\n*진행 중*\n• -\n*내일 할 일*\n• -"
    );
    let again = call(&c, "app.scrum", json!({"kind": "evening"})).await;
    assert_eq!(again["text"], today["scrum"]["evening"]);
    let people = call(&c, "app.people", json!({})).await;
    assert_eq!(people["people"][0]["scrum"], today["scrum"]["morning"]);

    let en = TestCtx::sqlite(&format!("language: en\n{CONFIG}")).await;
    let today = call(&en.ctx, "app.today", json!({})).await;
    assert_eq!(
        today["scrum"]["morning"],
        "*Yesterday*\n• -\n*Today*\n• -\n*Blockers*\n• -"
    );
}

#[tokio::test]
async fn scrum_save_overrides_generated_text() {
    let (t, pool) = db_ctx().await;
    let c = t.ctx.clone();
    call(&c, "app.capture", json!({"title": "스크럼 재료"})).await;
    let gen_morning = call(&c, "app.today", json!({})).await["scrum"]["morning"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!gen_morning.contains("손으로 고친"));

    // 나 (handle 생략) · 저녁
    let r = call(
        &c,
        "app.scrum_save",
        json!({"kind": "evening", "text": "손으로 고친 저녁"}),
    )
    .await;
    assert_eq!(r["saved"], true);
    assert_eq!(r["handle"], "alex");
    // 다른 사람 · 아침 (@ 붙여도 같은 사람), 두 번 저장하면 덮어쓴다 (upsert)
    call(
        &c,
        "app.scrum_save",
        json!({"handle": "@mina", "kind": "morning", "text": "첫 글"}),
    )
    .await;
    call(
        &c,
        "app.scrum_save",
        json!({"handle": "mina", "kind": "morning", "text": "손으로 고친 미나 아침"}),
    )
    .await;

    let t = call(&c, "app.today", json!({})).await;
    assert_eq!(t["scrum"]["evening"], "손으로 고친 저녁");
    assert_eq!(t["scrum"]["morning"], gen_morning.as_str());
    let m = call(&c, "app.people", json!({})).await;
    let mina = m["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["handle"] == "mina")
        .unwrap();
    assert_eq!(mina["scrum"], "손으로 고친 미나 아침");
    assert_eq!(mina["scrum_saved"], true);
    let alex = m["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["handle"] == "alex")
        .unwrap();
    assert_eq!(alex["scrum_saved"], false);

    // 저장된 줄은 하나 (source_id 로 upsert), kind='daily' · source='manual'
    let day = tting_task_manager_base::time::today_kst();
    let sid = format!("scrum:mina:{day}:morning");
    let (n, kind): (i64, String) = pool
        .read(move |c| {
            all(
                c,
                "SELECT count(*) OVER (), kind FROM items WHERE source = 'manual' AND source_id = ?1",
                [sid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .unwrap()
        .remove(0);
    assert_eq!((n, kind.as_str()), (1, "daily"));
    // 할 일 목록 · 메모에는 섞이지 않는다
    let tasks = call(&c, "app.tasks", json!({})).await;
    assert!(
        tasks["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["kind"] == "task")
    );

    // 빈 글 → 지우고 만든 글로
    let r = call(
        &c,
        "app.scrum_save",
        json!({"kind": "evening", "text": "  "}),
    )
    .await;
    assert_eq!(r["saved"], false);
    let t = call(&c, "app.today", json!({})).await;
    assert_ne!(t["scrum"]["evening"], "손으로 고친 저녁");
    // 모르는 kind 는 거부
    assert!(
        tting_task_manager_app::rpc(c.clone())
            .call("app.scrum_save", json!({"kind": "noon", "text": "x"}))
            .await
            .is_err()
    );
}

/// 그룹은 config.yml 명부에 남고, 연결은 담당이 드러난 할 일 마감을 날짜에 놓는다 (기억 없이).
#[tokio::test]
async fn people_groups_and_connections() {
    const PEOPLE: &str = "people:
  - {handle: alex, name: Alex, me: true}
  - {handle: mina, name: Mina}
ports: {app: 9}
";
    let t = TestCtx::sqlite(PEOPLE).await;
    let (c, pool) = (t.ctx.clone(), t.ctx.app_sqlite().unwrap().clone());
    std::fs::write(c.paths.config_file(), PEOPLE).unwrap();

    call(
        &c,
        "app.person_group",
        json!({"handle": "mina", "group": "VMS"}),
    )
    .await;
    let p = call(&c, "app.people", json!({})).await;
    assert_eq!(p["groups"], json!(["VMS"]));
    assert_eq!(p["people"][1]["group"], "VMS");
    assert_eq!(p["people"][0]["group"], Value::Null);
    assert_eq!(
        c.config().ports.app,
        9,
        "명부만 다시 쓰고 다른 설정은 그대로"
    );

    let mut rx = c.events.subscribe();
    call(
        &c,
        "app.person_id",
        json!({"handle": "mina", "field": "notion", "value": " 338d872b-594c "}),
    )
    .await;
    assert!(
        std::iter::from_fn(|| rx.try_recv().ok())
            .any(|e| e.kind == "changed" && e.data["scope"] == "people"),
        "people 바뀜 알림"
    );
    call(
        &c,
        "app.person_id",
        json!({"handle": "mina", "field": "github", "value": "mina-gh"}),
    )
    .await;
    let p = call(&c, "app.people", json!({})).await;
    assert_eq!(p["people"][1]["ids"]["notion"], "338d872b-594c");
    assert_eq!(p["people"][1]["ids"]["github"], "mina-gh");
    assert_eq!(p["people"][1]["ids"]["slack"], Value::Null);
    assert_eq!(p["people"][1]["group"], "VMS");
    call(
        &c,
        "app.person_id",
        json!({"handle": "mina", "field": "github", "value": ""}),
    )
    .await;
    let text = std::fs::read_to_string(c.paths.config_file()).unwrap();
    assert!(!text.contains("mina-gh"), "{text}");
    assert_eq!(
        c.config().people[1].notion.as_deref(),
        Some("338d872b-594c")
    );
    let rpc = tting_task_manager_app::rpc(c.clone());
    assert!(
        rpc.call(
            "app.person_id",
            json!({"handle": "mina", "field": "handle", "value": "x"})
        )
        .await
        .is_err()
    );
    assert!(
        rpc.call(
            "app.person_id",
            json!({"handle": "nobody", "field": "email", "value": "a@b.c"})
        )
        .await
        .is_err()
    );

    let today = tting_task_manager_base::time::today_kst();
    let due = (today + chrono::Days::new(2)).to_string();
    let it = call(&c, "app.capture", json!({"title": "미나 마감", "due": due})).await;
    tting_task_manager_app::tasks::set_meta(
        &pool,
        it["id"].as_str().unwrap(),
        "assignee",
        Some(json!("mina")),
    )
    .await
    .unwrap();
    call(
        &c,
        "app.capture",
        json!({"title": "담당 없는 마감", "due": due}),
    )
    .await;
    let to = (today + chrono::Days::new(14)).to_string();
    let r = call(
        &c,
        "app.connections",
        json!({"from": today.to_string(), "to": to}),
    )
    .await;
    assert_eq!(r["memory"], false);
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["date"], due);
    assert_eq!(items[0]["handles"], json!(["mina"]));
    assert_eq!(items[0]["ref"], it["ref"]);
}

#[tokio::test]
async fn activity_names_the_screen_agent_or_plugin() {
    let (t, _pool) = db_ctx().await;
    let c = t.ctx.clone();
    let via = |origin: &str| json!({"plugin": "folders", "origin": origin});
    let it = call(
        &c,
        "app.capture",
        json!({"title": "활동 기록", "_via": via("screen")}),
    )
    .await;
    assert_eq!(
        it["source"], "manual",
        "the source column is set by host.call, not _via"
    );
    let r = it["ref"].as_str().unwrap().to_string();
    call(
        &c,
        "app.update",
        json!({"ref": r, "title": "고침", "due": "2026-12-20"}),
    )
    .await;
    call(
        &c,
        "app.move",
        json!({"ref": r, "status": "in_progress", "_via": via("process")}),
    )
    .await;
    call(
        &c,
        "app.decide",
        json!({"ref": r, "action": "tomorrow", "_via": via("screen")}),
    )
    .await;
    call(&c, "app.undo", json!({"ref": r})).await;
    let reg = registry(&c);
    reg.call(
        "update_item",
        json!({"ref": r, "body": "b", "status": "in_review"}),
        ToolCtx::default(),
    )
    .await
    .unwrap();

    let d = call(&c, "app.item", json!({"ref": r})).await;
    let got: Vec<(String, String, Value, Value)> = d["activity"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|e| {
            (
                e["action"].as_str().unwrap().into(),
                e["actor"].as_str().unwrap().into(),
                e["origin"].clone(),
                e["detail"].clone(),
            )
        })
        .collect();
    let row = |a: &str, who: &str, o: Value, d: Value| (a.to_string(), who.to_string(), o, d);
    assert_eq!(
        got,
        vec![
            row("create", "plugin:folders", json!("screen"), json!({})),
            row(
                "update",
                "app",
                Value::Null,
                json!({"fields": ["title", "due"], "changes": {"due": {"from": null, "to": "2026-12-20"}}})
            ),
            row(
                "move",
                "plugin:folders",
                json!("process"),
                json!({"from": "todo", "to": "in_progress"})
            ),
            row(
                "decide",
                "plugin:folders",
                json!("screen"),
                json!({"action": "tomorrow", "until": null})
            ),
            row("undo", "app", Value::Null, json!({})),
            row("update", "agent", Value::Null, json!({"fields": ["body"]})),
            row(
                "move",
                "agent",
                Value::Null,
                json!({"from": "in_progress", "to": "in_review"})
            ),
        ]
    );

    call(&c, "app.delete", json!({"ref": r, "_via": via("screen")})).await;
    let left: i64 = c
        .app_sqlite()
        .unwrap()
        .read(|c| tting_task_manager_db::scalar(c, "SELECT count(*) FROM item_activity WHERE action = 'delete' AND actor = 'plugin:folders'", []))
        .await
        .unwrap();
    assert_eq!(left, 1);
}

#[tokio::test]
async fn reports_and_memos_land_on_the_task_activity() {
    let (t, _pool) = db_ctx().await;
    let c = t.ctx.clone();
    let it = call(&c, "app.capture", json!({"title": "보고 받을 일"})).await;
    let r = it["ref"].as_str().unwrap().to_string();
    let reg = registry(&c);
    reg.call(
        "report",
        json!({"ref": r, "kind": "progress", "text": "반쯤 했다"}),
        ToolCtx::default(),
    )
    .await
    .unwrap();
    reg.call(
        "capture",
        json!({"title": "에이전트 메모", "kind": "note", "context_ref": r}),
        ToolCtx::default(),
    )
    .await
    .unwrap();
    call(
        &c,
        "app.capture",
        json!({"title": "플러그인 메모", "kind": "note", "context_ref": r,
               "_via": {"plugin": "folders", "origin": "process"}}),
    )
    .await;
    call(
        &c,
        "app.report",
        json!({"ref": r, "kind": "blocked", "text": "막혔다"}),
    )
    .await;

    c.set_plugin_namer(|_, id| (id == "folders").then(|| "폴더".to_string()));
    let d = call(&c, "app.item", json!({"ref": r})).await;
    assert_eq!(d["activity"][1]["actor_name"], "폴더");
    assert_eq!(d["activity"][0]["actor_name"], Value::Null);
    let got: Vec<(String, String, Value)> = d["activity"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|e| {
            (
                e["action"].as_str().unwrap().into(),
                e["actor"].as_str().unwrap().into(),
                e["origin"].clone(),
            )
        })
        .collect();
    let row = |a: &str, who: &str, o: Value| (a.to_string(), who.to_string(), o);
    assert_eq!(
        got,
        vec![
            row("create", "app", Value::Null),
            row("report", "agent", Value::Null),
            row("memo", "agent", Value::Null),
            row("memo", "plugin:folders", json!("process")),
            row("report", "app", Value::Null),
        ]
    );
    assert_eq!(d["activity"][0]["detail"], json!({"kind": "blocked"}));
    assert_eq!(d["activity"][1]["detail"]["title"], "플러그인 메모");
}

/// Today 의 「요청 N」과 그것이 여는 목록이 같은 할 일이다 (workspace · 미룬 것 · 상태까지).
#[tokio::test]
async fn today_requests_open_the_same_tasks() {
    let (t, pool) = db_ctx().await;
    let c = t.ctx.clone();
    for (n, source, status, ws) in [
        (1, "slack", "todo", "default"),
        (2, "linear", "backlog", "default"),
        (3, "slack", "in_progress", "default"),
        (4, "manual", "todo", "default"),
        (5, "slack", "todo", "side"),
        (6, "slack", "todo", "default"),
    ] {
        tting_task_manager_app::tasks::create(
            &pool,
            tting_task_manager_app::tasks::NewTask {
                title: format!("t{n}"),
                source: Some(source.into()),
                source_id: Some(format!("s{n}")),
                status: Some(status.into()),
                workspace: Some(ws.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    let all = call(&c, "app.tasks", json!({})).await;
    let six = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["title"] == "t6")
        .unwrap()["ref"]
        .clone();
    call(&c, "app.decide", json!({"ref": six, "action": "tomorrow"})).await;

    for (ws, want) in [("default", vec!["t1", "t2"]), ("side", vec!["t5"])] {
        let today = call(&c, "app.today", json!({"workspace": ws})).await;
        let r = call(&c, "app.tasks", json!({"workspace": ws, "requests": true})).await;
        let mut titles: Vec<&str> = r["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["title"].as_str().unwrap())
            .collect();
        titles.sort_unstable();
        assert_eq!(titles, want, "{ws}");
        assert_eq!(today["summary"]["requests"], json!(want.len()), "{ws}");
    }
}

#[tokio::test]
async fn assignee_due_and_project_are_set_changed_and_logged() {
    let (t, _pool) = db_ctx().await;
    let c = t.ctx.clone();
    let made = call(
        &c,
        "app.capture",
        json!({"title": "견적 보내기", "assignee": "@mina", "due": "2026-12-18", "project": "web"}),
    )
    .await;
    assert_eq!(made["meta"]["assignee"], "mina");
    assert_eq!(made["due"], "2026-12-18");
    assert_eq!(made["project"], "web");
    let r = made["ref"].as_str().unwrap().to_string();
    let people = call(&c, "app.people", json!({})).await;
    assert_eq!(people["people"][0]["open"].as_array().unwrap().len(), 0);
    assert_eq!(people["people"][1]["open"][0]["ref"], r);

    let rpc = tting_task_manager_app::rpc(c.clone());
    let e = rpc
        .call("app.update", json!({"ref": r, "assignee": "nobody"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.unknown_person"));
    let e = rpc
        .call("app.capture", json!({"title": "x", "assignee": "nobody"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.unknown_person"));

    let it = call(
        &c,
        "app.update",
        json!({"ref": r, "assignee": "alex", "due": "", "project": ""}),
    )
    .await;
    assert_eq!(it["meta"]["assignee"], "alex");
    assert_eq!(it["due"], Value::Null);
    assert_eq!(it["project"], Value::Null);
    let it = call(&c, "app.update", json!({"ref": r, "assignee": ""})).await;
    assert!(it["meta"].get("assignee").is_none());
    // 담당이 비면 내 것으로 본다
    let people = call(&c, "app.people", json!({})).await;
    assert_eq!(people["people"][0]["open"][0]["ref"], r);
    // 같은 값으로 다시 고르면 활동 기록에 남지 않는다
    call(&c, "app.update", json!({"ref": r, "assignee": ""})).await;

    let d = call(&c, "app.item", json!({"ref": r})).await;
    let details: Vec<Value> = d["activity"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .filter(|e| e["action"] == "update")
        .map(|e| e["detail"].clone())
        .collect();
    assert_eq!(
        details,
        vec![
            json!({"fields": ["project", "due", "assignee"], "changes": {
                "assignee": {"from": "mina", "to": "alex"},
                "due": {"from": "2026-12-18", "to": null},
                "project": {"from": "web", "to": null},
            }}),
            json!({"fields": ["assignee"], "changes": {"assignee": {"from": "alex", "to": null}}}),
        ]
    );
}

/// 대화 글로 찾은 방도 목록과 같은 이름이다: 할 일 방은 할 일의 제목, 자유 대화는 처음 보낸 글.
#[tokio::test]
async fn chat_hits_are_named_after_the_task() {
    let (t, pool) = db_ctx().await;
    let task = call(&t.ctx, "app.capture", json!({"title": "정산 자동화"})).await;
    let id = task["id"].as_str().unwrap().to_string();
    pool.write(move |tx| {
        for (session, task, title) in [("S1", Some(&id), "어디까지"), ("S2", None, "물어볼 것")]
        {
            exec(
                tx,
                "INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, title, started_at, last_at) VALUES (?1, 'app', ?1, ?2, '2026-12-16', ?3, ?4, ?4)",
                params![session, task, title, Ms::now()],
            )?;
            exec(
                tx,
                "INSERT INTO chat_messages (session_id, seq, role, text, meta, at) VALUES (?1, 1, 'user', '마감 시각을 확인해 줘', '{}', ?2)",
                params![session, Ms::now()],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let found = call(
        &t.ctx,
        "app.search",
        json!({"q": "마감 시각", "sections": ["chats"]}),
    )
    .await;
    let mut titles: Vec<_> = found["sections"]["chats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["title"].as_str().unwrap())
        .collect();
    titles.sort();
    assert_eq!(titles, ["물어볼 것", "정산 자동화"]);
}

/// 할 일 · 메모 · Run · 대화는 고른 workspace 의 것만, 비우면 모두. 색인을 쓸 때도 같다.
#[tokio::test]
async fn search_keeps_to_the_workspace() {
    let t = TestCtx::sqlite("workspaces: [{name: acme}, {name: home}]").await;
    let c = t.ctx.clone();
    for (ws, title) in [("acme", "정산 보고서"), ("home", "집 정산")] {
        call(&c, "app.capture", json!({"title": title, "workspace": ws})).await;
    }
    c.app_sqlite()
        .unwrap()
        .write(|tx| {
            exec(
                tx,
                "INSERT INTO runs (id, task_id, state, summary, started_at, updated_at)
                 SELECT 'R-' || workspace, id, 'done', '정산 쿼리', 0, 0 FROM items",
                [],
            )?;
            exec(
                tx,
                "INSERT INTO chat_sessions (id, kind, claude_session_id, title, workspace, task_id, date, started_at, last_at)
                 SELECT 'S-' || workspace, 'app', 'c-' || workspace, '방', NULL, id, '2026-12-15', 0, 0 FROM items
                 UNION ALL SELECT 'S-free', 'app', 'c-free', '자유', NULL, NULL, '2026-12-15', 0, 0",
                [],
            )?;
            exec(
                tx,
                "INSERT INTO chat_messages (session_id, seq, role, text, at) SELECT id, 1, 'user', '정산 이야기', 0 FROM chat_sessions",
                [],
            )
        })
        .await
        .unwrap();
    let found = async |args: Value| {
        let v = call(&c, "app.search", args).await["sections"].clone();
        let n = |k: &str| v[k].as_array().unwrap().len();
        (n("tasks"), n("runs"), n("chats"))
    };
    let both = async || {
        assert_eq!(found(json!({"q": "정산"})).await, (2, 2, 3));
        // 할 일도 workspace 도 없는 대화는 기본(첫) workspace 의 것이다
        assert_eq!(
            found(json!({"q": "정산", "workspace": "acme"})).await,
            (1, 1, 2)
        );
        assert_eq!(
            found(json!({"q": "정산", "workspace": "home"})).await,
            (1, 1, 1)
        );
    };
    both().await;
    let job = tting_task_manager_index::open(&c, None).await.unwrap();
    job.rebuild().await.unwrap();
    both().await;
}

#[tokio::test]
async fn the_panes_of_a_task_room_are_kept_until_they_go_back_to_the_first_shape() {
    let (t, _db) = db_ctx().await;
    let c = t.ctx.clone();
    let task = call(&c, "app.capture", json!({"title": "행사 준비"})).await;
    let r = task["ref"].clone();
    let read = || call(&c, "app.layout", json!({"ref": r}));
    assert!(read().await["layout"].is_null());
    let two = json!({"split": "row", "sizes": [0.5, 0.5], "panes": [{"open": "list"}, {"open": "run:R1"}]});
    call(&c, "app.set_layout", json!({"ref": r, "layout": two})).await;
    assert_eq!(read().await["layout"], two);
    call(&c, "app.set_layout", json!({"ref": r, "layout": null})).await;
    assert!(read().await["layout"].is_null());

    let rpc = tting_task_manager_app::rpc(c.clone());
    for (r, layout) in [("#T404", two), (r.as_str().unwrap(), json!("wide"))] {
        let args = json!({"ref": r, "layout": layout});
        assert!(rpc.call("app.set_layout", args).await.is_err());
    }
}
