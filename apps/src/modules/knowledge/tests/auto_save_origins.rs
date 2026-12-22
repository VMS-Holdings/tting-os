//! e2e: 출처 넷(enrich · remember · run · output) 모두 사람 확인 없이 저장된다. 수집한 것(enrich · output)만 업무인지 가르고,
//! 같은 내용은 출처만 합치고, 사람이 확정한 지식과 어긋날 때만 사람을 기다린다. 가르기에서 버린 소식은 충돌로도 묻지 않는다.
//!
//! 요인: origin(4) × 가르기(3: work · company_life · off_work) × 이미 있는 지식(4: none · same_content · older_fact · person_fact).
//! `node pairwise.mjs '{"origin":[...],"sorted":[...],"existing":[...]}'` 의 16 줄을 그대로 옮겼다.
//! 가르기는 수집한 출처에만 쓰인다 — 다른 출처에서는 그 값이 결과를 바꾸지 않아야 한다.
//! 줄마다 불변식(저장 · 버림 · 병합된 것은 pending 에 없다), 왕복(저장한 파일 머리말 → 넣은 값), 멱등(한 번 더 돌려도 그대로)을 본다.

mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_knowledge::memory::{self, Judge, RememberArgs};
use tting_task_manager_knowledge::{
    facts, pending, remember, resolve, review, run_kg_sync, save_ready,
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

/// (origin, 가르기, 이미 있는 지식)
const ROWS: [(&str, &str, &str); 16] = [
    ("enrich", "work", "none"),
    ("enrich", "company_life", "same_content"),
    ("enrich", "off_work", "older_fact"),
    ("remember", "work", "same_content"),
    ("remember", "company_life", "none"),
    ("remember", "off_work", "person_fact"),
    ("run", "work", "older_fact"),
    ("run", "company_life", "person_fact"),
    ("run", "off_work", "none"),
    ("output", "work", "person_fact"),
    ("output", "company_life", "older_fact"),
    ("output", "off_work", "same_content"),
    ("enrich", "work", "person_fact"),
    ("remember", "work", "older_fact"),
    ("run", "work", "same_content"),
    ("output", "work", "none"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// 사람 확인 없이 저장 (confirmed · process:auto-save)
    Saved,
    /// 업무 밖 · 회사생활 규율이라 버림
    Rejected,
    /// 같은 내용 → 이미 있는 지식에 출처만 합침
    Merged,
    /// 사람이 확정한 지식과 어긋나 사람이 고를 때까지 기다림
    Conflict,
}

/// 명세가 정한 결과.
fn expect(origin: &str, sorted: &str, existing: &str) -> End {
    let collected = matches!(origin, "enrich" | "output");
    match existing {
        "same_content" => End::Merged,
        _ if collected && sorted != "work" => End::Rejected,
        "person_fact" => End::Conflict,
        _ => End::Saved,
    }
}

/// 판정 모델 가짜: 받은 입력마다 `f` 의 답을 내고, 몇 번 불렸는지 센다.
struct Fake {
    f: Box<dyn Fn(&str) -> Value + Send + Sync>,
    calls: Mutex<usize>,
}

#[async_trait]
impl JsonModel for Fake {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        *self.calls.lock().unwrap() += 1;
        Ok(ModelOutput {
            value: (self.f)(c.input),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn judge(f: impl Fn(&str) -> Value + Send + Sync + 'static) -> (Judge, Arc<Fake>) {
    let fake = Arc::new(Fake {
        f: Box::new(f),
        calls: Mutex::new(0),
    });
    let j = Judge {
        runner: fake.clone(),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    };
    (j, fake)
}

/// 모든 항목을 같은 값으로 가르는 가짜 판정 모델.
fn sorter(relevance: &'static str) -> Judge {
    judge(move |input| {
        let v: Value = serde_json::from_str(input).unwrap();
        let items: Vec<Value> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|it| json!({"i": it["i"], "relevance": relevance}))
            .collect();
        json!({ "items": items })
    })
    .0
}

/// 사례마다 겹치지 않는 세 글자 낱말 — 3-gram 이 겹치지 않아 사례끼리 2단 의심 쌍이 생기지 않는다.
fn word(case: usize, k: usize) -> String {
    (0..3)
        .map(|j| {
            let x = ((case * 13 + k) * 3 + j) as u32;
            char::from_u32(0xAC00 + x * 5 % 11172).unwrap()
        })
        .collect()
}

fn title(case: usize, from: usize) -> String {
    (from..from + 3)
        .map(|k| word(case, k))
        .collect::<Vec<_>>()
        .join(" ")
}

async fn state(ctx: &Ctx, id: &str) -> String {
    app_text(
        ctx,
        &format!("SELECT (SELECT status || ' ' || coalesce(decided_by, '-') FROM knowledge_candidates WHERE id = '{id}')"),
    )
    .await
    .unwrap_or_else(|| "none".into())
}

fn file_of(ctx: &Ctx, c: &memory::Candidate) -> String {
    std::fs::read_to_string(
        ctx.paths
            .vault_root()
            .join(&c.vault)
            .join(c.file_path.as_deref().unwrap()),
    )
    .unwrap()
}

/// 1분 루프 한 바퀴: 수집한 후보 가르기 → 2단 판정 → 저장. (가른 수, 판정한 수, 저장한 수)
async fn tick(ctx: &Arc<Ctx>, sorted: &'static str) -> (usize, usize, usize) {
    let app = ctx.app_sqlite().unwrap().clone();
    let runtime = ctx.paths.runtime_dir();
    let s = memory::sort_relevance(&app, &runtime, &sorter(sorted), "sys", 20)
        .await
        .unwrap();
    let (unrelated, _) =
        judge(|_| json!({"verdict": "unrelated", "confidence": 0.9, "reason": "다른 이야기"}));
    let j = memory::judge_pending(
        &app,
        &idx(ctx),
        &ctx.paths.vault_root(),
        &runtime,
        &unrelated,
        "sys",
        20,
    )
    .await
    .unwrap();
    let n = save_ready(ctx, 20).await.unwrap();
    (s, j, n)
}

/// 불변식: pending 의 후보는 모두 아직 정하지 않은 것이고, 충돌의 새 쪽도 그렇다.
async fn pending_holds_only_undecided(ctx: &Ctx) -> Value {
    let p = pending(ctx).await.unwrap();
    for c in p["candidates"].as_array().unwrap() {
        let s = c["status"].as_str().unwrap();
        assert!(["candidate", "disputed"].contains(&s), "{c}");
    }
    for c in p["conflicts"].as_array().unwrap() {
        if let Some(id) = c["a"]["ref"].as_str().unwrap().strip_prefix("cand:") {
            let s = state(ctx, id).await;
            assert!(
                s.starts_with("candidate") || s.starts_with("disputed"),
                "{s} {c}"
            );
        }
    }
    p
}

fn in_pending(p: &Value, id: &str) -> bool {
    p["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == id)
        || p["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["a"]["ref"] == format!("cand:{id}"))
}

/// 이미 있는 지식을 만든다. 사람이 확정한 것은 review(confirm), 아니면 루프가 저장. (후보 id, kg 키)
async fn seed(ctx: &Arc<Ctx>, a: RememberArgs, by_person: bool) -> (String, String) {
    let a = RememberArgs {
        source_url: Some("https://example.com/old".into()),
        ..a
    };
    let r = remember(ctx, &a).await.unwrap();
    if by_person {
        review(ctx, &r.id, "confirm").await.unwrap();
    } else {
        let (_, _, n) = tick(ctx, "work").await;
        assert_eq!(n, 1, "seed {a:?}");
    }
    run_kg_sync(ctx, false, false).await.unwrap();
    let c = memory::get_candidate(ctx.app_sqlite().unwrap(), &r.id)
        .await
        .unwrap();
    assert_eq!(c.status, "confirmed", "seed {a:?}");
    let urn = c.urn_id.clone().unwrap();
    let key = idx(ctx)
        .graph
        .read(move |g| {
            g.query_row(
                "SELECT key FROM nodes WHERE json_extract(attrs, '$.urn_id') = ?1",
                [&urn],
                |r| r.get::<_, String>(0),
            )
            .map_err(tting_task_manager_db::db_err)
        })
        .unwrap();
    (r.id, key)
}

/// 새 지식을 그 출처의 길로 넣는다. output 은 보낸 출력에서 뽑는 길(`extract_output_facts`)로. (id, 넣은 직후 상태)
async fn learn(ctx: &Arc<Ctx>, case: usize, origin: &str, a: &RememberArgs) -> (String, String) {
    if origin != "output" {
        let r = remember(
            ctx,
            &RememberArgs {
                origin: Some(origin.into()),
                source_url: Some(format!("https://example.com/new/{case}")),
                ..a.clone()
            },
        )
        .await
        .unwrap();
        return (r.id, r.status);
    }
    let oid = format!("OP{case}");
    app_exec(ctx, &format!("INSERT INTO outputs (id, target, kind, payload, state, idempotency_key, sent_at) VALUES ('{oid}', 'linear', 'linear_comment', '{{\"body\":\"{case}\"}}', 'sent', 'kp{case}', 1765000000000)")).await;
    let mut st = json!({"quote": a.text, "reasoning": "pairwise", "type": a.kind, "title": a.text, "topic": a.topic});
    for (k, v) in [
        ("fact_key", &a.fact_key),
        ("value", &a.value),
        ("phenomenon_at", &a.phenomenon_at),
    ] {
        if let Some(v) = v {
            st[k] = json!(v);
        }
    }
    let (extractor, _) = judge(move |_| json!({"statements": [st.clone()]}));
    let tb = tting_task_manager_knowledge::tbox(ctx).unwrap();
    let n = facts::extract_output_facts(
        ctx.app_sqlite().unwrap(),
        Some(&idx(ctx)),
        &ctx.config(),
        &tb,
        &extractor,
        "sys",
        1,
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!(n, 1, "case {case}: 출력 하나에서 뽑았다");
    match app_text(
        ctx,
        &format!("SELECT (SELECT id || ' ' || status FROM knowledge_candidates WHERE origin_ref = 'output:{oid}')"),
    )
    .await
    {
        Some(r) => {
            let (id, status) = r.split_once(' ').unwrap();
            (id.to_string(), status.to_string())
        }
        // 같은 내용이면 새 행 없이 있던 지식에 합쳐진다
        None => (String::new(), "merged".into()),
    }
}

#[tokio::test]
async fn every_origin_is_saved_without_a_person_and_only_conflicts_wait() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();

    for (case, &(origin, sorted, existing)) in ROWS.iter().enumerate() {
        let want = expect(origin, sorted, existing);
        let key = format!("pw{case}:item.state");
        let new = RememberArgs {
            text: title(case, 0),
            kind: Some("fact".into()),
            topic: Some("pairwise".into()),
            fact_key: Some(key.clone()),
            value: Some(format!("v{case}-new")),
            phenomenon_at: Some("2026-12-10T10:00:00+09:00".into()),
            ..Default::default()
        };
        let old = match existing {
            "none" => None,
            // 같은 내용(같은 종류 · 제목 · fact_key · 값)
            "same_content" => Some(seed(&ctx, new.clone(), false).await),
            "older_fact" => Some(
                seed(
                    &ctx,
                    RememberArgs {
                        text: title(case, 3),
                        value: Some(format!("v{case}-old")),
                        phenomenon_at: Some("2026-12-01T10:00:00+09:00".into()),
                        ..new.clone()
                    },
                    false,
                )
                .await,
            ),
            "person_fact" => Some(
                seed(
                    &ctx,
                    RememberArgs {
                        text: title(case, 3),
                        value: Some(format!("v{case}-person")),
                        phenomenon_at: Some("2026-12-01T10:00:00+09:00".into()),
                        ..new.clone()
                    },
                    true,
                )
                .await,
            ),
            e => unreachable!("{e}"),
        };

        let (id, first) = learn(&ctx, case, origin, &new).await;
        let row = format!("case {case} {origin}/{sorted}/{existing}");
        tick(&ctx, sorted).await;
        let p = pending_holds_only_undecided(&ctx).await;

        match want {
            End::Saved => {
                assert_eq!(state(&ctx, &id).await, "confirmed auto", "{row}");
                assert!(!in_pending(&p, &id), "{row}: 저장한 것은 묻지 않는다");
                let c = memory::get_candidate(ctx.app_sqlite().unwrap(), &id)
                    .await
                    .unwrap();
                // 왕복: 저장한 파일의 머리말에서 넣은 값이 그대로 나온다
                let text = file_of(&ctx, &c);
                let (front, _) = tting_task_manager_vault::fm::split(&text);
                let m = front.map().expect("머리말");
                use tting_task_manager_vault::fm::{get_path_str, get_str};
                assert_eq!(
                    get_str(m, "title").as_deref(),
                    Some(new.text.as_str()),
                    "{row}"
                );
                assert_eq!(
                    get_str(m, "fact_key").as_deref(),
                    Some(key.as_str()),
                    "{row}"
                );
                assert_eq!(get_str(m, "value"), new.value, "{row}");
                assert_eq!(
                    get_path_str(m, &["verified", "by"]).as_deref(),
                    Some(memory::AUTO_VERIFIED_BY),
                    "{row}"
                );
                if existing == "older_fact" {
                    assert!(text.contains("rel: supersedes"), "{row}\n{text}");
                    let o =
                        memory::get_candidate(ctx.app_sqlite().unwrap(), &old.as_ref().unwrap().0)
                            .await
                            .unwrap();
                    assert!(file_of(&ctx, &o).contains("status: deprecated"), "{row}");
                }
            }
            End::Rejected => {
                assert_eq!(state(&ctx, &id).await, "rejected auto", "{row}");
                assert!(!in_pending(&p, &id), "{row}");
                let c = memory::get_candidate(ctx.app_sqlite().unwrap(), &id)
                    .await
                    .unwrap();
                assert!(c.file_path.is_none(), "{row}: 버린 것은 파일이 없다");
                if let Some((oid, _)) = &old {
                    let o = memory::get_candidate(ctx.app_sqlite().unwrap(), oid)
                        .await
                        .unwrap();
                    assert!(
                        !file_of(&ctx, &o).contains("status: deprecated"),
                        "{row}: 있던 지식은 그대로"
                    );
                }
            }
            End::Merged => {
                assert_eq!(first, "merged", "{row}");
                let (oid, _) = old.as_ref().unwrap();
                assert!(id.is_empty() || &id == oid, "{row}: 새 행을 만들지 않는다");
                let sources = app_text(
                    &ctx,
                    &format!("SELECT sources FROM knowledge_candidates WHERE id = '{oid}'"),
                )
                .await
                .unwrap();
                assert!(
                    sources.contains("https://example.com/old"),
                    "{row}: {sources}"
                );
                if origin != "output" {
                    assert!(
                        sources.contains(&format!("https://example.com/new/{case}")),
                        "{row}: {sources}"
                    );
                } else {
                    assert!(
                        sources.contains(&format!("output:OP{case}")),
                        "{row}: {sources}"
                    );
                }
                assert_eq!(state(&ctx, oid).await, "confirmed auto", "{row}");
                assert!(!in_pending(&p, oid), "{row}");
            }
            End::Conflict => {
                assert_eq!(first, "disputed", "{row}");
                assert_eq!(state(&ctx, &id).await, "disputed -", "{row}");
                let (_, bkey) = old.as_ref().unwrap();
                let c = p["conflicts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|c| c["a"]["ref"] == format!("cand:{id}"))
                    .unwrap_or_else(|| panic!("{row}: 충돌로 묻는다 {p}"))
                    .clone();
                assert_eq!(&c["b"]["ref"], bkey, "{row}");
                assert_eq!(c["a"]["value"], json!(new.value), "{row}");
                assert_eq!(c["b"]["value"], json!(format!("v{case}-person")), "{row}");
            }
        }

        // 멱등: 한 번 더 돌려도 가를 것 · 저장할 것이 없고 상태도 그대로다
        let before = state(&ctx, &id).await;
        assert_eq!(tick(&ctx, sorted).await, (0, 0, 0), "{row}");
        assert_eq!(state(&ctx, &id).await, before, "{row}");

        // 충돌은 사람이 고르면 풀린다: 짝수는 저장된 쪽(keep_b), 홀수는 새 쪽(keep_a)
        if want == End::Conflict {
            let chk = pending(&ctx).await.unwrap()["conflicts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["a"]["ref"] == format!("cand:{id}"))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string();
            if case % 2 == 0 {
                resolve(&ctx, &chk, "keep_b").await.unwrap();
                assert_eq!(state(&ctx, &id).await, "rejected human", "{row}");
            } else {
                let r = resolve(&ctx, &chk, "keep_a").await.unwrap();
                assert!(r["file_path"].is_string(), "{row}: {r}");
                assert_eq!(state(&ctx, &id).await, "confirmed human", "{row}");
            }
            run_kg_sync(&ctx, false, false).await.unwrap();
            assert!(
                !in_pending(&pending_holds_only_undecided(&ctx).await, &id),
                "{row}"
            );
        }
    }
}

/// 가르기에서 버린 소식은 2단 판정이 모순이라 해도, 사람이 확정한 지식과 값이 달라도 충돌로 묻지 않고 저장되지도 않는다.
/// 예전에 남은 열린 충돌도 묻지 않고, 골라도 되살리지 않으며, 루프가 닫는다.
#[tokio::test]
async fn news_sorted_out_never_comes_back_as_a_conflict() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    let runtime = ctx.paths.runtime_dir();
    run_kg_sync(&ctx, false, false).await.unwrap();

    // 1) 이미 있는 규칙과 제목이 비슷한 수집 소식 → 2단 의심 쌍. 가르기가 먼저 버리면 판정 모델에 묻지 않는다
    let similar = remember(
        &ctx,
        &RememberArgs {
            text: "금요일 배포 금지 해제".into(),
            kind: Some("rule".into()),
            topic: Some("ops".into()),
            origin: Some("enrich".into()),
            source_url: Some("https://example.com/news/1".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(similar.status, "candidate");
    let pair = format!("a = 'cand:{}' AND b = '{DEPLOY_RULE}'", similar.id);
    assert_eq!(
        app_text(
            &ctx,
            &format!("SELECT (SELECT verdict FROM knowledge_checks WHERE {pair})")
        )
        .await
        .as_deref(),
        Some("pending"),
        "제목이 비슷한 규칙과 2단 의심 쌍이 생긴다"
    );
    memory::sort_relevance(&app, &runtime, &sorter("off_work"), "sys", 20)
        .await
        .unwrap();
    assert_eq!(state(&ctx, &similar.id).await, "rejected auto");
    // 사람이 반려한 후보(가르기를 거치지 않는 출처)의 의심 쌍도 묻지 않는다
    let manual = remember(
        &ctx,
        &RememberArgs {
            text: "금요일 배포 금지 해제한다".into(),
            kind: Some("rule".into()),
            topic: Some("ops".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let manual_pair = format!("a = 'cand:{}' AND b = '{DEPLOY_RULE}'", manual.id);
    assert_eq!(
        app_text(&ctx, &format!("SELECT (SELECT verdict FROM knowledge_checks WHERE {manual_pair} AND state = 'open')"))
            .await
            .as_deref(),
        Some("pending")
    );
    review(&ctx, &manual.id, "reject").await.unwrap();
    let (contradict, asked) =
        judge(|_| json!({"verdict": "contradict", "confidence": 0.95, "reason": "반대 규칙"}));
    memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &runtime,
        &contradict,
        "sys",
        10,
    )
    .await
    .unwrap();
    assert_eq!(
        *asked.calls.lock().unwrap(),
        0,
        "버린 후보는 판정하지 않는다"
    );
    assert_eq!(state(&ctx, &similar.id).await, "rejected auto");
    assert_eq!(state(&ctx, &manual.id).await, "rejected human");
    for id in [&similar.id, &manual.id] {
        let open = app_text(
            &ctx,
            &format!("SELECT (SELECT group_concat(state) FROM knowledge_checks WHERE a = 'cand:{id}' AND state = 'open')"),
        )
        .await;
        assert_eq!(open, None, "버린 후보의 판정은 닫는다");
    }

    // 2) 사람이 확정한 사실과 값이 다른 수집 소식 → 넣을 때 disputed. 가르기가 버리면 충돌도 함께 닫는다
    let (_, _) = seed(
        &ctx,
        RememberArgs {
            text: "주간 지표 메일 발송 요일".into(),
            kind: Some("fact".into()),
            topic: Some("ops".into()),
            fact_key: Some("ops:weekly-mail.day".into()),
            value: Some("monday".into()),
            ..Default::default()
        },
        true,
    )
    .await;
    let clash = remember(
        &ctx,
        &RememberArgs {
            text: "주간 지표 메일은 금요일에 보낸다는 잡담".into(),
            kind: Some("fact".into()),
            topic: Some("ops".into()),
            fact_key: Some("ops:weekly-mail.day".into()),
            value: Some("friday".into()),
            origin: Some("enrich".into()),
            source_url: Some("https://example.com/news/2".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(clash.status, "disputed");
    memory::sort_relevance(&app, &runtime, &sorter("off_work"), "sys", 20)
        .await
        .unwrap();
    assert_eq!(state(&ctx, &clash.id).await, "rejected auto");
    let open_of_clash = format!(
        "SELECT count(*) FROM knowledge_checks WHERE a = 'cand:{}' AND state = 'open'",
        clash.id
    );
    assert_eq!(
        common::app_i64(&ctx, &open_of_clash).await,
        0,
        "버리면서 충돌도 닫는다"
    );
    let p = pending_holds_only_undecided(&ctx).await;
    assert!(!in_pending(&p, &clash.id), "{p}");
    assert!(!in_pending(&p, &similar.id), "{p}");

    // 3) 버린 후보에 열린 충돌이 남아 있어도(고치기 전에 생긴 것) 묻지 않고, 골라도 되살리지 않는다
    let stale = app_text(
        &ctx,
        &format!("SELECT id FROM knowledge_checks WHERE {pair}"),
    )
    .await
    .unwrap();
    let reopen = "verdict = 'contradict', stage = 3, state = 'open', resolved_at = NULL";
    app_exec(
        &ctx,
        &format!("UPDATE knowledge_checks SET {reopen} WHERE id = '{stale}'"),
    )
    .await;
    assert!(
        pending(&ctx).await.unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != stale)
    );
    resolve(&ctx, &stale, "keep_a").await.unwrap();
    assert_eq!(state(&ctx, &similar.id).await, "rejected auto");
    let c = memory::get_candidate(&app, &similar.id).await.unwrap();
    assert!(c.file_path.is_none(), "버린 소식은 저장되지 않는다");
    assert_eq!(save_ready(&ctx, 20).await.unwrap(), 0);

    // 4) 버린 후보에 남은 열린 충돌은 루프가 닫는다 — 지식 상태의 열린 충돌 수가 「확인할 지식」과 같아진다
    app_exec(
        &ctx,
        &format!(
            "UPDATE knowledge_checks SET {reopen} WHERE a = 'cand:{}'",
            clash.id
        ),
    )
    .await;
    assert!(
        memory::close_orphan_conflicts(&app, &idx(&ctx))
            .await
            .unwrap()
            >= 1
    );
    assert_eq!(common::app_i64(&ctx, &open_of_clash).await, 0);
    assert_eq!(
        common::app_i64(
            &ctx,
            "SELECT count(*) FROM knowledge_checks WHERE state = 'open' AND verdict <> 'pending'"
        )
        .await,
        pending(&ctx).await.unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .len() as i64,
    );
    assert_eq!(state(&ctx, &clash.id).await, "rejected auto");
}

/// 업무인지 가르는 지침: 업무 영역의 정책 · 규정 · 일정은 업무이고, 애매하면 업무로 둔다.
#[tokio::test]
async fn the_sorting_prompt_keeps_work_domain_policies() {
    let (t, _job) = common::fixture(CONFIG).await;
    let sys = tting_task_manager_knowledge::relevance_system(&t.ctx).unwrap();
    for rule in [
        "Policies, regulations and schedules within the work domain are work too",
        "personal-data handling standards",
        "security certification audits",
        "deploy·infra notices (planned maintenance, migrations, freezes)",
        "tech all-hands",
        "applying for training support",
        "a colleague's schedule or trip",
        "in-house events and prizes",
        "If you cannot tell whether an item is about work, sort it as `work`.",
    ] {
        assert!(sys.contains(rule), "가르기 지침에 없음: {rule}\n{sys}");
    }
}
