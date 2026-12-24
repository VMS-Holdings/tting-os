//! 보강 단계 vs 가짜 모델 러너. memory.sqlite 를 임시 폴더에 새로 만들어 돈다.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_db::{Store, db_err};
use tting_task_manager_enrich::{EnrichEnv, run_stage};
use tting_task_manager_mcp::ToolCaller;
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_skills::Skills;
use tting_task_manager_store::items::{self, NewItem};
use tting_task_manager_testkit::{copy_dir, repo_root};

/// 스키마 키로 단계를 알아보고 정해진 답을 낸다.
#[derive(Default)]
struct FakeModel {
    calls: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl JsonModel for FakeModel {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        assert!(!c.system.trim().is_empty());
        let sch = c.schema.to_string();
        let inp: Value = serde_json::from_str(c.input).unwrap();
        self.calls
            .lock()
            .unwrap()
            .push((c.model.to_string(), sch.clone()));
        let items = inp["items"].as_array().cloned().unwrap_or_default();
        let each = |f: &dyn Fn(&Value) -> Value| json!({"items": items.iter().map(|it| { let mut r = f(it); r["i"] = it["i"].clone(); r }).collect::<Vec<_>>()});
        let out = if sch.contains("ask_title") {
            each(&|it| {
                let ask = it["body"].as_str().unwrap_or("").contains("부탁");
                json!({"quote": "리뷰 부탁", "reasoning": "요청", "summary": format!("요약: {}", it["title"].as_str().unwrap_or("")), "is_ask": ask, "ask_title": "PR 리뷰하기", "assignee": if ask { json!("me") } else { Value::Null }, "due": null})
            })
        } else if sch.contains("decisions") {
            each(
                &|_| json!({"quote": "배포는 목요일", "reasoning": "주간", "summary": "회의 요지", "decisions": ["배포는 목요일"], "action_items": [{"owner": "me", "text": "배포", "due": null}]}),
            )
        } else if sch.contains("facts") {
            assert!(inp["context"]["topics"].is_array() && inp["context"]["projects"].is_array());
            each(&|it| {
                // 이미 있는 지식 가운데 주장만 보여 준다. 모델은 그 키를 그대로 쓴다
                assert_eq!(it["known"].as_array().unwrap().len(), 1, "{it}");
                let known = &it["known"][0];
                // 인용은 그 원문에서 딴다
                let quote: String = [&it["body"], &it["title"]]
                    .iter()
                    .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
                    .unwrap_or_default()
                    .chars()
                    .take(8)
                    .collect();
                json!({"facts": [{"quote": quote, "reasoning": "팀 결정", "kind": "decision", "title": "배포 요일", "text": "배포는 목요일에 한다",
                    "subject": null, "fact_key": known["fact_key"], "value": "thursday", "topic": known["topic"], "same_as": known["urn_id"],
                    "relations": [{"rel": "decided_by", "to": "bob"}],
                    "entities": [{"id": it["entities"][0]["id"], "name": "배포 로봇"}, {"type": "guide", "name": "배포 런북", "what": "배포 절차 문서"}, {"type": "weather", "name": "비"}]}]})
            })
        } else if sch.contains("answered") {
            each(
                &|it| json!({"quote": "승인", "reasoning": "답함", "answered": it["replies"].to_string().contains("승인")}),
            )
        } else if sch.contains("\"lines\"") {
            json!({"lines": [{"quote": "q", "reasoning": "r", "text": "하루 한 줄", "refs": [0]}]})
        } else if sch.contains("claims") {
            json!({"quote": "q", "reasoning": "r", "summary": "주제 요약", "claims": [{"quote": "배포", "text": "배포는 목요일", "ref": 0}, {"quote": "x", "text": "지어낸 주장", "ref": 0}]})
        } else if sch.contains("grounded") {
            each(
                &|it| json!({"quote": "", "reasoning": "r", "grounded": !it["claim"].as_str().unwrap_or("").contains("지어낸")}),
            )
        } else if sch.contains("is_ask") {
            each(
                &|_| json!({"quote": "q", "reasoning": "r", "is_ask": true, "title": "늦은 요청 처리하기", "due": null}),
            )
        } else {
            panic!("모르는 스키마 {sch}");
        };
        Ok(ModelOutput {
            value: out,
            cost_usd: 0.01,
            engine: Engine::Claude,
        })
    }
}

#[derive(Default)]
struct FakeApp {
    down: bool,
    sent: Mutex<Vec<Value>>,
}

#[async_trait]
impl ToolCaller for FakeApp {
    async fn call_tool(&self, name: &str, args: Value) -> AppResult<Value> {
        if self.down {
            return Err(AppError::unavailable("connection refused"));
        }
        if name == "search_knowledge" {
            assert_eq!(
                args["quiet"], true,
                "앱이 스스로 찾는 것은 검색 기록에 남기지 않는다"
            );
            assert_eq!(args["entities"], true, "엔티티 사전도 함께 받는다");
            return Ok(json!({"items": [
                {"key": "work/knowledge:deploy/rule-friday.md", "urn_id": "unv:rule:0123456789ab", "type": "rule", "title": "배포 요일",
                 "snippet": "금요일에는 배포하지 않는다", "bucket": "knowledge", "truth": "confirmed", "fact_key": "ops:deploy.day", "topic": "deploy"},
                {"key": "work/episodic:run/r1.md", "type": "episode", "title": "Run", "bucket": "episode", "truth": "confirmed"},
            ], "entities": [{"type": "system", "name": "Deploy bot", "aliases": ["배포 봇"]}]}));
        }
        assert_eq!(name, "remember");
        self.sent.lock().unwrap().push(args);
        Ok(json!({"id": "k1", "status": "candidate"}))
    }
}

fn env_for(store: &Store, ws: &Path, model: Arc<FakeModel>, app: Arc<FakeApp>) -> EnrichEnv {
    let cfg: Config = serde_yaml::from_str(
        "people:\n  - {handle: me, me: true, slack: UME}\n  - {handle: bob, slack: UBOB}\nvaults:\n  work: {default: true}\naccounts:\n  work_slack: {source: slack, vault: work, channels: [C1]}\nbatches:\n  enrich: {items: 2, chars: 60000}\n",
    )
    .unwrap();
    EnrichEnv {
        store: store.clone(),
        config: cfg,
        paths: Paths {
            home: ws.to_path_buf(),
            apps_home: repo_root(),
        },
        skills: Skills::load(&repo_root().join("skills"), &ws.join("none")),
        model,
        lang: "ko".into(),
        app,
    }
}

async fn message(
    store: &Store,
    sid: &str,
    text: &str,
    author: &str,
    thread: &str,
    at: chrono::DateTime<Utc>,
) -> items::Item {
    let it = items::upsert_item(
        store,
        NewItem {
            kind: "message".into(),
            title: Some(text.chars().take(20).collect()),
            body: Some(text.into()),
            source: "slack".into(),
            source_id: sid.into(),
            account: Some("work_slack".into()),
            url: Some(format!("https://slack.com/archives/C1/p{sid}")),
            meta: json!({"thread_key": thread, "channel_id": "C1", "channel_name": "dev"}),
            created_at: Some(at),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    let p = items::person_by_handle(store, author)
        .await
        .unwrap()
        .unwrap();
    items::add_link(store, &it.id, &p, "from", "collect", None)
        .await
        .unwrap();
    it
}

async fn n(store: &Store, sql: &str) -> i64 {
    let sql = sql.to_string();
    store
        .read(move |c| c.query_row(&sql, [], |r| r.get(0)).map_err(db_err))
        .await
        .unwrap()
}

#[tokio::test]
async fn stages_end_to_end_with_fake_model() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let store = db.store.clone();
    let ws = tempfile::tempdir().unwrap();
    let model = Arc::new(FakeModel::default());
    let app = Arc::new(FakeApp::default());
    let env = env_for(&store, ws.path(), model.clone(), app.clone());
    items::seed_roster(&store, &env.config.people)
        .await
        .unwrap();
    let me = items::person_by_handle(&store, "me")
        .await
        .unwrap()
        .unwrap();
    // 하루 요약은 오늘(앱 시간대) 것만 보므로 자정 직후에도 오늘 안에 둔다.
    let today =
        tting_task_manager_base::time::day_range(tting_task_manager_base::time::today_kst()).0;
    let t0 = (Utc::now() - Duration::hours(2)).max(today);
    let ask_msg = message(
        &store,
        "1",
        "<@UME> PR 리뷰 부탁해요",
        "bob",
        "slack:C1:1",
        t0,
    )
    .await;
    message(&store, "2", "점심 메뉴 공유", "bob", "slack:C1:2", t0).await;
    message(
        &store,
        "3",
        "같은 스레드에서 다시 부탁해요",
        "bob",
        "slack:C1:1",
        t0 + Duration::minutes(1),
    )
    .await;

    // E1/E2: 배치 한도 2 → 두 번 호출, 같은 스레드 요청은 하나
    let r = run_stage(&env, "summary").await.unwrap();
    assert_eq!(r.status, "ok");
    assert_eq!(r.calls, 2);
    assert_eq!(r.counts["summarized"], 3);
    assert_eq!(r.counts["asks"], 1);
    let asks = items::open_asks(&store, Some(&me), 10).await.unwrap();
    assert_eq!(asks.len(), 1);
    assert_eq!(
        items::get_item(&store, &ask_msg.id).await.unwrap().meta["summary"],
        "요약: <@UME> PR 리뷰 부탁해요"
    );
    assert_eq!(
        run_stage(&env, "summary").await.unwrap().calls,
        0,
        "다시 돌려도 대기 없음"
    );

    // 늦게 붙은 멘션
    items::merge_meta(&store, &ask_msg.id, &json!({"late_addressed": me}))
        .await
        .unwrap();
    let r = run_stage(&env, "late").await.unwrap();
    assert_eq!(r.counts["rechecked"], 1);
    assert!(
        items::with_meta_key(&store, "late_addressed", 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        items::open_asks(&store, Some(&me), 10).await.unwrap().len(),
        1,
        "스레드당 하나 유지"
    );

    // 스레드 재판정: 받은 사람이 답하면 자동 닫기
    message(
        &store,
        "4",
        "확인했어요, 승인!",
        "me",
        "slack:C1:1",
        Utc::now() + Duration::seconds(1),
    )
    .await;
    let r = run_stage(&env, "threads").await.unwrap();
    assert_eq!(r.counts["auto_closed"], 1);
    let closed = items::get_item(&store, &asks[0].id).await.unwrap();
    assert_eq!(closed.status.as_deref(), Some("done"));
    assert_eq!(closed.meta["auto_closed"], true);

    // E3 회의록
    items::upsert_item(
        &store,
        NewItem {
            kind: "doc".into(),
            title: Some("주간 회의".into()),
            body: Some("배포는 목요일".into()),
            source: "notion".into(),
            source_id: "meet1".into(),
            meta: json!({"meeting": true}),
            created_at: Some(Utc::now()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let r = run_stage(&env, "digest").await.unwrap();
    assert_eq!(r.counts["digests"], 1);
    assert_eq!(
        items::find_by_source(&store, "notion", "meet1")
            .await
            .unwrap()
            .unwrap()
            .meta["digest"]["decisions"][0],
        "배포는 목요일"
    );

    // E4: 앱 서버 꺼짐 → 건너뜀(표시 안 함)
    let down = env_for(
        &store,
        ws.path(),
        model.clone(),
        Arc::new(FakeApp {
            down: true,
            ..Default::default()
        }),
    );
    let r = run_stage(&down, "knowledge").await.unwrap();
    assert!(r.note.as_deref().unwrap().contains("앱 서버 없음"));
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM items WHERE json_type(meta, '$.e4_at') IS NOT NULL"
        )
        .await,
        0
    );
    // 켜짐 → remember 로만 전달
    let r = run_stage(&env, "knowledge").await.unwrap();
    assert!(r.counts["remembered"] >= 3);
    let sent = app.sent.lock().unwrap().clone();
    assert_eq!(sent[0]["origin"], "enrich");
    assert_eq!(sent[0]["kind"], "decision");
    assert_eq!(sent[0]["text"], "배포 요일\n배포는 목요일에 한다");
    assert_eq!(sent[0]["fact_key"], "ops:deploy.day");
    assert_eq!(sent[0]["value"], "thursday");
    assert_eq!(sent[0]["topic"], "deploy");
    assert_eq!(sent[0]["same_as"], "unv:rule:0123456789ab");
    assert_eq!(
        sent[0]["relations"],
        json!([
            {"rel": "decided_by", "to": "bob"},
            {"rel": "mentions", "to": "system:배포 로봇", "what": null, "picked": "Deploy bot"},
            {"rel": "mentions", "to": "guide:배포 런북", "what": "배포 절차 문서", "picked": null},
        ]),
        "사전에서 고른 엔티티를 원문이 다른 이름으로 적었으면 그 이름과 고른 이름을 함께 넘긴다"
    );
    assert!(
        sent[0]["source_ref"]
            .as_str()
            .unwrap()
            .starts_with("memory:")
    );
    assert!(sent.iter().filter(|s| s["vault"] == "work").count() >= 3);

    // E5/E6 하루 · 채널 요약 → vault
    let r = run_stage(&env, "day").await.unwrap();
    assert_eq!(r.status, "ok", "{:?}", r.note);
    let day = tting_task_manager_base::time::today_kst().to_string();
    let dir = ws.path().join("vault/work/episodic/day").join(&day);
    let digest = std::fs::read_to_string(dir.join("digest.md")).unwrap();
    assert!(digest.contains("하루 한 줄") && digest.contains("[↗](https://"));
    assert!(dir.join("channel-dev.md").exists());
    let again = run_stage(&env, "day").await.unwrap();
    assert_eq!(again.calls, 0, "바뀐 것 없으면 다시 안 부른다");

    // E8 주제 + 근거 검증 (judge)
    let topic = items::ensure_topic(&store, "deploy", "배포").await.unwrap();
    items::add_link(&store, &ask_msg.id, &topic.id, "part_of", "agent", None)
        .await
        .unwrap();
    let r = run_stage(&env, "topics").await.unwrap();
    assert_eq!(r.counts["claims"], 2);
    assert_eq!(r.counts["grounded"], 1);
    let t = items::get_item(&store, &topic.id).await.unwrap();
    assert_eq!(t.meta["claims"].as_array().unwrap().len(), 1);
    assert!(
        model
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|(m, s)| s.contains("grounded") && m == &env.config.models.judge)
    );

    // enrich_runs 에 비용 기록
    assert!(
        n(
            &store,
            "SELECT count(*) FROM enrich_runs WHERE cost_usd > 0"
        )
        .await
            >= 6
    );
    assert!(run_stage(&env, "nope").await.is_err());
}

/// 실제 모델 한 번 (`TTING_TASK_MANAGER_LIVE_MODEL=1`): haiku 로 작은 E1 배치.
#[tokio::test]
async fn live_haiku_e1_once() {
    if std::env::var("TTING_TASK_MANAGER_LIVE_MODEL")
        .ok()
        .as_deref()
        != Some("1")
    {
        return;
    }
    let skills = Skills::load(&repo_root().join("skills"), Path::new("/nonexistent"));
    let system = skills
        .require_section("enrich/summary-ask", "system")
        .unwrap()
        .to_string();
    let input = json!({"context": {"me": "me", "people": [{"handle": "me"}, {"handle": "bob"}]}, "items": [
        {"i": 0, "kind": "message", "source": "slack", "title": "리뷰", "body": "<@me> 내일까지 PR #7 리뷰 부탁드려요", "author": "bob"},
        {"i": 1, "kind": "message", "source": "slack", "title": "점심", "body": "오늘 점심 김치찌개 어때요?", "author": "bob"}
    ]}).to_string();
    let out = tting_task_manager_model::run_json(ModelCall {
        model: "claude-haiku-5-5",
        system: &system,
        input: &input,
        schema: &tting_task_manager_enrich::schema::SUMMARY,
        timeout: std::time::Duration::from_secs(180),
        language: "ko",
    })
    .await
    .unwrap();
    let (v, cost) = (out.value, out.cost_usd);
    eprintln!("live E1: cost={cost} {v}");
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let ask = items.iter().find(|x| x["i"] == 0).unwrap();
    assert_eq!(ask["is_ask"], true);
}

/// 사람 · 작업 · 회의 · 주제 문서가 OKF 규격으로 써지고, 원문마다 의미 1줄이 붙는다.
#[tokio::test]
async fn layers_write_okf_valid_vault_files() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let store = db.store.clone();
    let ws = tempfile::tempdir().unwrap();
    let model = Arc::new(FakeModel::default());
    let env = env_for(
        &store,
        ws.path(),
        model.clone(),
        Arc::new(FakeApp::default()),
    );
    items::seed_roster(&store, &env.config.people)
        .await
        .unwrap();
    let me = items::person_by_handle(&store, "me")
        .await
        .unwrap()
        .unwrap();
    let t0 = Utc::now() - Duration::days(2);
    // 원문 + 프로젝트 → 의미 1줄
    message(&store, "10", "배포\n일정\n공유", "bob", "slack:C1:10", t0).await;
    let project = items::upsert_item(
        &store,
        NewItem {
            kind: "project".into(),
            title: Some("광고 캐시".into()),
            source: "linear".into(),
            source_id: "proj-1".into(),
            created_at: Some(t0),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    // 나에게 맡겨진 이슈
    let issue = items::upsert_item(
        &store,
        NewItem {
            kind: "issue".into(),
            title: Some("ADSDATA-830 캐시 TTL 조정".into()),
            body: Some("TTL 을 줄인다".into()),
            source: "linear".into(),
            source_id: "ADSDATA-830".into(),
            account: Some("work_slack".into()),
            url: Some("https://linear.app/x/issue/ADSDATA-830".into()),
            status: Some("in_progress".into()),
            meta: json!({"summary": "캐시 TTL 을 줄이는 작업", "repo": "ads-genisys"}),
            created_at: Some(t0),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .item;
    items::add_link(&store, &issue.id, &me, "assigned_to", "collect", None)
        .await
        .unwrap();
    // 회의록 요지
    items::upsert_item(
        &store,
        NewItem {
            kind: "doc".into(),
            title: Some("주간 회의".into()),
            body: Some("배포는 목요일".into()),
            source: "notion".into(),
            source_id: "meet9".into(),
            url: Some("https://notion.so/meet9".into()),
            meta: json!({"meeting": true, "summary": "주간 회의", "digest": {"summary": "배포 일정 확정", "decisions": ["배포는 목요일"], "action_items": [{"owner": "me", "text": "배포 공지", "due": null}]}}),
            created_at: Some(t0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    // 근거 검증된 주제 요약
    let topic = items::ensure_topic(&store, "deploy", "배포").await.unwrap();
    items::merge_meta(
        &store,
        &topic.id,
        &json!({"summary": "배포는 목요일에 한다", "claims": [{"text": "배포는 목요일", "quote": "목요일", "url": "https://slack.com/archives/C1/p10"}], "grounded_at": "2026-12-10T10:00:00+09:00"}),
    )
    .await
    .unwrap();

    let r = run_stage(&env, "summary").await.unwrap();
    assert_eq!(r.status, "ok", "{:?}", r.note);
    let p = items::get_item(&store, &project.id).await.unwrap();
    assert!(p.meta["summary"].as_str().is_some(), "프로젝트도 의미 1줄");
    let kinds = tting_task_manager_enrich::stages::MEANING_KINDS
        .iter()
        .map(|k| format!("'{k}'"))
        .collect::<Vec<_>>()
        .join(",");
    let no_meaning = n(
        &store,
        &format!(
            "SELECT count(*) FROM items WHERE kind IN ({kinds}) AND (json_type(meta, '$.summary') IS NULL OR meta ->> 'summary' LIKE '%' || char(10) || '%')"
        ),
    )
    .await;
    assert_eq!(no_meaning, 0, "모든 원문에 한 줄 의미");

    let r = run_stage(&env, "layers").await.unwrap();
    assert_eq!(r.status, "ok", "{:?}", r.note);
    eprintln!("layers: {:?}", r.counts);
    let v = ws.path().join("vault/work");
    assert!(v.join("user/me/profile.md").exists());
    assert!(v.join("user/bob/profile.md").exists());
    let work = std::fs::read_to_string(v.join("user/me/work.md")).unwrap();
    assert!(work.contains("../../episodic/task/me/ADSDATA-830.md"));
    let task = std::fs::read_to_string(v.join("episodic/task/me/ADSDATA-830.md")).unwrap();
    assert!(task.contains("type: issue") && task.contains("state: in_progress"));
    let meetings: Vec<_> = std::fs::read_dir(v.join("episodic/meeting"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(meetings.len(), 1);
    let mt = std::fs::read_to_string(meetings[0].path()).unwrap();
    assert!(mt.contains("배포는 목요일") && mt.contains("배포 공지 (@me)"));
    let summary = std::fs::read_to_string(v.join("knowledge/deploy/summary.md")).unwrap();
    assert!(
        summary.contains("type: analysis")
            && summary.contains("[↗](https://slack.com/archives/C1/p10)")
    );
    let idx: Value =
        serde_json::from_str(&std::fs::read_to_string(v.join("index.json")).unwrap()).unwrap();
    assert_eq!(idx["topics"]["deploy"], "배포");

    // 번들(user · knowledge) 은 OKF 검사 통과
    let rep = tting_task_manager_vault::okf::check_vault(
        &v,
        "work",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(rep.ok, "{:#?}", rep.errors);
    // episodic 문서도 번들로 선언하면 OKF 개념 파일 규격을 지킨다
    let tmp = tempfile::tempdir().unwrap();
    let ev = tmp.path().join("ev");
    std::fs::create_dir_all(ev.join("episodic")).unwrap();
    copy_dir(&v.join("episodic"), &ev.join("episodic"));
    std::fs::write(
        ev.join("index.json"),
        r#"{"name":"ev","categories":[{"id":"episodic","path":"episodic","title":"일화","bundle":"episodic"}]}"#,
    )
    .unwrap();
    tting_task_manager_vault::okf::write_indexes(&ev, "episodic").unwrap();
    let rep = tting_task_manager_vault::okf::check_vault(
        &ev,
        "ev",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(rep.ok, "{:#?}", rep.errors);
    // kg 내보내기에 episodic 생성 문서가 들어간다
    let ex =
        tting_task_manager_vault::export_vaults(&ws.path().join("vault"), &["work".to_string()]);
    assert!(
        ex.nodes
            .iter()
            .any(|n| n.key == "work/episodic:task/me/ADSDATA-830.md"
                && n.typ.as_deref() == Some("issue"))
    );

    // 멱등: 바뀐 것 없으면 다시 쓰지 않는다
    let again = run_stage(&env, "layers").await.unwrap();
    assert!(again.counts.is_empty(), "{:?}", again.counts);
}

#[tokio::test]
async fn issues_the_user_skips_give_no_knowledge() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let store = db.store.clone();
    let ws = tempfile::tempdir().unwrap();
    let model = Arc::new(FakeModel::default());
    let app = Arc::new(FakeApp::default());
    let mut env = env_for(&store, ws.path(), model, app.clone());
    env.config.knowledge.skip_issues = vec![" ".into(), "Atlas".into()];
    let save = |kind: &str, id: &str, title: &str, meta: Value| {
        items::upsert_item(
            &store,
            NewItem {
                kind: kind.into(),
                title: Some(title.into()),
                body: Some("배포는 목요일".into()),
                source: "linear".into(),
                source_id: id.into(),
                url: Some(format!("https://example.com/{id}")),
                meta,
                ..Default::default()
            },
        )
    };
    let seen = || json!({"summary": "요약"});
    save("issue", "title", "atlas 창을 고친다", seen())
        .await
        .unwrap();
    save(
        "issue",
        "repo",
        "창을 고친다",
        json!({"summary": "요약", "repo": "acme/atlas-app"}),
    )
    .await
    .unwrap();
    let linked = save("issue", "project", "창을 고친다", seen())
        .await
        .unwrap();
    let project = save("project", "p1", "Atlas 출시", json!({}))
        .await
        .unwrap();
    items::add_link(
        &store,
        &linked.item.id,
        &project.item.id,
        "part_of",
        "collect",
        None,
    )
    .await
    .unwrap();
    save("issue", "other", "알림을 보낸다", seen())
        .await
        .unwrap();
    save("doc", "meeting", "Atlas 회의록", seen())
        .await
        .unwrap();

    let r = run_stage(&env, "knowledge").await.unwrap();
    assert_eq!((r.counts["skipped"], r.counts["checked"]), (3, 2));
    let mut from: Vec<String> = app
        .sent
        .lock()
        .unwrap()
        .iter()
        .map(|s| s["source_url"].as_str().unwrap().to_string())
        .collect();
    from.sort();
    assert_eq!(
        from,
        ["https://example.com/meeting", "https://example.com/other"]
    );
    let again = run_stage(&env, "knowledge").await.unwrap();
    assert_eq!((again.calls, again.counts.get("skipped")), (0, None));
}

/// 원문 언어(영어)로 답하는 모델. 옮겨 쓰라는 청에는 `retold` 로 답한다.
struct English {
    retold: &'static str,
    retells: Mutex<usize>,
}

#[async_trait]
impl JsonModel for English {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        let value = if c.schema.to_string().contains("\"texts\"") {
            *self.retells.lock().unwrap() += 1;
            assert!(c.system.contains("into Korean") && c.input.contains("\"write_in\":\"Korean"));
            let asked: Value = serde_json::from_str(c.input).unwrap();
            let n = asked["texts"].as_array().unwrap().len();
            json!({"texts": (0..n).map(|i| json!({"i": i, "text": self.retold})).collect::<Vec<_>>()})
        } else {
            json!({"items": [{"i": 0, "facts": [
                {"quote": "Deploys go out on Thursday", "reasoning": "team decision", "kind": "decision",
                 "title": "Deploy day", "text": "Deploys go out on Thursday.", "subject": null, "relations": []},
                {"quote": "#ads-report", "reasoning": "name", "kind": "fact", "title": "Slack #ads-report", "text": "ctrl-double-press", "subject": null, "relations": []},
            ]}]})
        };
        Ok(ModelOutput {
            value,
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

#[tokio::test]
async fn a_fact_quoting_what_the_source_does_not_say_is_not_remembered() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let ws = tempfile::tempdir().unwrap();
    let app = Arc::new(FakeApp::default());
    let mut env = env_for(
        &db.store,
        ws.path(),
        Arc::new(FakeModel::default()),
        app.clone(),
    );
    // 이 모델은 둘째 사실에 `#ads-report` 를 인용하는데, 원문에는 그 말이 없다
    env.model = Arc::new(English {
        retold: "배포는 목요일에 나간다.",
        retells: Mutex::new(0),
    });
    items::upsert_item(
        &db.store,
        NewItem {
            kind: "message".into(),
            title: Some("deploys".into()),
            body: Some("Deploys go out on Thursday".into()),
            source: "slack".into(),
            source_id: "m-en".into(),
            meta: json!({"summary": "deploy day"}),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let r = run_stage(&env, "knowledge").await.unwrap();
    assert_eq!((r.counts["remembered"], r.counts["unquoted"]), (1, 1));
    let sent = app.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["quote"], "Deploys go out on Thursday");
}

#[tokio::test]
async fn text_in_the_source_language_is_asked_for_once_more() {
    for (retold, want) in [
        ("배포는 목요일에 나간다.", "배포는 목요일에 나간다."),
        ("Still English after all.", "Still English after all."),
    ] {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
        let ws = tempfile::tempdir().unwrap();
        let app = Arc::new(FakeApp::default());
        let model = Arc::new(English {
            retold,
            retells: Mutex::new(0),
        });
        let mut env = env_for(
            &db.store,
            ws.path(),
            Arc::new(FakeModel::default()),
            app.clone(),
        );
        env.model = model.clone();
        items::upsert_item(
            &db.store,
            NewItem {
                kind: "message".into(),
                title: Some("deploys".into()),
                body: Some("Deploys go out on Thursday, as posted in #ads-report".into()),
                source: "slack".into(),
                source_id: "m-en".into(),
                meta: json!({"summary": "deploy day"}),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let r = run_stage(&env, "knowledge").await.unwrap();
        assert_eq!(r.counts["remembered"], 2);
        let sent = app.sent.lock().unwrap().clone();
        assert_eq!(
            sent[0]["text"], want,
            "옮겨 쓴 답을 쓰고, 그래도 아니면 그대로 넘긴다"
        );
        assert_eq!(
            sent[1]["text"], "Slack #ads-report\nctrl-double-press",
            "이름 · 코드뿐인 글은 청하지 않는다"
        );
        assert_eq!(*model.retells.lock().unwrap(), 1, "한 번만 다시 청한다");
    }
}
