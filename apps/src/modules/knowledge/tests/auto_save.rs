//! e2e: 업무 소식은 사람 확인 없이 저장되고, 업무 밖 · 회사생활 규율은 버려지고, 충돌만 사람을 기다린다.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_knowledge::memory::{self, Judge, RememberArgs};
use tting_task_manager_knowledge::{
    nodes, pending, remember, resolve, run_kg_sync, save_ready, save_ready_with,
};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_runtime::Ctx;

use common::{app_exec, app_text, idx};

const CONFIG: &str = r#"
people:
  - handle: alex
    me: true
vaults:
  work:
    title: window
    default: true
"#;

const DEPLOY_RULE: &str = "work/knowledge:ops/deploy-rule.md";

struct Fake(fn(&str) -> Value);

#[async_trait]
impl JsonModel for Fake {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        Ok(ModelOutput {
            value: (self.0)(c.input),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn judge(f: fn(&str) -> Value) -> Judge {
    Judge {
        runner: Arc::new(Fake(f)),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    }
}

/// 제목에 든 말로 가르는 가짜 판정 모델.
fn sorter(input: &str) -> Value {
    let v: Value = serde_json::from_str(input).unwrap();
    let items: Vec<Value> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| {
            let title = it["title"].as_str().unwrap();
            let relevance = if title.contains("근태") {
                "company_life"
            } else if title.contains("점심") {
                "off_work"
            } else {
                "work"
            };
            json!({"i": it["i"], "relevance": relevance})
        })
        .collect();
    json!({ "items": items })
}

fn collected(text: &str, kind: &str) -> RememberArgs {
    RememberArgs {
        text: text.into(),
        kind: Some(kind.into()),
        topic: Some("ops".into()),
        origin: Some("enrich".into()),
        source_url: Some("https://acme.slack.com/archives/C1/p1".into()),
        ..Default::default()
    }
}

async fn state(ctx: &Ctx, id: &str) -> String {
    app_text(
        ctx,
        &format!("SELECT status || ' ' || coalesce(decided_by, '-') FROM knowledge_candidates WHERE id = '{id}'"),
    )
    .await
    .unwrap()
}

async fn saved_file(ctx: &Ctx, id: &str) -> String {
    let c = memory::get_candidate(ctx.app_sqlite().unwrap(), id)
        .await
        .unwrap();
    std::fs::read_to_string(
        ctx.paths
            .vault_root()
            .join(&c.vault)
            .join(c.file_path.unwrap()),
    )
    .unwrap()
}

fn node_file(ctx: &Ctx, rel: &str) -> String {
    std::fs::read_to_string(ctx.paths.vault_root().join(rel)).unwrap()
}

#[tokio::test]
async fn work_news_is_saved_without_a_person_and_only_conflicts_wait() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    let runtime = ctx.paths.runtime_dir();
    run_kg_sync(&ctx, false, false).await.unwrap();

    // 1) 수집한 소식은 가른 뒤에만 저장한다: 업무 밖 · 회사생활 규율은 버린다
    let work = remember(
        &ctx,
        &collected("결제 모듈은 서비스마다 따로 붙인다", "decision"),
    )
    .await
    .unwrap();
    let life = remember(
        &ctx,
        &collected("출근하면 근태 스레드에 오늘 할 일을 올린다", "rule"),
    )
    .await
    .unwrap();
    let chat = remember(
        &ctx,
        &collected("이번 주 점심은 국밥집에서 먹는다", "decision"),
    )
    .await
    .unwrap();
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0, "가르기 전");
    let n = memory::sort_relevance(&app, &runtime, &judge(sorter), "sys", 20)
        .await
        .unwrap();
    assert_eq!(n, 3);
    assert_eq!(state(&ctx, &life.id).await, "rejected auto");
    assert_eq!(state(&ctx, &chat.id).await, "rejected auto");
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &work.id).await, "confirmed auto");
    let text = saved_file(&ctx, &work.id).await;
    assert!(
        text.contains("by: process:auto-save") && text.contains("acme.slack.com"),
        "{text}"
    );
    assert!(
        nodes::of_kind(&idx(&ctx).graph, "concept")
            .unwrap()
            .iter()
            .any(|n| n.title.as_deref() == Some("결제 모듈은 서비스마다 따로 붙인다")),
        "저장하면 바로 kg 에 든다"
    );
    let report = tting_task_manager_vault::okf::check_vault(
        &ctx.paths.vault_root().join("work"),
        "work",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(report.ok, "{:#?}", report.errors);

    // 2) 대화에서 기억해 달라고 한 것은 가르지 않고 저장한다
    let asked = remember(
        &ctx,
        &RememberArgs {
            text: "주간 보고는 월요일 오전에 보낸다".into(),
            kind: Some("rule".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &asked.id).await, "confirmed auto");

    // 3) 같은 회차에 들어온 같은 대상의 두 사실: 하나만 저장하고, 다음 회차에 더 새 것이 앞의 것을 대체한다
    let fact = |text: &str, value: &str, at: &str| RememberArgs {
        text: text.into(),
        kind: Some("fact".into()),
        fact_key: Some("billing:currency.unit".into()),
        value: Some(value.into()),
        phenomenon_at: Some(at.into()),
        ..Default::default()
    };
    let old = remember(
        &ctx,
        &fact("청구 통화는 KRW 다", "KRW", "2026-12-01T10:00:00+09:00"),
    )
    .await
    .unwrap();
    let new = remember(
        &ctx,
        &fact(
            "청구 통화를 USD 로 바꿨다",
            "USD",
            "2026-12-10T10:00:00+09:00",
        ),
    )
    .await
    .unwrap();
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &old.id).await, "confirmed auto");
    assert_eq!(state(&ctx, &new.id).await, "candidate -");
    let overturn = |_: &str| {
        json!({"reasoning": "통화가 바뀌었다", "effect": "overturns", "now": "청구 통화는 USD 다.",
            "what": "청구 통화를 KRW 에서 USD 로", "why": null, "title": "청구 통화"})
    };
    assert_eq!(
        save_ready_with(&ctx, &judge(overturn), 20).await.unwrap(),
        1
    );
    assert_eq!(state(&ctx, &new.id).await, "confirmed auto");
    let text = saved_file(&ctx, &new.id).await;
    assert!(text.contains("rel: supersedes") && text.contains("value: USD"));
    assert!(text.contains("title: 청구 통화\n") && text.ends_with("---\n\n청구 통화는 USD 다.\n"));
    assert!(
        text.contains("change:\n  what: 청구 통화를 KRW 에서 USD 로\n"),
        "대체한 까닭은 새 진술에 적는다: {text}"
    );
    let replaced = saved_file(&ctx, &old.id).await;
    assert!(replaced.contains("status: deprecated") && replaced.contains("rank: deprecated"));
    assert!(
        replaced.ends_with("---\n\n청구 통화는 KRW 다\n") && replaced.contains("value: KRW"),
        "대체당한 파일의 본문 · 값은 그대로다: {replaced}"
    );

    // 4) 모순은 저장하지 않고 사람에게만 묻는다. 고르면 바로 저장한다
    let clash = remember(
        &ctx,
        &RememberArgs {
            text: "금요일 배포 금지 해제".into(),
            kind: Some("rule".into()),
            topic: Some("ops".into()),
            source_url: Some("https://linear.app/acme/issue/OPS-7".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0, "2단 판정 전");
    let contradict =
        |_: &str| json!({"verdict": "contradict", "confidence": 0.95, "reason": "반대 규칙"});
    let judged = memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &runtime,
        &judge(contradict),
        "sys",
        10,
    )
    .await
    .unwrap();
    assert_eq!(judged, 1);
    assert_eq!(state(&ctx, &clash.id).await, "disputed -");
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0);
    let p = pending(&ctx).await.unwrap();
    let conflicts = p["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "{p}");
    let c = &conflicts[0];
    assert_eq!(c["a"]["ref"], format!("cand:{}", clash.id));
    assert_eq!(c["a"]["title"], "금요일 배포 금지 해제");
    assert_eq!(c["a"]["source"], "https://linear.app/acme/issue/OPS-7");
    assert_eq!(c["b"]["ref"], DEPLOY_RULE);
    assert_eq!(c["b"]["title"], "금요일 배포 금지");
    assert_eq!(c["reason"], "반대 규칙");
    let r = resolve(&ctx, c["id"].as_str().unwrap(), "keep_a")
        .await
        .unwrap();
    assert!(r["file_path"].is_string(), "{r}");
    assert_eq!(state(&ctx, &clash.id).await, "confirmed human");
    let text = saved_file(&ctx, &clash.id).await;
    assert!(text.contains("by: human:alex") && text.contains("rel: supersedes"));
    assert!(
        text.contains("title: 금요일 배포 금지 해제\n")
            && text.contains("linear.app/acme/issue/OPS-7")
    );
    let rule = node_file(&ctx, "work/knowledge/ops/deploy-rule.md");
    assert!(rule.contains("status: deprecated") && rule.contains("rank: deprecated"));
    assert!(
        rule.ends_with("금요일 오후에는 운영 배포를 하지 않는다.\n")
            && rule.contains("title: 금요일 배포 금지\n"),
        "대체당한 파일의 본문은 그대로다: {rule}"
    );
    assert!(
        pending(&ctx).await.unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // 5) 묻는 중인 후보는 만료돼도 보관하지 않고, 견주던 지식이 사라지면 묻지 않고 저장한다
    let waiting = remember(
        &ctx,
        &RememberArgs {
            text: "장애 보고는 한 시간 안에 올린다".into(),
            kind: Some("rule".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let day_ago = (Utc::now() - Duration::days(1)).timestamp_millis();
    app_exec(
        &ctx,
        &format!(
            "INSERT INTO knowledge_checks (id, a, b, verdict, stage, state) VALUES ('chk_gone', 'cand:{id}', 'work/knowledge:ops/gone.md', 'supersede', 3, 'open');
             UPDATE knowledge_candidates SET expires_at = {day_ago} WHERE id = '{id}'",
            id = waiting.id
        ),
    )
    .await;
    memory::gc(&app).await.unwrap();
    assert_eq!(state(&ctx, &waiting.id).await, "candidate -");
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0);
    assert_eq!(
        memory::close_orphan_conflicts(&app, &idx(&ctx))
            .await
            .unwrap(),
        1
    );
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &waiting.id).await, "confirmed auto");

    // 6) 사람이 이미 「둘 다」라고 답한 쌍은 저장 직전에 다시 견줘도 다시 묻지 않는다
    let answered = remember(
        &ctx,
        &RememberArgs {
            text: "⌘K 는 모든 vault 를 검색한다".into(),
            kind: Some("decision".into()),
            fact_key: Some("ai-tting:cmdk.search_scope".into()),
            value: Some("all-vaults".into()),
            qualifiers: Some(json!({"scope": "ai-tting", "env": "all"})),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        answered.stage1.first().map(String::as_str),
        Some("human_protected:work/knowledge:ai-tting/cmdk-scope.md"),
        "사람이 확정한 지식은 판정을 거친다"
    );
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0);
    app_exec(
        &ctx,
        &format!(
            "UPDATE knowledge_checks SET state = 'resolved', verdict = 'scoped_coexist', resolution = 'coexist' WHERE a = 'cand:{id}';
             UPDATE knowledge_candidates SET status = 'candidate' WHERE id = '{id}'",
            id = answered.id
        ),
    )
    .await;
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &answered.id).await, "confirmed auto");
    assert!(
        !saved_file(&ctx, &answered.id)
            .await
            .contains("rel: supersedes")
    );

    // 7) 이미 저장된 지식을 다시 적은 것은 묻지도 새로 쓰지도 않고, 그 지식에 근거만 더한다
    let again = remember(
        &ctx,
        &RememberArgs {
            text: "주간 보고는 매주 월요일 오전에 보낸다".into(),
            kind: Some("rule".into()),
            source_url: Some("https://acme.slack.com/archives/C1/p7".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let duplicate =
        |_: &str| json!({"verdict": "duplicate", "confidence": 0.6, "reason": "같은 규칙"});
    let judged = memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &runtime,
        &judge(duplicate),
        "sys",
        10,
    )
    .await
    .unwrap();
    assert_eq!(judged, 1);
    assert_eq!(state(&ctx, &again.id).await, "candidate -");
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 1);
    assert_eq!(state(&ctx, &again.id).await, "confirmed auto");
    let text = saved_file(&ctx, &again.id).await;
    assert_eq!(text, saved_file(&ctx, &asked.id).await);
    assert!(text.contains("acme.slack.com/archives/C1/p7"));
    assert!(
        text.ends_with("---\n\n주간 보고는 월요일 오전에 보낸다\n"),
        "{text}"
    );
    assert!(
        pending(&ctx).await.unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
