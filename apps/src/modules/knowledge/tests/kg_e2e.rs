//! e2e: fixture vault → kg sync → 임베딩 3단 캐시 → 검색 → CQ-1/2/3 → remember/review → rebuild.
//! `TTING_OS_TEST_PG_URL` 일 때만 돈다 (Postgres 127.0.0.1:55432).

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::chat_models::Engine;
use tting_os_db::Db;
use tting_os_db::sqlx;
use tting_os_knowledge::embed::{self, HashEmbedder};
use tting_os_knowledge::memory::{self, Judge, RememberArgs};
use tting_os_knowledge::queries::{TeamMemoryArgs, TraceArgs};
use tting_os_knowledge::{cq1, kg, meta};
use tting_os_mcp::{ToolCtx, ToolRegistry};
use tting_os_model::{JsonModel, ModelCall, ModelOutput};
use tting_os_runtime::Ctx;
use tting_os_search::fetch::{KgQuery, QualCtx};
use tting_os_testkit::{Pools, TestCtx, copy_dir, repo_root};

const CONFIG: &str = r#"
people:
  - handle: alex
    me: true
vaults:
  work:
    title: window
    default: true
  home:
    title: 개인
    personal: true
"#;

fn fixture_ctx(app: Option<sqlx::PgPool>, kg: Option<sqlx::PgPool>) -> TestCtx {
    let t = TestCtx::new(
        CONFIG,
        Pools {
            app,
            kg,
            ..Default::default()
        },
    );
    copy_dir(
        &repo_root().join("src/modules/vault/tests/fixtures/good"),
        &t.paths().vault_root(),
    );
    t.paths().ensure().unwrap();
    t
}

struct FakeJudge(Value);

#[async_trait]
impl JsonModel for FakeJudge {
    async fn run(&self, _c: ModelCall<'_>) -> AppResult<ModelOutput> {
        Ok(ModelOutput {
            value: self.0.clone(),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn judge(m: impl JsonModel + 'static) -> Judge {
    Judge {
        runner: Arc::new(m),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    }
}

#[tokio::test]
async fn fixture_vault_end_to_end() {
    let Some(kgp) = tting_os_db::testing_db(Db::Kg).await else {
        return;
    };
    let Some(app) = tting_os_db::testing_db(Db::App).await else {
        return;
    };
    let t = fixture_ctx(Some(app.clone()), Some(kgp.clone()));
    let ctx = t.ctx.clone();

    // 1) kg sync
    let rep = tting_os_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    assert!(!rep.skipped);
    assert_eq!(rep.validation_errors, 0, "{rep:?}");
    assert!(rep.concepts >= 10);
    let inferred: Vec<(String, String, String)> =
        sqlx::query_as("SELECT src, dst, rel FROM edges WHERE inferred ORDER BY 1,2,3")
            .fetch_all(&kgp)
            .await
            .unwrap();
    assert!(inferred.contains(&(
        "work/knowledge:ai-tting/cmdk-scope-old.md".into(),
        "work/knowledge:ai-tting/cmdk-scope.md".into(),
        "superseded_by".into()
    )));
    // task-a ↔ task-b ↔ task-c 폐포
    assert!(inferred.contains(&(
        "work/knowledge:work/task-c.md".into(),
        "work/knowledge:work/task-a.md".into(),
        "same_work_as".into()
    )));
    assert!(
        tting_os_knowledge::run_kg_sync(&ctx, false, false)
            .await
            .unwrap()
            .skipped,
        "같은 commit 은 멱등 스킵"
    );
    let tiers: Vec<(String, String)> =
        sqlx::query_as("SELECT key, index_tier FROM nodes WHERE kind='concept' ORDER BY key")
            .fetch_all(&kgp)
            .await
            .unwrap();
    assert!(
        tiers
            .iter()
            .any(|(k, t)| k.ends_with("cmdk-scope-old.md") && t == "warm")
    );
    let hashes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM nodes WHERE kind='concept' AND embed_text_hash IS NOT NULL",
    )
    .fetch_one(&kgp)
    .await
    .unwrap();
    assert_eq!(hashes as usize, rep.concepts);

    // 2) 임베딩 3단 캐시
    let texts = kg::owl2vec_texts(&kgp).await.unwrap();
    let vdir = ctx.paths.vectors_dir();
    let he = HashEmbedder::default();
    let e1 = embed::sync_embeddings(&kgp, &vdir, Some(&he), &texts, false)
        .await
        .unwrap();
    assert!(e1.embedded > 0 && e1.restored == 0);
    let e2 = embed::sync_embeddings(&kgp, &vdir, Some(&he), &texts, false)
        .await
        .unwrap();
    assert_eq!(e2.skipped, e1.targets);
    assert_eq!(e2.api_calls, 0);
    sqlx::query("DELETE FROM kg_embeddings")
        .execute(&kgp)
        .await
        .unwrap();
    let e3 = embed::sync_embeddings(&kgp, &vdir, None, &texts, false)
        .await
        .unwrap();
    assert_eq!(e3.restored, e1.embedded, "스냅샷에서 API 0회 복원");
    assert_eq!(e3.api_calls, 0);

    // 3) 검색: 어휘 + 의미 + 그래프 + 최신성
    let qv = embed::hash_vector("prod 검색 모드는 hybrid");
    let model = he_model();
    let cands = tting_os_search::fetch::kg_candidates(
        &kgp,
        &KgQuery {
            q: "검색 모드",
            qvec: Some((&model, &qv)),
            vaults: None,
            ctx: QualCtx {
                env: Some("prod".into()),
                ..Default::default()
            },
            per_channel: 20,
            all_tiers: false,
            vec_mode: Default::default(),
        },
    )
    .await
    .unwrap();
    let fused = tting_os_search::fuse(cands, Default::default());
    assert_eq!(
        fused[0].candidate.id,
        "work/knowledge:ai-tting/search-env-prod.md",
        "{:#?}",
        fused
            .iter()
            .map(|s| (&s.candidate.id, s.score))
            .collect::<Vec<_>>()
    );
    assert!(fused[0].channels.contains(&"semantic") && fused[0].channels.contains(&"keyword"));
    let out = tting_os_knowledge::hybrid_search(
        &ctx,
        &tting_os_knowledge::SearchReq {
            q: "주식 매매".into(),
            limit: 10,
            semantic: false,
            audience: "team".into(),
            include_app: true,
            ctx: QualCtx::default(),
            surface: "mcp",
            rerank: None,
        },
    )
    .await
    .unwrap();
    assert!(
        out.items
            .iter()
            .all(|s| !s.candidate.id.starts_with("home/")),
        "team 은 개인 vault 차단"
    );
    let out = tting_os_knowledge::hybrid_search(
        &ctx,
        &tting_os_knowledge::SearchReq {
            q: "주식 매매".into(),
            limit: 10,
            semantic: false,
            audience: "personal".into(),
            include_app: false,
            ctx: QualCtx::default(),
            surface: "cmdk",
            rerank: None,
        },
    )
    .await
    .unwrap();
    assert!(
        out.items
            .iter()
            .any(|s| s.candidate.id.starts_with("home/"))
    );
    let logged: i64 = sqlx::query_scalar("SELECT count(*) FROM search_log")
        .fetch_one(&app)
        .await
        .unwrap();
    assert_eq!(logged, 2);
    let misses =
        tting_os_knowledge::search_log::misses(&app, Utc::now() - chrono::Duration::days(1), 10)
            .await
            .unwrap();
    assert!(
        misses
            .iter()
            .any(|m| m.query == "주식 매매" && m.surface == "mcp")
    );

    // 4) CQ-3 계보 + as_of
    let t = tting_os_knowledge::trace(
        &ctx,
        &TraceArgs {
            query: Some("⌘K Search 개인 vault 제외".into()),
            ..Default::default()
        },
        "team",
    )
    .await
    .unwrap();
    let keys: Vec<&str> = t["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        vec![
            "work/knowledge:ai-tting/cmdk-scope-old.md",
            "work/knowledge:ai-tting/cmdk-scope.md"
        ]
    );
    assert_eq!(
        t["timeline"][1]["supersedes"][0],
        "work/knowledge:ai-tting/cmdk-scope-old.md"
    );
    assert!(
        t["lineage_edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["rel"] == "superseded_by" && e["inferred"] == true)
    );
    let t = tting_os_knowledge::trace(
        &ctx,
        &TraceArgs {
            query: Some("unv:decision:a1b2c3d4e5f6".into()),
            as_of: Some("2026-11-15T00:00:00+09:00".into()),
            ..Default::default()
        },
        "team",
    )
    .await
    .unwrap();
    assert_eq!(t["timeline"].as_array().unwrap().len(), 1);
    let t = tting_os_knowledge::trace(
        &ctx,
        &TraceArgs {
            node_key: Some("work/knowledge:work/task-a.md".into()),
            ..Default::default()
        },
        "team",
    )
    .await
    .unwrap();
    assert_eq!(t["timeline"].as_array().unwrap().len(), 3);

    // 5) CQ-2 팀 기억: qualifiers 공존 · env 필터 · audience 차단
    let m = tting_os_knowledge::team_memory(
        &ctx,
        &TeamMemoryArgs {
            topic: Some("ai-tting".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let ck = |v: &Value, k: &str| {
        v.as_array()
            .unwrap()
            .iter()
            .any(|x| x["key"].as_str().unwrap().ends_with(k))
    };
    assert!(
        ck(&m["confirmed"], "search-env-alpha.md") && ck(&m["confirmed"], "search-env-prod.md")
    );
    assert!(
        m["confirmed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x.get("scoped_coexist_with").is_some())
    );
    assert!(!ck(&m["confirmed"], "cmdk-scope-old.md"), "deprecated 제외");
    assert!(
        !ck(&m["confirmed"], "stock-rule.md"),
        "team 은 개인 vault 차단"
    );
    assert!(ck(&m["confirmed"], "deploy-rule.md"), "pinned 는 항상");
    let m = tting_os_knowledge::team_memory(
        &ctx,
        &TeamMemoryArgs {
            topic: Some("ai-tting".into()),
            env: Some("prod".into()),
            audience: Some("personal".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        !ck(&m["confirmed"], "search-env-alpha.md") && ck(&m["confirmed"], "search-env-prod.md")
    );
    assert!(ck(&m["confirmed"], "stock-rule.md"));
    assert_eq!(m["schema_version"], "1.0");

    // 6) CQ-1
    sqlx::query("INSERT INTO items (id, kind, title, body, source, source_id, url, status, meta, workspace) VALUES ('T1','task','광고그룹 캐시 TTL 줄이기','', 'app','T1', NULL, 'in_progress', '{\"repo\":\"ads-genisys\"}', 'default')")
        .execute(&app)
        .await
        .unwrap();
    let d = cq1::WorkDraft {
        title: "ADSDATA-830 캐시 TTL".into(),
        repo: Some("ads-genisys".into()),
        ..Default::default()
    };
    let r = tting_os_knowledge::check_duplicate(&ctx, &d, "team")
        .await
        .unwrap();
    assert_eq!(r.verdict, cq1::Verdict::Duplicate, "{r:#?}");
    assert_eq!(r.matches[0].id, "work/knowledge:work/task-b.md");
    let d = cq1::WorkDraft {
        title: "완전히 새로운 일: 결제 대시보드".into(),
        ..Default::default()
    };
    assert_eq!(
        tting_os_knowledge::check_duplicate(&ctx, &d, "team")
            .await
            .unwrap()
            .verdict,
        cq1::Verdict::New
    );

    // 7) 건강검진
    let h = tting_os_knowledge::health(&ctx).await.unwrap();
    for p in [
        "/accuracy/validation_errors",
        "/accuracy/validation_warnings",
        "/accuracy/open_conflicts",
        "/completeness/total_concepts",
        "/completeness/urn_id_fill_rate",
        "/completeness/time_axis_fill_rate",
        "/completeness/qualifiers_fill_rate",
        "/completeness/orphan_node_rate",
        "/completeness/embedding_coverage_rate",
        "/timeliness/stale_concepts",
        "/timeliness/tiers/hot",
        "/timeliness/tiers/warm",
        "/timeliness/tiers/cold",
        "/checked_at",
    ] {
        assert!(h.pointer(p).is_some(), "{p}");
    }
    assert_eq!(h["completeness"]["urn_id_fill_rate"], 1.0);

    // 8) remember → 1단 자동 대체 · 공존 → review confirm → OKF 파일 → kg sync
    let a = RememberArgs {
        text: "prod 검색 모드는 semantic 으로 바꿨다".into(),
        kind: Some("fact".into()),
        topic: Some("ai-tting".into()),
        fact_key: Some("ai-tting:search.mode".into()),
        value: Some("semantic".into()),
        qualifiers: Some(json!({"env": "prod"})),
        phenomenon_at: Some("2026-12-10T10:00:00+09:00".into()),
        source_url: Some("https://linear.app/x/issue/ADSDATA-900".into()),
        quote: Some("prod 는 semantic".into()),
        ..Default::default()
    };
    let r = tting_os_knowledge::remember(&ctx, &a).await.unwrap();
    assert_eq!(r.status, "candidate");
    assert!(
        r.stage1
            .iter()
            .any(|s| s == "supersede:work/knowledge:ai-tting/search-env-prod.md"),
        "{:?}",
        r.stage1
    );
    assert!(
        r.stage1.iter().any(|s| s.starts_with("scoped_coexist:")),
        "{:?}",
        r.stage1
    );
    let again = tting_os_knowledge::remember(&ctx, &a).await.unwrap();
    assert_eq!(again.status, "merged");
    let p = memory::pending(&app).await.unwrap();
    assert!(
        p["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == r.id.as_str())
    );
    let rv = tting_os_knowledge::review(&ctx, &r.id, "confirm")
        .await
        .unwrap();
    let fpath = rv.file_path.clone().unwrap();
    let text = std::fs::read_to_string(ctx.paths.vault_root().join(&fpath)).unwrap();
    assert!(
        text.contains("urn_id: unv:fact:")
            && text.contains("verified:")
            && text.contains("human:alex")
            && text.contains("rel: supersedes")
    );
    let old = std::fs::read_to_string(
        ctx.paths
            .vault_root()
            .join("work/knowledge/ai-tting/search-env-prod.md"),
    )
    .unwrap();
    assert!(old.contains("status: deprecated"));
    let report = tting_os_vault::okf::check_vault(
        &ctx.paths.vault_root().join("work"),
        "work",
        tting_os_base::time::today_kst(),
    );
    assert!(report.ok, "확정 후에도 OKF 검사 통과: {:#?}", report.errors);
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM nodes WHERE fact_key = 'ai-tting:search.mode' AND status = 'stable'",
    )
    .fetch_one(&kgp)
    .await
    .unwrap();
    assert_eq!(n, 2, "alpha + 새 prod (옛 prod 는 deprecated)");
    assert!(meta::read_lines(&meta::judgments_path(&ctx.paths.runtime_dir())).len() >= 2);

    // 9) 사람 확정 지식 보호 → 3단 → resolve
    let r = tting_os_knowledge::remember(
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
    assert_eq!(r.status, "disputed");
    let p = memory::pending(&app).await.unwrap();
    let chk = p["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["a"] == format!("cand:{}", r.id))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    tting_os_knowledge::resolve(&ctx, &chk, "keep_b")
        .await
        .unwrap();
    assert_eq!(
        memory::get_candidate(&app, &r.id).await.unwrap().status,
        "rejected"
    );

    // 10) 2단 판정 (가짜 모델): 결정 vs 결정 모순 → 3단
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
    let fake = judge(FakeJudge(
        json!({"verdict": "contradict", "confidence": 0.9, "reason": "반대 결정"}),
    ));
    let n = memory::judge_pending(
        &app,
        &kgp,
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        &fake,
        "sys",
        10,
    )
    .await
    .unwrap();
    assert!(n >= 1);
    assert_eq!(
        memory::get_candidate(&app, &r.id).await.unwrap().status,
        "disputed"
    );
    let open3: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_checks WHERE a = $1 AND stage = 3 AND state = 'open'",
    )
    .bind(format!("cand:{}", r.id))
    .fetch_one(&app)
    .await
    .unwrap();
    assert_eq!(open3, 1);

    // 11) 출력 사실 추출 (1분 루프 몫)
    sqlx::query("INSERT INTO outputs (id, target, kind, payload, state, idempotency_key, sent_at) VALUES ('O1','linear','linear_comment','{\"body\":\"배포는 화요일에만 한다\"}','sent','k1', now())")
        .execute(&app)
        .await
        .unwrap();
    let tb = tting_os_knowledge::tbox(&ctx).unwrap();
    let ex = judge(FakeJudge(
        json!({"statements": [{"quote": "배포는 화요일에만 한다", "reasoning": "팀 규칙", "type": "rule", "title": "배포는 화요일에만 한다"}]}),
    ));
    let n = tting_os_knowledge::facts::extract_output_facts(
        &app,
        Some(&kgp),
        &ctx.config(),
        &tb,
        &ex,
        "sys",
        5,
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!(n, 1);
    let fa: Option<chrono::DateTime<Utc>> =
        sqlx::query_scalar("SELECT facts_at FROM outputs WHERE id = 'O1'")
            .fetch_one(&app)
            .await
            .unwrap();
    assert!(fa.is_some());
    let origin: String = sqlx::query_scalar(
        "SELECT origin FROM knowledge_candidates WHERE origin_ref = 'output:O1'",
    )
    .fetch_one(&app)
    .await
    .unwrap();
    assert_eq!(origin, "output");

    // 12) reaccumulate · export-meta · rebuild (새 kg DB, API 0회)
    std::fs::write(
        ctx.paths.vault_root().join("work/knowledge/work/meeting-816.md"),
        "---\ntype: episode\nid: meeting-816\nurn_id: unv:episode:816816816816\ntitle: ADSDATA-816 회의\ntime:\n  phenomenon_at: \"2026-12-08T10:00:00+09:00\"\n---\n\n회의.\n",
    )
    .unwrap();
    tting_os_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let rr = tting_os_knowledge::reaccumulate(&ctx).await.unwrap();
    assert!(
        rr["reaccumulate"]["issue_key_edges"].as_u64().unwrap() >= 1,
        "{rr}"
    );
    let df: i64 = sqlx::query_scalar("SELECT count(*) FROM edges WHERE origin = 'reaccumulate' AND rel = 'derived_from' AND src = 'work/knowledge:ai-tting/cmdk-scope.md' AND dst = 'work/knowledge:work/meeting-816.md'").fetch_one(&kgp).await.unwrap();
    assert_eq!(df, 1);
    assert!(
        rr["reaccumulate"]["supersede_edges"].as_u64().unwrap() >= 2,
        "{rr}"
    );
    let re1: i64 = sqlx::query_scalar("SELECT count(*) FROM edges WHERE origin = 'reaccumulate'")
        .fetch_one(&kgp)
        .await
        .unwrap();
    assert!(meta::entity_links_path(&ctx.paths.runtime_dir()).exists());
    let Some(kg2) = tting_os_db::testing_db(Db::Kg).await else {
        return;
    };
    let ctx2 = Ctx::for_test(
        ctx.paths.clone(),
        tting_os_config::parse(CONFIG).unwrap(),
        Some(app.clone()),
        None,
        Some(kg2.clone()),
        Default::default(),
    );
    let rb = tting_os_knowledge::rebuild(&ctx2).await.unwrap();
    assert!(rb["embed"]["restored"].as_u64().unwrap() > 0, "{rb}");
    assert_eq!(rb["embed"]["api_calls"], 0);
    let re: i64 = sqlx::query_scalar("SELECT count(*) FROM edges WHERE origin = 'reaccumulate'")
        .fetch_one(&kg2)
        .await
        .unwrap();
    assert_eq!(re, re1);
    assert!(re1 >= 1);

    // 13) 실제 skills/ 로 도구 등록 + 호출
    let mut reg = ToolRegistry::new("tting-os", &["app-sessions/app-mcp-tools-knowledge"]);
    tting_os_knowledge::tools(ctx.clone(), &mut reg).unwrap();
    let mut names = reg.names();
    names.sort();
    assert_eq!(
        names,
        vec![
            "check_duplicate_work",
            "get_team_memory",
            "memory_health",
            "remember",
            "resolve_conflict",
            "review_knowledge",
            "search_knowledge",
            "trace_history"
        ]
    );
    let out = reg
        .call("memory_health", json!({}), ToolCtx::default())
        .await
        .unwrap();
    assert!(
        out.result["completeness"]["total_concepts"]
            .as_i64()
            .unwrap()
            > 0
    );
    let out = reg
        .call(
            "search_knowledge",
            json!({"query": "배포 규칙", "semantic": false}),
            ToolCtx::default(),
        )
        .await
        .unwrap();
    assert!(
        out.result["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["key"].as_str().unwrap().ends_with("deploy-rule.md"))
    );

    // 14) RPC 이름
    let rpc = tting_os_knowledge::rpc(ctx.clone());
    for m in [
        "knowledge.search",
        "knowledge.graph",
        "knowledge.node",
        "knowledge.health",
        "knowledge.refresh",
        "knowledge.check_duplicate",
        "knowledge.pending",
        "knowledge.review",
        "knowledge.resolve",
        "settings.kg",
        "settings.set_kg",
        "settings.test_neo4j",
        "settings.sync_neo4j",
        "kg.rebuild",
    ] {
        assert!(rpc.names().contains(&m), "RPC {m}");
    }
    let g = rpc.call("knowledge.graph", json!({})).await.unwrap();
    assert!(
        !g["nodes"].as_array().unwrap().is_empty() && !g["clusters"].as_array().unwrap().is_empty()
    );
    let n = rpc
        .call(
            "knowledge.node",
            json!({"key": "work/knowledge:ai-tting/cmdk-scope.md"}),
        )
        .await
        .unwrap();
    assert!(n["node"]["body"].as_str().unwrap().contains("개인 vault"));
    assert!(!n["sources"].as_array().unwrap().is_empty());
    let s = rpc
        .call("knowledge.search", json!({"q": "배포", "semantic": false}))
        .await
        .unwrap();
    assert!(!s["items"].as_array().unwrap().is_empty());
}

fn he_model() -> String {
    use tting_os_knowledge::embed::Embedder;
    HashEmbedder::default().model_key()
}
