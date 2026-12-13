//! 실환경 확인 (기본은 건너뜀).
//! - `TTING_OS_LIVE_EMBED_URL=<라우터 /v1/embeddings 주소>`: 그 라우터로 fixture vault → kg sync → 임베딩 →
//!   시맨틱 검색 → CQ-1 벡터 채널.
//! - `TTING_OS_LIVE_MODEL=1`: `claude-haiku-5-5` 로 2단 충돌 판정 1회 + 커뮤니티 요약 1회.
//!
//! 둘 다 `TTING_OS_TEST_PG_URL` 이 필요하다.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_config::Paths;
use tting_os_db::Db;
use tting_os_db::sqlx;
use tting_os_knowledge::memory::{Judge, RememberArgs};
use tting_os_runtime::Ctx;
use tting_os_search::fetch::QualCtx;
use tting_os_testkit::{copy_dir, repo_root};

fn ctx_with(
    tmp: &Path,
    config: &str,
    app: Option<sqlx::PgPool>,
    kgp: Option<sqlx::PgPool>,
) -> Arc<Ctx> {
    let ws = tmp.join("ws");
    copy_dir(
        &repo_root().join("src/modules/vault/tests/fixtures/good"),
        &ws.join("vault"),
    );
    let paths = Paths {
        home: ws,
        apps_home: repo_root(),
    };
    paths.ensure().unwrap();
    Ctx::for_test(
        paths,
        tting_os_config::parse(config).unwrap(),
        app,
        None,
        kgp,
    )
}

#[tokio::test]
async fn live_router_embedding_end_to_end() {
    let Ok(router_url) = std::env::var("TTING_OS_LIVE_EMBED_URL") else {
        return;
    };
    let (Some(kgp), Some(app)) = (
        tting_os_db::testing_db(Db::Kg).await,
        tting_os_db::testing_db(Db::App).await,
    ) else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let ctx = ctx_with(
        tmp.path(),
        &format!(
            "people:\n  - {{handle: alex, me: true}}\nvaults:\n  work: {{title: window, default: true}}\n  home: {{title: 개인, personal: true}}\nembeddings:\n  router_url: {router_url}\n"
        ),
        Some(app.clone()),
        Some(kgp.clone()),
    );
    let t = std::time::Instant::now();
    let rep = tting_os_knowledge::run_kg_sync(&ctx, true, false)
        .await
        .unwrap();
    let emb = rep.embed.clone().unwrap();
    eprintln!(
        "[live-embed] sync concepts={} embed={:?} in {:.1}s",
        rep.concepts,
        emb,
        t.elapsed().as_secs_f64()
    );
    assert!(emb.model.is_some());
    assert!(emb.embedded > 0 && emb.missed == 0);
    let dim: i32 =
        sqlx::query_scalar("SELECT vector_dims(vector::vector) FROM kg_embeddings LIMIT 1")
            .fetch_one(&kgp)
            .await
            .unwrap();
    assert_eq!(dim, 1024);
    // 시맨틱 검색: 낱말이 겹치지 않는 질의도 의미로 찾는다
    for q in [
        "운영 환경에서 검색은 어떤 방식이야",
        "개인 금고 글 검색 제외 결정",
    ] {
        let t = std::time::Instant::now();
        let out = tting_os_knowledge::hybrid_search(
            &ctx,
            &tting_os_knowledge::SearchReq {
                q: q.into(),
                limit: 5,
                semantic: true,
                audience: "personal".into(),
                ctx: QualCtx::default(),
                surface: "eval",
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let top: Vec<String> = out
            .items
            .iter()
            .take(3)
            .map(|s| format!("{} [{}]", s.candidate.title, s.channels.join("+")))
            .collect();
        eprintln!(
            "[live-embed] q={q:?} semantic={} {:.0}ms top={top:?}",
            out.semantic,
            t.elapsed().as_secs_f64() * 1000.0
        );
        assert!(out.semantic);
        assert!(out.items.iter().any(|s| s.channels.contains(&"semantic")));
    }
    // CQ-1 + 벡터 채널
    let d = tting_os_knowledge::cq1::WorkDraft {
        title: "광고그룹 캐시 성능 개선 작업".into(),
        ..Default::default()
    };
    let t = std::time::Instant::now();
    let r = tting_os_knowledge::check_duplicate(&ctx, &d, "personal")
        .await
        .unwrap();
    eprintln!(
        "[live-embed] CQ-1 {:.0}ms semantic={} verdict={:?} needs_llm={} top={:?}",
        t.elapsed().as_secs_f64() * 1000.0,
        r.semantic,
        r.verdict,
        r.needs_llm_judge,
        r.matches
            .iter()
            .take(3)
            .map(|m| (
                m.title.clone(),
                m.score,
                m.channels.get("semantic").copied()
            ))
            .collect::<Vec<_>>()
    );
    assert!(r.semantic, "실시간 임베딩이 붙어야 한다");
    assert!(
        r.matches
            .iter()
            .any(|m| m.channels.contains_key("semantic"))
    );
    // 모호 구간이면 4지선다 토너먼트 (실제 모델은 TTING_OS_LIVE_MODEL=1 일 때만)
    if r.needs_llm_judge && std::env::var("TTING_OS_LIVE_MODEL").ok().as_deref() == Some("1") {
        let j = Live {
            model: "claude-haiku-5-5".into(),
            cost: Mutex::new(0.0),
            calls: Mutex::new(0),
        };
        let sys = ctx
            .skills
            .get()
            .require_section(tting_os_knowledge::dupjudge::SKILL, "system")
            .unwrap()
            .to_string();
        let t = std::time::Instant::now();
        let jd = tting_os_knowledge::dupjudge::tournament(&j, &sys, &d, r, Duration::from_secs(60))
            .await;
        eprintln!(
            "[live-model] CQ-1 tournament {:.1}s judged={} verdict={:?} relation={:?} champion={:?} conf={:?} reason={:?} cost_usd={:.5}",
            t.elapsed().as_secs_f64(),
            jd.judged,
            jd.verdict,
            jd.relation,
            jd.champion.as_ref().map(|m| &m.title),
            jd.confidence,
            jd.reason,
            j.cost.lock().unwrap()
        );
        assert!(jd.judged, "{:?}", jd.error);
    }
}

/// 실제 모델 호출 + 비용 기록.
struct Live {
    model: String,
    cost: Mutex<f64>,
    calls: Mutex<usize>,
}

#[async_trait]
impl Judge for Live {
    async fn judge(&self, system: &str, input: &str, schema: &Value) -> AppResult<Value> {
        let out = tting_os_model::run_json(tting_os_model::ModelCall {
            model: &self.model,
            system,
            input,
            schema,
            timeout: Duration::from_secs(180),
        })
        .await?;
        *self.cost.lock().unwrap() += out.cost_usd;
        *self.calls.lock().unwrap() += 1;
        Ok(out.value)
    }
}

#[tokio::test]
async fn live_haiku_conflict_gate_and_community() {
    if std::env::var("TTING_OS_LIVE_MODEL").ok().as_deref() != Some("1") {
        return;
    }
    let (Some(kgp), Some(app)) = (
        tting_os_db::testing_db(Db::Kg).await,
        tting_os_db::testing_db(Db::App).await,
    ) else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let ctx = ctx_with(
        tmp.path(),
        "people:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n  home: {title: 개인, personal: true}\nknowledge:\n  community: {max_summaries: 1}\n",
        Some(app.clone()),
        Some(kgp.clone()),
    );
    tting_os_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let j = Live {
        model: "claude-haiku-5-5".into(),
        cost: Mutex::new(0.0),
        calls: Mutex::new(0),
    };

    // 2단 충돌 판정: 확정 결정과 반대되는 후보
    let r = tting_os_knowledge::remember(
        &ctx,
        &RememberArgs {
            text: "⌘K Search 개인 vault 포함".into(),
            kind: Some("decision".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_checks WHERE a = $1 AND stage = 2 AND verdict = 'pending'",
    )
    .bind(format!("cand:{}", r.id))
    .fetch_one(&app)
    .await
    .unwrap();
    assert!(pending >= 1, "2단 의심 쌍이 있어야 한다");
    let sys = tting_os_knowledge::conflict_system(&ctx).unwrap();
    let n = tting_os_knowledge::memory::judge_pending(
        &app,
        &kgp,
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        &j,
        &sys,
        1,
    )
    .await
    .unwrap();
    assert_eq!(n, 1);
    let (v, stage, conf, reason): (String, i32, Option<f32>, Option<String>) = sqlx::query_as("SELECT verdict, stage, confidence, reason FROM knowledge_checks WHERE a = $1 AND verdict <> 'pending' ORDER BY created_at LIMIT 1").bind(format!("cand:{}", r.id)).fetch_one(&app).await.unwrap();
    eprintln!(
        "[live-model] conflict gate: verdict={v} stage={stage} confidence={conf:?} reason={reason:?}"
    );
    assert!(["contradict", "supersede", "scoped_coexist", "unrelated"].contains(&v.as_str()));

    // 커뮤니티 요약 1건
    let c = tting_os_knowledge::communities(&ctx, &j).await.unwrap();
    eprintln!("[live-model] communities: {}", c["communities"]);
    let f = std::fs::read_dir(ctx.paths.vault_root().join("work/knowledge/community"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name() != "index.md")
        .unwrap();
    let text = std::fs::read_to_string(f.path()).unwrap();
    eprintln!(
        "[live-model] community file:\n{}",
        text.lines()
            .filter(|l| l.starts_with("title:")
                || l.starts_with("description:")
                || l.starts_with("  size:"))
            .take(4)
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(c["communities"]["summarized"], 1);
    eprintln!(
        "[live-model] calls={} cost_usd={:.5}",
        j.calls.lock().unwrap(),
        j.cost.lock().unwrap()
    );
}
