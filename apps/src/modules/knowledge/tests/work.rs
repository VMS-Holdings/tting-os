//! e2e: 끝난 Run · 끝낸 할 일에서 지식이 만들어지고, 같은 대상이면 근거만 붙거나 새 진술이 앞의 것을 대체한다.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_knowledge::memory::{self, Judge, RememberArgs};
use tting_task_manager_knowledge::{
    daily_layers, extract_work, node, of_run, pending, remember, run_kg_sync, save_ready_with,
};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_runtime::Ctx;

use common::{app_exec, app_i64, app_text, graph_i64, idx};

const CONFIG: &str = r#"
people:
  - handle: alex
    name: Alex Morgan
    me: true
  - handle: dana
    name: Dana Kim
vaults:
  work:
    title: window
    default: true
workspaces:
  - name: acme
    projects:
      - name: ads-billing
"#;

/// 스키마를 보고 답하는 가짜 모델: 추출 · 업무 가르기 · 같은 말인지 가리기.
struct Fake {
    extract: fn(&Value) -> Value,
    rewrite: fn(&Value) -> Value,
}

#[async_trait]
impl JsonModel for Fake {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        let input: Value = serde_json::from_str(c.input).unwrap();
        let schema = c.schema.to_string();
        let value = if schema.contains("\"texts\"") {
            // 앱 언어로 옮겨 쓰라는 청
            assert!(c.system.contains("into Korean"), "{}", c.system);
            let n = input["texts"].as_array().unwrap().len();
            json!({"texts": (0..n).map(|i| json!({"i": i, "text": format!("옮겨 쓴 글 {i}")})).collect::<Vec<_>>()})
        } else if schema.contains("statements") {
            (self.extract)(&input)
        } else if schema.contains("relevance") {
            let n = input["items"].as_array().unwrap().len();
            json!({"items": (0..n).map(|i| json!({"i": i, "relevance": "work"})).collect::<Vec<_>>()})
        } else {
            (self.rewrite)(&input)
        };
        Ok(ModelOutput {
            value,
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn judge(extract: fn(&Value) -> Value, rewrite: fn(&Value) -> Value) -> Judge {
    Judge {
        runner: Arc::new(Fake { extract, rewrite }),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    }
}

fn nothing(_: &Value) -> Value {
    json!({"statements": []})
}

fn same(_: &Value) -> Value {
    json!({"reasoning": "같은 말", "effect": "same", "now": "", "what": ""})
}

/// Run 의 결과에서: 새 지식 하나(보고 형식) + 이미 있는 지식(청구 마감)을 고치는 것 하나.
fn from_run(input: &Value) -> Value {
    let src = &input["source"];
    if src["kind"] == "task" {
        return from_task(input);
    }
    assert_eq!(src["kind"], "run");
    assert!(src["result"].as_str().unwrap().contains("#ads-report"));
    assert_eq!(input["context"]["projects"], json!(["ads-billing"]));
    let known = input["context"]["known"].as_array().unwrap();
    let close = known
        .iter()
        .find(|k| k["fact_key"] == "ads-billing:daily-close.day")
        .unwrap_or_else(|| panic!("비슷한 확정 지식을 보여 준다: {known:?}"));
    json!({"statements": [
        {"quote": "매일 09:00 에 #ads-report 로 올린다", "reasoning": "보고 형식을 정했다", "type": "decision",
         "title": "Slack 보고 메시지 형식", "body": "매일 09:00 에 어제 집계를 #ads-report 에 올린다.",
         "fact_key": "ads-billing:slack-report.format", "value": "daily-0900", "topic": "TNG-5644",
         "relations": [{"rel": "decided_by", "to": "alex"}, {"rel": "requested_by", "to": "Dana Kim"}]},
        {"quote": "마감을 D+2 로 옮겼다", "reasoning": "마감 날짜가 바뀌었다", "type": "fact",
         "title": "청구 마감", "body": "마감은 D+2 다.", "fact_key": close["fact_key"], "value": "D+2",
         "same_as": close["urn_id"], "topic": "ads-billing"},
    ]})
}

/// 할 일을 끝낼 때: Run 에서 이미 나온 것(같은 키)과 새 것 하나.
fn from_task(input: &Value) -> Value {
    let src = &input["source"];
    assert_eq!(
        src["description"],
        "집계를 배치로 돌리고 결과를 Slack 에 올린다"
    );
    assert_eq!(src["runs"].as_array().unwrap().len(), 1);
    assert_eq!(src["already_extracted"].as_array().unwrap().len(), 2);
    json!({"statements": [
        {"quote": "결과를 Slack 에 올린다", "reasoning": "r", "type": "decision", "title": "보고 형식",
         "body": "매일 09:00 에 올린다.", "fact_key": "ads-billing:slack-report.format", "value": "daily-0900"},
        {"quote": "집계를 배치로 돌리고", "reasoning": "r", "type": "rule", "title": "집계 배치 재시도",
         "body": "집계 배치는 실패하면 세 번까지 다시 돈다.", "fact_key": "ads-billing:batch.retry", "value": "3"},
    ]})
}

fn overturn(input: &Value) -> Value {
    assert_eq!(input["current"]["now"], "마감은 D+1 이다.");
    assert_eq!(input["evidence"]["text"], "마감은 D+2 다.");
    json!({"reasoning": "마감 날짜를 바꿨다", "effect": "overturns", "now": "마감은 D+2 다.",
        "what": "마감을 D+1 에서 D+2 로", "why": "정정 요청이 D+1 에 몰려서", "title": null})
}

async fn status(ctx: &Ctx, where_sql: &str) -> Vec<String> {
    let sql = format!(
        "SELECT json_group_array(status) FROM (SELECT status FROM knowledge_candidates WHERE {where_sql} ORDER BY created_at, rowid)"
    );
    serde_json::from_str(&app_text(ctx, &sql).await.unwrap()).unwrap()
}

fn file(ctx: &Ctx, rel: &str) -> String {
    std::fs::read_to_string(ctx.paths.vault_root().join(rel)).unwrap()
}

async fn sort(ctx: &Ctx) {
    let app = ctx.app_sqlite().unwrap();
    memory::sort_relevance(
        app,
        &ctx.paths.runtime_dir(),
        &judge(nothing, same),
        "sys",
        20,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_finished_run_and_task_become_knowledge() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let root = ctx.paths.vault_root();
    // 이미 있는 지식: 청구 마감 D+1 (자동 저장된 것)
    let dir = root.join("work/knowledge/ads-billing");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("fact-close.md"),
        "---\ntype: fact\nid: fact-close\nurn_id: unv:fact:c105ec105ec1\ntitle: 청구 마감\nstatus: stable\nfact_key: ads-billing:daily-close.day\nvalue: D+1\ntime:\n  phenomenon_at: 2026-12-08T10:00:00+09:00\nsources:\n- resource: https://linear.app/acme/issue/ADS-412\ngenerated:\n  by: tting-task-manager/0123456789\n  at: 2026-12-08T10:00:00+09:00\nverified:\n  by: process:auto-save\n  at: 2026-12-08T10:00:00+09:00\n---\n\n마감은 D+1 이다.\n",
    )
    .unwrap();
    tting_task_manager_vault::reindex(&root, "work", None).unwrap();
    run_kg_sync(&ctx, false, false).await.unwrap();
    const CLOSE: &str = "work/knowledge:ads-billing/fact-close.md";

    let now = Utc::now().timestamp_millis();
    app_exec(
        &ctx,
        &format!(
            "INSERT INTO items (id, kind, title, body, status, project, source, source_id, workspace, created_at)
               VALUES ('T1', 'task', 'Automate ad billing report', '집계를 배치로 돌리고 결과를 Slack 에 올린다', 'in_progress', 'ads-billing', 'app', 'T1', 'acme', {now});
             INSERT INTO runs (id, task_id, state, note, summary, pr_url, project, pending_result, started_at, updated_at, finished_at)
               VALUES ('R1', 'T1', 'done', 'Slack 보고 형식을 정한다', '매일 09:00 에 #ads-report 로 올린다. 마감을 D+2 로 옮겼다.', 'https://github.com/acme/ads-billing/pull/231', 'ads-billing', 1, {now}, {now}, {now});
             INSERT INTO runs (id, task_id, state, note, summary, pending_result, started_at, updated_at, finished_at)
               VALUES ('R2', 'T1', 'working', '주간 묶음', NULL, 0, {now} + 1, {now}, NULL)"
        ),
    )
    .await;

    // 1) 결과를 낸 Run 에서 후보가 나온다. 받아들이기 전에는 저장하지 않는다
    let j = judge(from_run, overturn);
    assert_eq!(extract_work(&ctx, &j, 5).await.unwrap(), 2);
    assert_eq!(
        extract_work(&ctx, &j, 5).await.unwrap(),
        0,
        "같은 결과는 한 번만 읽는다"
    );
    assert_eq!(
        app_text(
            &ctx,
            "SELECT group_concat(DISTINCT origin || ' ' || origin_ref) FROM knowledge_candidates"
        )
        .await
        .as_deref(),
        Some("run run:R1")
    );
    assert_eq!(
        app_text(&ctx, "SELECT coalesce(topic, '-') FROM knowledge_candidates WHERE title = 'Slack 보고 메시지 형식'")
            .await
            .as_deref(),
        Some("-"),
        "티켓 번호는 주제가 아니다"
    );
    sort(&ctx).await;
    assert_eq!(save_ready_with(&ctx, &j, 20).await.unwrap(), 0);
    let card = of_run(&ctx, "R1").await.unwrap();
    assert_eq!(card["held"], true);
    let items = card["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{card}");
    assert_eq!(
        (
            items[0]["change"].as_str(),
            items[0]["title"].as_str(),
            items[0]["key"].is_null()
        ),
        (Some("new"), Some("Slack 보고 메시지 형식"), true)
    );
    assert_eq!(
        (
            items[1]["change"].as_str(),
            items[1]["title"].as_str(),
            items[1]["text"].as_str()
        ),
        (Some("update"), Some("청구 마감"), Some("마감은 D+2 다."))
    );

    // 2) 받아들이면 저장한다: 새 것은 새 파일, 같은 대상을 바꾸는 것은 새 진술이 앞의 것을 대체한다
    let before = file(&ctx, "work/knowledge/ads-billing/fact-close.md");
    app_exec(&ctx, "UPDATE runs SET pending_result = 0 WHERE id = 'R1'").await;
    assert_eq!(save_ready_with(&ctx, &j, 20).await.unwrap(), 2);
    let card = of_run(&ctx, "R1").await.unwrap();
    assert_eq!(card["held"], false);
    let replaced = file(&ctx, "work/knowledge/ads-billing/fact-close.md");
    assert_eq!(
        replaced,
        before
            .replace("status: stable\n", "status: deprecated\n")
            .replace("---\n\n마감은", "rank: deprecated\n---\n\n마감은"),
        "대체당한 파일은 상태 두 줄 말고는 본문 · 근거가 한 글자도 바뀌지 않는다"
    );
    let head = card["items"][1]["key"].as_str().unwrap().to_string();
    assert!(
        head.starts_with("work/knowledge:ads-billing/fact-") && head != CLOSE,
        "{head}"
    );
    let close = file(&ctx, &head.replacen(':', "/", 1));
    assert!(close.ends_with("---\n\n마감은 D+2 다.\n"), "{close}");
    assert!(
        close.contains("value: D+2") && close.contains("fact_key: ads-billing:daily-close.day")
    );
    assert!(
        close.contains(
            "change:\n  what: 마감을 D+1 에서 D+2 로\n  why: 정정 요청이 D+1 에 몰려서\n"
        ),
        "{close}"
    );
    assert!(
        close.contains("rel: supersedes\n  to: unv:fact:c105ec105ec1"),
        "{close}"
    );
    assert!(close.contains("resource: run:R1") && close.contains("pull/231"));
    let made = card["items"][0]["key"].as_str().unwrap().to_string();
    assert!(
        made.starts_with("work/knowledge:general/decision-"),
        "{made}"
    );
    let report = file(&ctx, &made.replacen(':', "/", 1));
    assert!(
        report.contains("fact_key: ads-billing:slack-report.format") && !report.contains("change:")
    );
    assert!(report.ends_with("---\n\n매일 09:00 에 어제 집계를 #ads-report 에 올린다.\n"));
    let checked = tting_task_manager_vault::okf::check_vault(
        &root.join("work"),
        "work",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(checked.ok, "{:#?}", checked.errors);

    // 3) 관계가 그래프 간선이 된다: 만든 작업 · 프로젝트 · 정한 사람
    let edges = |rel: &str| {
        graph_i64(
            &ctx,
            &format!(
                "SELECT count(*) FROM edges e JOIN nodes d ON d.key = e.dst WHERE e.kind = 'rel' AND e.rel = '{rel}' AND d.kind = 'concept' AND e.src LIKE 'work/knowledge:%'"
            ),
        )
    };
    assert_eq!(edges("produced_by"), 2, "두 지식 → Run 문서");
    assert_eq!(edges("about"), 2, "두 지식 → 프로젝트 문서");
    assert_eq!(
        graph_i64(
            &ctx,
            "SELECT count(*) FROM edges WHERE rel = 'subtask_of' AND src LIKE 'work/episodic:run/%' AND dst LIKE 'work/episodic:task/alex/%'"
        ),
        1,
        "Run 문서 → 할 일 문서"
    );
    // 사람 문서는 보강이 만든다. 있으면 간선이 된다
    let people = root.join("work/user/alex");
    std::fs::create_dir_all(&people).unwrap();
    std::fs::write(
        people.join("profile.md"),
        format!(
            "---\ntype: person\nid: person-alex\nurn_id: {}\ntitle: Alex Morgan\nstatus: stable\n---\n\n# Alex Morgan\n",
            tting_task_manager_base::hash::urn_id("person", "alex")
        ),
    )
    .unwrap();
    tting_task_manager_vault::reindex(&root, "work", None).unwrap();
    run_kg_sync(&ctx, false, true).await.unwrap();
    assert_eq!(edges("decided_by"), 1);

    // 4) 지식 한 건은 계보를 모은 보기다: 지난 진술을 열어도 지금 · 바뀐 것 · 만든 작업 · 근거가 같다
    for (key, truth) in [(CLOSE, "deprecated"), (head.as_str(), "confirmed")] {
        let d = node(&ctx, key).await.unwrap();
        assert_eq!(d["node"]["truth"], truth);
        assert_eq!(d["node"]["now"], "마감은 D+2 다.");
        assert_eq!(d["node"]["topic"], "ads-billing");
        let changes = d["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(changes[0]["what"], "마감을 D+1 에서 D+2 로");
        assert_eq!(changes[0]["why"], "정정 요청이 D+1 에 몰려서");
        assert_eq!(changes[0]["source"], "PR #231");
        assert_eq!(changes[0]["work"], 0);
        assert_eq!(changes[1]["what"], "마감은 D+1 이다.");
        assert_eq!(changes[1]["source"], "Linear ADS-412");
        let work = &d["works"][0];
        assert_eq!(
            (
                work["kind"].as_str(),
                work["run"].as_str(),
                work["task"].as_str(),
                work["letter"].as_str()
            ),
            (Some("run"), Some("R1"), Some("#T1"), Some("A"))
        );
        assert_eq!(
            (work["state"].as_str(), work["pr"].as_str()),
            (
                Some("done"),
                Some("https://github.com/acme/ads-billing/pull/231")
            )
        );
        assert_eq!(
            d["sources"].as_array().unwrap().len(),
            3,
            "계보 전체의 근거"
        );
    }
    let made_d = node(&ctx, &made).await.unwrap();
    assert_eq!(
        made_d["people"],
        json!([{"handle": "alex", "name": "Alex Morgan", "role": "decided"}])
    );
    assert_eq!(
        made_d["changes"],
        json!([]),
        "대체된 적이 없으면 바뀐 것이 없다"
    );

    // 「예전에 이거 왜 바꿨지?」: 새로 생긴 계보도 옛 계보와 같이 supersedes 로 나온다
    let trace = |as_of: Option<&str>| {
        let args = tting_task_manager_knowledge::queries::TraceArgs {
            node_key: Some(CLOSE.into()),
            as_of: as_of.map(str::to_string),
            ..Default::default()
        };
        let ctx = ctx.clone();
        async move {
            tting_task_manager_knowledge::trace(&ctx, &args, "team")
                .await
                .unwrap()
        }
    };
    let line = trace(None).await;
    let at = |v: &Value, key: &str| {
        v["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["key"] == key)
            .cloned()
    };
    let newer = at(&line, &head).unwrap();
    assert_eq!(newer["supersedes"], json!([CLOSE]));
    assert_eq!(newer["change"]["why"], "정정 요청이 D+1 에 몰려서");
    assert_eq!(at(&line, CLOSE).unwrap()["superseded_by"], json!([head]));
    assert!(
        line["lineage_edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["src"] == head.as_str() && e["dst"] == CLOSE && e["rel"] == "supersedes"),
        "{}",
        line["lineage_edges"]
    );
    let then = trace(Some("2026-12-10T00:00:00+09:00")).await;
    assert!(
        at(&then, CLOSE).is_some() && at(&then, &head).is_none(),
        "그 시점에는 앞의 진술만 있었다"
    );

    // 5) 버린 Run 의 후보는 버린다. 다시 낸 결과는 앞의 후보를 물리고 다시 읽는다
    app_exec(
        &ctx,
        &format!("UPDATE runs SET state = 'done', pending_result = 1, summary = '#ads-report 주간 묶음도 같은 형식으로 올린다', finished_at = {now} WHERE id = 'R2'"),
    )
    .await;
    let weekly = |_: &Value| json!({"statements": [{"quote": "#ads-report 주간 묶음", "reasoning": "r", "type": "decision", "title": "주간 묶음 보고", "body": "주간 묶음도 같은 형식으로 올린다."}]});
    assert_eq!(
        extract_work(&ctx, &judge(weekly, same), 5).await.unwrap(),
        1
    );
    app_exec(
        &ctx,
        "UPDATE runs SET summary = '#ads-report 주간 묶음은 월요일에 올린다' WHERE id = 'R2'",
    )
    .await;
    assert_eq!(
        extract_work(&ctx, &judge(weekly, same), 5).await.unwrap(),
        1
    );
    assert_eq!(
        status(&ctx, "origin_ref = 'run:R2'").await,
        ["deprecated", "candidate"]
    );
    app_exec(
        &ctx,
        "UPDATE runs SET state = 'stopped', pending_result = 0 WHERE id = 'R2'",
    )
    .await;
    sort(&ctx).await;
    assert_eq!(save_ready_with(&ctx, &j, 20).await.unwrap(), 0);
    assert_eq!(
        status(&ctx, "origin_ref = 'run:R2'").await,
        ["deprecated", "rejected"]
    );
    assert_eq!(of_run(&ctx, "R2").await.unwrap()["items"], json!([]));

    // 6) 할 일을 끝내면 설명 · 딸린 Run 에서 뽑는다. Run 에서 이미 나온 것은 다시 만들지 않는다
    app_exec(
        &ctx,
        &format!("UPDATE items SET status = 'done', done_at = {now} WHERE id = 'T1'"),
    )
    .await;
    assert_eq!(extract_work(&ctx, &j, 5).await.unwrap(), 1);
    assert_eq!(
        app_text(
            &ctx,
            "SELECT title || ' ' || relations FROM knowledge_candidates WHERE origin = 'task'"
        )
        .await
        .as_deref(),
        Some(
            r#"집계 배치 재시도 [{"rel":"produced_by","to":"task:T1"},{"rel":"about","to":"project:ads-billing"}]"#
        )
    );
    sort(&ctx).await;
    assert_eq!(
        save_ready_with(&ctx, &j, 20).await.unwrap(),
        1,
        "할 일에서 나온 것은 기다리지 않는다"
    );
    assert_eq!(extract_work(&ctx, &j, 5).await.unwrap(), 0);
}

#[tokio::test]
async fn same_target_is_superseded_and_only_conflicts_ask() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();
    let app = ctx.app_sqlite().unwrap().clone();
    let fact = |text: &str, value: &str, url: &str| RememberArgs {
        text: text.into(),
        kind: Some("fact".into()),
        topic: Some("ads-billing".into()),
        fact_key: Some("ads-billing:daily-close.day".into()),
        value: Some(value.into()),
        source_url: Some(url.into()),
        ..Default::default()
    };
    let first = remember(
        &ctx,
        &fact(
            "청구 마감\n마감은 D+1 이다.",
            "D+1",
            "https://linear.app/acme/issue/ADS-412",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, same), 20)
            .await
            .unwrap(),
        1
    );
    let path = memory::get_candidate(&app, &first.id)
        .await
        .unwrap()
        .file_path
        .unwrap();
    let read = || file(&ctx, &format!("work/{path}"));
    assert!(path.starts_with("knowledge/ads-billing/"), "{path}");
    let files = || {
        app_i64(
            &ctx,
            "SELECT count(DISTINCT file_path) FROM knowledge_candidates WHERE file_path IS NOT NULL",
        )
    };

    // 같은 값 → 모델 없이 근거만
    let again = remember(
        &ctx,
        &fact(
            "청구 마감\n마감은 하루 뒤다.",
            "d+1",
            "https://acme.slack.com/archives/C1/p2",
        ),
    )
    .await
    .unwrap();
    assert!(
        again.stage1[0].starts_with("duplicate_of:"),
        "{:?}",
        again.stage1
    );
    let unreachable =
        |_: &Value| -> Value { panic!("같은 값은 모델에게 묻지 않는다") };
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, unreachable), 20)
            .await
            .unwrap(),
        1
    );
    assert!(
        read().contains("acme.slack.com/archives/C1/p2")
            && read().ends_with("---\n\n마감은 D+1 이다.\n")
    );

    // 다른 값이지만 같은 말(모델 판정) → 근거만
    let reworded = remember(
        &ctx,
        &fact(
            "청구 마감\n마감은 집계 다음 날이다.",
            "next-day",
            "https://acme.slack.com/archives/C1/p3",
        ),
    )
    .await
    .unwrap();
    assert!(reworded.stage1[0].starts_with("supersede:"));
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, same), 20)
            .await
            .unwrap(),
        1
    );
    assert!(read().contains("value: D+1") && read().contains("archives/C1/p3"));
    assert!(!read().contains("change:") && read().contains("status: stable"));

    // 어긋나는데 어느 쪽이 맞는지 모른다 → 저장하지 않고 사람에게 묻는다
    let clash = remember(
        &ctx,
        &fact(
            "청구 마감\n마감은 D+3 이다.",
            "D+3",
            "https://acme.slack.com/archives/C1/p4",
        ),
    )
    .await
    .unwrap();
    let contradicts = |_: &Value| json!({"reasoning": "둘 다 지금이라고 한다", "effect": "contradicts", "now": "", "what": ""});
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, contradicts), 20)
            .await
            .unwrap(),
        0
    );
    let p = pending(&ctx).await.unwrap();
    let conflict = &p["conflicts"][0];
    assert_eq!(conflict["a"]["ref"], format!("cand:{}", clash.id));
    assert!(read().ends_with("---\n\n마감은 D+1 이다.\n"));
    // 사람의 판단을 기다리는 동안 Run 에는 둘 다 알린다
    run_kg_sync(&ctx, false, false).await.unwrap();
    let related = tting_task_manager_knowledge::run_context::related(&ctx, "청구 마감")
        .await
        .unwrap()
        .unwrap();
    let unsettled = related
        .lines()
        .find(|l| l.starts_with("Not settled"))
        .unwrap_or_else(|| panic!("{related}"));
    assert!(
        unsettled.contains("마감은 D+1 이다") && unsettled.contains("마감은 D+3 이다"),
        "{related}"
    );
    // 사람이 새 말을 고르면 그 말이 새 진술이 되어 앞의 것을 대체한다 (사람이 확정한 지식이 된다)
    let before = read();
    tting_task_manager_knowledge::resolve(&ctx, conflict["id"].as_str().unwrap(), "keep_a")
        .await
        .unwrap();
    assert_eq!(
        read(),
        before
            .replace("status: stable\n", "status: deprecated\n")
            .replace("rank: preferred\n", "rank: deprecated\n"),
        "대체당한 파일은 상태 두 줄만 바뀐다"
    );
    let chosen = memory::get_candidate(&app, &clash.id)
        .await
        .unwrap()
        .file_path
        .unwrap();
    let head = || file(&ctx, &format!("work/{chosen}"));
    assert!(
        chosen != path && chosen.starts_with("knowledge/ads-billing/"),
        "{chosen}"
    );
    assert!(head().ends_with("---\n\n마감은 D+3 이다.\n") && head().contains("by: human:alex"));
    assert!(head().contains("rel: supersedes") && head().contains("title: 청구 마감\n"));

    // 사람이 확정한 지식을 바꾸는 새 근거 → 판정을 거쳐 사람에게 묻는다
    let later = remember(
        &ctx,
        &fact(
            "청구 마감\n마감은 D+5 다.",
            "D+5",
            "https://acme.slack.com/archives/C1/p5",
        ),
    )
    .await
    .unwrap();
    assert!(
        later.stage1[0].starts_with("human_protected:"),
        "{:?}",
        later.stage1
    );
    let replace =
        |_: &str| json!({"verdict": "supersede", "confidence": 0.9, "reason": "더 새 결정"});
    struct Plain(fn(&str) -> Value);
    #[async_trait]
    impl JsonModel for Plain {
        async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
            Ok(ModelOutput {
                value: (self.0)(c.input),
                cost_usd: 0.0,
                engine: Engine::Claude,
            })
        }
    }
    let conflict_judge = Judge {
        runner: Arc::new(Plain(replace)),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    };
    memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        &conflict_judge,
        "sys",
        10,
    )
    .await
    .unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, same), 20)
            .await
            .unwrap(),
        0
    );
    let p = pending(&ctx).await.unwrap();
    assert_eq!(p["conflicts"][0]["a"]["ref"], format!("cand:{}", later.id));
    assert!(head().ends_with("---\n\n마감은 D+3 이다.\n"));
    assert_eq!(
        files().await,
        2,
        "같은 말은 파일을 늘리지 않고, 대체할 때만 진술이 하나 는다"
    );

    // 옛 한 줄 파일(키 없음)도 모델이 같은 대상이라고 짚으면 새 진술이 그것을 대체한다. 옛 파일은 그대로 남는다
    let old_rule = file(&ctx, "work/knowledge/ops/deploy-rule.md");
    let legacy = remember(
        &ctx,
        &RememberArgs {
            text: "금요일 배포\n금요일에도 오전에는 배포한다.".into(),
            kind: Some("rule".into()),
            fact_key: Some("ops:deploy.friday".into()),
            value: Some("morning-only".into()),
            same_as: Some("work/knowledge:ops/deploy-rule.md".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        legacy.stage1,
        ["supersede:work/knowledge:ops/deploy-rule.md"]
    );
    let lifted = |input: &Value| {
        assert_eq!(input["current"]["title"], "금요일 배포 금지");
        json!({"reasoning": "오전은 풀렸다", "effect": "extends", "now": "금요일에는 오전에만 배포한다.", "what": "금요일 오전 배포를 허용", "why": null, "title": "금요일 배포"})
    };
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, lifted), 20)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        file(&ctx, "work/knowledge/ops/deploy-rule.md"),
        old_rule.replace(
            "---\n\n금요일",
            "status: deprecated\nrank: deprecated\n---\n\n금요일"
        ),
        "넓히는 변경이어도 옛 파일의 본문은 한 글자도 바뀌지 않는다"
    );
    let rule_path = memory::get_candidate(&app, &legacy.id)
        .await
        .unwrap()
        .file_path
        .unwrap();
    let rule_key = format!(
        "work/knowledge:{}",
        rule_path.strip_prefix("knowledge/").unwrap()
    );
    let rule = file(&ctx, &format!("work/{rule_path}"));
    assert!(
        rule_path.starts_with("knowledge/ops/"),
        "앞의 진술과 같은 폴더: {rule_path}"
    );
    assert!(
        rule.contains("fact_key: ops:deploy.friday") && rule.contains("title: 금요일 배포\n"),
        "{rule}"
    );
    assert!(
        rule.contains("change:\n  what: 금요일 오전 배포를 허용\n")
            && rule.contains("rel: supersedes\n  to: unv:rule:cccccccccccc")
    );
    assert!(
        rule.contains("scope: ops"),
        "범위는 앞의 진술을 잇는다: {rule}"
    );

    // 모델이 같은 대상이라고 짚었으면 scope 를 다르게 적어도 따로 두지 않는다. env 가 다르면 따로 둔다
    let scoped = |value: &str, scope: Value| RememberArgs {
        text: "금요일 배포\n금요일 오후에는 배포하지 않는다.".into(),
        kind: Some("rule".into()),
        fact_key: Some("ops:deploy.friday".into()),
        value: Some(value.into()),
        qualifiers: Some(scope),
        same_as: Some(rule_key.clone()),
        ..Default::default()
    };
    std::fs::write(
        ctx.paths.vault_root().join("work").join(&rule_path),
        rule.replacen("  scope: ops\n", "  scope: ops\n  env: prod\n", 1),
    )
    .unwrap();
    run_kg_sync(&ctx, false, true).await.unwrap();
    let worded = remember(
        &ctx,
        &scoped(
            "no-afternoon",
            json!({"scope": "금요일 오후", "env": "prod"}),
        ),
    )
    .await
    .unwrap();
    assert_eq!(worded.stage1, [format!("supersede:{rule_key}")]);
    let alpha = remember(&ctx, &scoped("any-time", json!({"env": "alpha"})))
        .await
        .unwrap();
    assert_eq!(alpha.stage1, [format!("scoped_coexist:{rule_key}")]);

    // 하루 한 번 도는 일에 관계 다시 쌓기가 들어 있다
    std::fs::write(
        ctx.paths.vault_root().join("work/knowledge/ops/ops-9-meeting.md"),
        "---\ntype: episode\nid: ops-9-meeting\nurn_id: unv:episode:0909090909ab\ntitle: OPS-9 회의\ntime:\n  phenomenon_at: \"2026-12-08T10:00:00+09:00\"\n---\n\n회의.\n",
    )
    .unwrap();
    std::fs::write(
        ctx.paths.vault_root().join("work/knowledge/ops/ops-9-rule.md"),
        "---\ntype: rule\nid: ops-9-rule\nurn_id: unv:rule:0909090909cd\ntitle: OPS-9 에서 정한 점검 규칙\n---\n\n배포 전에 점검한다.\n",
    )
    .unwrap();
    run_kg_sync(&ctx, false, true).await.unwrap();
    let derived = || {
        graph_i64(
            &ctx,
            "SELECT count(*) FROM edges WHERE origin = 'reaccumulate' AND rel = 'derived_from'",
        )
    };
    assert_eq!(derived(), 0);
    daily_layers(&ctx, &judge(nothing, same)).await;
    assert!(derived() >= 1);
    // 파일의 `supersedes` 와 재적재의 「같은 fact_key 시간순 → supersedes」가 같은 간선을 두 번 잇지 않는다
    assert_eq!(
        graph_i64(
            &ctx,
            &format!(
                "SELECT count(*) FROM edges WHERE rel = 'supersedes' AND src = '{rule_key}' AND dst = 'work/knowledge:ops/deploy-rule.md'"
            )
        ),
        1
    );
    let key_pairs = graph_i64(
        &ctx,
        "SELECT count(*) FROM edges e JOIN nodes a ON a.key = e.src JOIN nodes b ON b.key = e.dst
          WHERE e.rel = 'supersedes' AND json_extract(a.attrs, '$.fact_key') = 'ads-billing:daily-close.day'
            AND json_extract(b.attrs, '$.fact_key') = 'ads-billing:daily-close.day'",
    );
    assert_eq!(key_pairs, 1, "같은 키의 두 진술 사이 대체 간선은 하나");
}

#[tokio::test]
async fn proposals_goals_and_requests_stay_beside_what_is_settled() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();
    let app = ctx.app_sqlite().unwrap().clone();
    // 말한 날을 하루씩 뒤로 준다: 무엇이 먼저 나왔는지로 닫을 제안을 가린다
    let day = std::cell::Cell::new(0);
    let say = |kind: &str, key: &str, text: &str, value: &str| {
        day.set(day.get() + 1);
        RememberArgs {
            text: text.into(),
            kind: Some(kind.into()),
            topic: Some("ads-billing".into()),
            fact_key: Some(key.into()),
            value: Some(value.into()),
            source_url: Some(format!("https://linear.app/acme/issue/ADS-{value}")),
            phenomenon_at: Some(format!("2026-12-{:02}T10:00:00+09:00", day.get())),
            ..Default::default()
        }
    };
    let saved = |id: String| {
        let (app, ctx) = (app.clone(), ctx.clone());
        async move {
            let rel = memory::get_candidate(&app, &id)
                .await
                .unwrap()
                .file_path
                .unwrap();
            (rel.clone(), file(&ctx, &format!("work/{rel}")))
        }
    };
    let unreachable = |_: &Value| -> Value {
        panic!("정해지지 않은 것과 정해진 것은 모델에게 견주게 하지 않는다")
    };
    let changed = |_: &Value| {
        json!({"reasoning": "채널을 바꿨다", "effect": "overturns", "now": "보고는 #ads-daily 에 올린다.",
            "what": "보고 채널을 #ads-report 에서 #ads-daily 로", "why": null, "title": null})
    };
    const KEY: &str = "ads-billing:report.channel";

    // 결정이 먼저 있다
    let decided = remember(
        &ctx,
        &say(
            "decision",
            KEY,
            "보고 채널\n보고는 #ads-report 에 올린다.",
            "ads-report",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, same), 20)
            .await
            .unwrap(),
        1
    );
    let (decided_path, _) = saved(decided.id.clone()).await;

    // 같은 대상의 제안: 값이 달라도 결정을 대체하지 않고, 충돌로 묻지도 않고, 제 파일로 저장된다
    let proposal = remember(
        &ctx,
        &say(
            "proposal",
            KEY,
            "보고 채널을 옮기는 안\n보고를 #ads-ops 로 옮기자는 안이 있다.",
            "ads-ops",
        ),
    )
    .await
    .unwrap();
    assert_eq!(proposal.status, "candidate");
    assert!(
        proposal.stage1.len() == 1 && proposal.stage1[0].starts_with("unsettled_coexist:"),
        "{:?}",
        proposal.stage1
    );
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, unreachable), 20)
            .await
            .unwrap(),
        1
    );
    let (proposal_path, proposal_file) = saved(proposal.id.clone()).await;
    assert!(proposal_path != decided_path);
    assert!(
        proposal_file.contains("type: proposal\n") && !proposal_file.contains("rel: supersedes"),
        "{proposal_file}"
    );
    assert!(file(&ctx, &format!("work/{decided_path}")).contains("status: stable\n"));
    assert_eq!(pending(&ctx).await.unwrap()["conflicts"], json!([]));

    // Run 을 시작할 때: 결정은 그대로 한 줄, 뒤에 나온 제안은 제 꼬리표를 달고 따로 한 줄
    run_kg_sync(&ctx, false, false).await.unwrap();
    let related = tting_task_manager_knowledge::run_context::related(&ctx, "보고 채널")
        .await
        .unwrap()
        .unwrap();
    assert!(related.starts_with("How to read this list"), "{related}");
    assert!(
        related
            .lines()
            .any(|l| l.starts_with("- [decision] 보고 채널") && l.contains("#ads-report"))
            && related
                .lines()
                .any(|l| l.starts_with("- [proposal] ") && l.contains("#ads-ops")),
        "{related}"
    );
    assert!(
        !related.contains("    was: ") && !related.contains("Not settled"),
        "{related}"
    );

    // 뒤에 온 결정은 앞의 결정을 대체하고, 같은 대상의 앞선 제안도 닫는다 (제안이 답을 얻었다)
    let newer = remember(
        &ctx,
        &say(
            "decision",
            KEY,
            "보고 채널\n보고는 #ads-daily 에 올린다.",
            "ads-daily",
        ),
    )
    .await
    .unwrap();
    let (replaced, beside): (Vec<&String>, Vec<&String>) = newer
        .stage1
        .iter()
        .partition(|s| s.starts_with("supersede:"));
    assert!(
        replaced.len() == 1 && beside.len() == 1 && beside[0].starts_with("unsettled_coexist:"),
        "{:?}",
        newer.stage1
    );
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, changed), 20)
            .await
            .unwrap(),
        1
    );
    assert!(file(&ctx, &format!("work/{decided_path}")).contains("status: deprecated\n"));
    assert!(file(&ctx, &format!("work/{proposal_path}")).contains("status: deprecated\n"));
    let (_, newer_file) = saved(newer.id.clone()).await;
    assert_eq!(
        newer_file.matches("rel: supersedes").count(),
        2,
        "{newer_file}"
    );
    assert!(newer_file.contains("value: ads-daily"));

    // 지금 맞는 결정 아래에 앞의 말이 `was:` 로 붙는다. 닫힌 제안은 제 줄로 나오지 않는다
    let related = tting_task_manager_knowledge::run_context::related(&ctx, "보고 채널")
        .await
        .unwrap()
        .unwrap();
    let lines: Vec<&str> = related.lines().collect();
    let now = lines
        .iter()
        .position(|l| l.starts_with("- [decision] 보고 채널") && l.contains("#ads-daily"))
        .unwrap_or_else(|| panic!("{related}"));
    assert!(
        lines[now + 1].starts_with("    was: ")
            && lines[now + 1].contains("[proposal] 보고를 #ads-ops 로 옮기자는 안이 있다.")
            && lines[now + 1].contains("보고는 #ads-report 에 올린다."),
        "{related}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("- [proposal] "))
            && !related.contains("- [decision] 보고 채널 — 보고는 #ads-report"),
        "{related}"
    );

    // 검색 도구의 결과에도 앞의 말이 `was` 로 붙는다
    let found = tting_task_manager_knowledge::hybrid_search(
        &ctx,
        &tting_task_manager_knowledge::SearchReq {
            q: "보고 채널".into(),
            limit: 5,
            audience: "personal".into(),
            surface: "mcp",
            quiet: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut items: Vec<Value> = found
        .items
        .iter()
        .map(tting_task_manager_knowledge::search_item)
        .collect();
    tting_task_manager_knowledge::add_history(&ctx, &mut items);
    let with_history: Vec<&Value> = items.iter().filter(|i| i.get("was").is_some()).collect();
    assert_eq!(with_history.len(), 1, "{items:?}");
    assert_eq!(with_history[0]["type"], "decision");
    let was: Vec<&str> = with_history[0]["was"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["said"].as_str().unwrap())
        .collect();
    assert_eq!(was.len(), 2, "{was:?}");
    assert!(
        was.contains(&"보고는 #ads-report 에 올린다.")
            && was.iter().any(|w| w.starts_with("[proposal] "))
    );

    // 같은 종류끼리는 견준다: 목표가 바뀌면 앞의 목표를 대체하고, 지금 값(사실)과는 견주지 않는다
    const SPEED: &str = "ads-billing:batch.minutes";
    for (kind, text, value) in [
        (
            "fact",
            "집계 배치 시간\n집계 배치는 지금 40분 걸린다.",
            "40",
        ),
        (
            "goal",
            "집계 배치 시간 목표\n집계 배치를 20분 안에 끝내는 것이 목표다.",
            "20",
        ),
    ] {
        let r = remember(&ctx, &say(kind, SPEED, text, value))
            .await
            .unwrap();
        assert!(
            r.stage1.iter().all(|s| s.starts_with("unsettled_coexist:")),
            "{kind} {:?}",
            r.stage1
        );
        assert_eq!(
            save_ready_with(&ctx, &judge(nothing, unreachable), 20)
                .await
                .unwrap(),
            1
        );
    }
    // 뒤에 온 사실은 앞의 사실만 대체하고, 목표는 닫지 않는다
    let faster = remember(
        &ctx,
        &say(
            "fact",
            SPEED,
            "집계 배치 시간\n집계 배치는 지금 35분 걸린다.",
            "35",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, changed), 20)
            .await
            .unwrap(),
        1
    );
    let (_, faster_file) = saved(faster.id.clone()).await;
    assert_eq!(
        faster_file.matches("rel: supersedes").count(),
        1,
        "{faster_file}"
    );
    assert_eq!(
        app_i64(
            &ctx,
            "SELECT count(*) FROM knowledge_candidates WHERE type = 'goal' AND status = 'confirmed'"
        )
        .await,
        1
    );
    run_kg_sync(&ctx, false, false).await.unwrap();
    let goals = tting_task_manager_knowledge::run_context::related(&ctx, "집계 배치 시간 목표")
        .await
        .unwrap()
        .unwrap();
    assert!(
        goals
            .lines()
            .any(|l| l.starts_with("- [goal] ") && l.contains("20분")),
        "{goals}"
    );

    let tighter = remember(
        &ctx,
        &say(
            "goal",
            SPEED,
            "집계 배치 시간 목표\n집계 배치를 10분 안에 끝내는 것이 목표다.",
            "10",
        ),
    )
    .await
    .unwrap();
    let mut marks: Vec<&str> = tighter
        .stage1
        .iter()
        .map(|s| s.split(':').next().unwrap())
        .collect();
    marks.sort();
    assert_eq!(
        marks,
        ["supersede", "unsettled_coexist"],
        "{:?}",
        tighter.stage1
    );
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, changed), 20)
            .await
            .unwrap(),
        1
    );

    // 적용 범위가 다른 결정은 제안을 닫지 않고, 같은 범위의 결정이 닫는다
    const RETRY: &str = "ads-billing:retry.limit";
    let scoped = |kind: &str, env: &str, text: &str, value: &str| RememberArgs {
        qualifiers: Some(json!({"env": env})),
        ..say(kind, RETRY, text, value)
    };
    let staged = remember(
        &ctx,
        &scoped(
            "proposal",
            "staging",
            "재시도 횟수를 늘리는 안\n스테이징의 재시도를 5회로 늘리자는 안이 있다.",
            "5",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, unreachable), 20)
            .await
            .unwrap(),
        1
    );
    let (staged_path, _) = saved(staged.id.clone()).await;
    for (env, text, value, closes) in [
        (
            "prod",
            "재시도 횟수\n운영의 재시도는 3회로 한다.",
            "3",
            false,
        ),
        (
            "staging",
            "재시도 횟수\n스테이징의 재시도는 5회로 한다.",
            "5",
            true,
        ),
    ] {
        remember(&ctx, &scoped("decision", env, text, value))
            .await
            .unwrap();
        assert_eq!(
            save_ready_with(&ctx, &judge(nothing, unreachable), 20)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            file(&ctx, &format!("work/{staged_path}")).contains("status: deprecated\n"),
            closes,
            "{env}"
        );
    }
}

#[tokio::test]
async fn a_statement_close_in_meaning_is_judged_even_under_another_name() {
    use tting_task_manager_knowledge::embed::{self, Embedder, HashEmbedder, hash_vector};
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();
    let app = ctx.app_sqlite().unwrap().clone();
    // 본문이 길어 제목과 키가 달라도 벡터가 가깝다 (시험용 임베더는 글자 3개 묶음을 센다)
    const SAID: &str = "내 컴퓨터의 앱을 폰과 웹에서 조종하는 리모트는 Claude Code Remote Control 방식으로 만든다. \
        컴퓨터가 tting 서버로 나가는 연결을 열어 두고, 폰과 웹은 그 연결로 명령을 보낸다. \
        통신 기록은 서버에 하루만 두고, 허용 목록 밖의 명령은 컴퓨터가 거절한다. 설정에서 꺼져 있는 것이 기본이다.";
    let first = RememberArgs {
        text: format!("리모트 구현 방식\n{SAID}"),
        kind: Some("decision".into()),
        topic: Some("ads-billing".into()),
        fact_key: Some("tting-os:remote.approach".into()),
        value: Some("remote-control".into()),
        ..Default::default()
    };
    remember(&ctx, &first).await.unwrap();
    assert_eq!(
        save_ready_with(&ctx, &judge(nothing, same), 20)
            .await
            .unwrap(),
        1
    );
    // 저장된 진술의 벡터를 색인에 채운다
    let set = tting_task_manager_index::index_set(&ctx).unwrap();
    let texts = tting_task_manager_knowledge::kg::owl2vec_texts(&idx(&ctx).graph).unwrap();
    let he = HashEmbedder::default();
    embed::sync_embeddings(&set, &idx(&ctx), Some(&he), &texts, false)
        .await
        .unwrap();

    // 같은 말을 다른 이름 · 다른 키로: 제목은 닮지 않았지만 뜻이 가깝다
    let mut again = RememberArgs {
        text: format!("원격 조종 만드는 법\n{SAID}"),
        kind: Some("decision".into()),
        topic: Some("ads-billing".into()),
        fact_key: Some("tting-os:remote.method".into()),
        value: Some("remote-control".into()),
        ..Default::default()
    };
    let pending = |id: String| {
        let ctx = ctx.clone();
        async move {
            let sql = format!(
                "SELECT coalesce(group_concat(reason, ' | '), '') FROM knowledge_checks WHERE a = 'cand:{id}' AND verdict = 'pending' AND state = 'open'"
            );
            app_text(&ctx, &sql).await.unwrap_or_default()
        }
    };
    let tbox = tting_task_manager_knowledge::tbox(&ctx).unwrap();
    let cfg = ctx.config();
    let without = memory::remember(&app, Some(&idx(&ctx)), &cfg, &tbox, &again, Utc::now())
        .await
        .unwrap();
    assert_eq!(
        pending(without.id.clone()).await,
        "",
        "임베딩이 없으면 제목만 본다"
    );
    app_exec(
        &ctx,
        "DELETE FROM knowledge_candidates WHERE status = 'candidate'",
    )
    .await;

    again.near = Some((he.model_key(), hash_vector(&again.embed_text())));
    let with = memory::remember(&app, Some(&idx(&ctx)), &cfg, &tbox, &again, Utc::now())
        .await
        .unwrap();
    assert_eq!(pending(with.id.clone()).await, "뜻이 가까운 확정 진술");

    // 정해지지 않은 것은 뜻이 가까워도 정해진 것과 견주지 않는다
    app_exec(
        &ctx,
        "DELETE FROM knowledge_checks; DELETE FROM knowledge_candidates WHERE status = 'candidate'",
    )
    .await;
    again.kind = Some("proposal".into());
    again.near = Some((he.model_key(), hash_vector(&again.embed_text())));
    let proposal = memory::remember(&app, Some(&idx(&ctx)), &cfg, &tbox, &again, Utc::now())
        .await
        .unwrap();
    assert_eq!(pending(proposal.id.clone()).await, "");
}

#[tokio::test]
async fn text_in_the_source_language_is_retold_once() {
    let (t, _job) = common::fixture(&format!("language: ko\n{CONFIG}")).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();
    let now = Utc::now().timestamp_millis();
    app_exec(
        &ctx,
        &format!(
            "INSERT INTO items (id, kind, title, status, source, source_id, workspace, created_at) VALUES ('T9', 'task', 'Report', 'in_progress', 'app', 'T9', 'acme', {now});
             INSERT INTO runs (id, task_id, state, note, summary, pending_result, started_at, updated_at, finished_at)
               VALUES ('R9', 'T9', 'done', 'report time', 'The daily report goes out at 10:00.', 0, {now}, {now}, {now})"
        ),
    )
    .await;
    let english = |_: &Value| {
        json!({"statements": [
            {"quote": "The daily report goes out at 10:00.", "reasoning": "r", "type": "decision", "title": "Daily report time", "body": "The daily report goes out at 10:00.",
             "fact_key": "ads-billing:daily-report.time", "value": "10:00"},
            {"quote": "daily report", "reasoning": "r", "type": "fact", "title": "Slack #ads-report", "body": "ctrl-double-press"},
        ]})
    };
    let mut live = judge(english, same);
    live.language = "ko".into();
    assert_eq!(extract_work(&ctx, &live, 5).await.unwrap(), 2);
    assert_eq!(
        app_text(
            &ctx,
            "SELECT group_concat(title || '/' || body, ' | ') FROM knowledge_candidates"
        )
        .await
        .as_deref(),
        Some("옮겨 쓴 글 0/옮겨 쓴 글 1 | Slack #ads-report/ctrl-double-press"),
        "문장만 옮겨 쓰고 이름 · 코드뿐인 글은 그대로 둔다"
    );
    sort(&ctx).await;
    assert_eq!(save_ready_with(&ctx, &live, 20).await.unwrap(), 2);

    // 다시 쓴 글이 원문 언어로 나와도 한 번 옮겨 쓴다
    app_exec(
        &ctx,
        &format!(
            "INSERT INTO runs (id, task_id, state, note, summary, pending_result, started_at, updated_at, finished_at)
               VALUES ('R10', 'T9', 'done', 'move it', 'The daily report moves to 11:00.', 0, {now} + 1, {now}, {now} + 1)"
        ),
    )
    .await;
    let moved = |_: &Value| {
        json!({"statements": [{"quote": "The daily report moves to 11:00.", "reasoning": "r", "type": "decision", "title": "보고 시각", "body": "일일 보고는 11:00 에 나간다.",
            "fact_key": "ads-billing:daily-report.time", "value": "11:00"}]})
    };
    let in_english = |_: &Value| json!({"reasoning": "r", "effect": "overturns", "now": "The daily report goes out at 11:00.", "what": "Report time moved from 10:00 to 11:00", "why": null, "title": null});
    let mut live = judge(moved, in_english);
    live.language = "ko".into();
    assert_eq!(extract_work(&ctx, &live, 5).await.unwrap(), 1);
    sort(&ctx).await;
    assert_eq!(save_ready_with(&ctx, &live, 20).await.unwrap(), 1);
    let path = app_text(
        &ctx,
        "SELECT file_path FROM knowledge_candidates WHERE origin_ref = 'run:R10'",
    )
    .await
    .unwrap();
    let text = file(&ctx, &format!("work/{path}"));
    assert!(text.ends_with("---\n\n옮겨 쓴 글 0\n"), "{text}");
    assert!(
        text.contains("change:\n  what: 옮겨 쓴 글 1\n") && text.contains("rel: supersedes"),
        "{text}"
    );
}
