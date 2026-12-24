//! e2e: fixture vault → kg sync(graph.sqlite) → 임베딩 캐시 → 검색 → CQ-1/2/3 → remember/review → rebuild.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_index::index_set;
use tting_task_manager_knowledge::embed::{self, HashEmbedder};
use tting_task_manager_knowledge::fetch::KgQuery;
use tting_task_manager_knowledge::memory::{self, Judge, RememberArgs};
use tting_task_manager_knowledge::queries::{TeamMemoryArgs, TraceArgs};
use tting_task_manager_knowledge::{cq1, kg, meta, nodes};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_search::fetch::QualCtx;

use common::{app_exec, app_i64, app_text, graph_i64, idx};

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
    let (t, job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();

    // 1) kg sync
    let rep = tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    assert!(!rep.skipped);
    assert_eq!(rep.validation_errors, 0, "{rep:?}");
    assert!(rep.concepts >= 10);
    let inferred: Vec<(String, String, String)> = nodes::edges(&idx(&ctx).graph, &[])
        .unwrap()
        .into_iter()
        .filter(|e| e.inferred)
        .map(|e| (e.src, e.dst, e.rel))
        .collect();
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
        tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
            .await
            .unwrap()
            .skipped,
        "같은 commit 은 멱등 스킵"
    );
    let concepts = nodes::of_kind(&idx(&ctx).graph, "concept").unwrap();
    assert!(
        concepts
            .iter()
            .any(|n| n.key.ends_with("cmdk-scope-old.md") && n.index_tier == "warm")
    );
    let hashes = concepts
        .iter()
        .filter(|n| n.embed_text_hash.is_some())
        .count();
    assert_eq!(hashes, rep.concepts);

    // 2) 임베딩 캐시: 처음엔 임베딩, 다음엔 캐시, 색인을 새로 만들어도 캐시에서 (API 0회)
    let set = index_set(&ctx).unwrap();
    let texts = kg::owl2vec_texts(&idx(&ctx).graph).unwrap();
    let he = HashEmbedder::default();
    let e1 = embed::sync_embeddings(&set, &idx(&ctx), Some(&he), &texts, false)
        .await
        .unwrap();
    assert!(e1.embedded > 0 && e1.cached == 0, "{e1:?}");
    assert!(!idx(&ctx).vectors.is_empty());
    let e2 = embed::sync_embeddings(&set, &idx(&ctx), Some(&he), &texts, false)
        .await
        .unwrap();
    assert_eq!(e2.cached, e1.targets);
    assert_eq!(e2.api_calls, 0);
    job.rebuild().await.unwrap();
    assert!(idx(&ctx).vectors.is_empty(), "새 색인에는 kg 가 없다");
    tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let texts = kg::owl2vec_texts(&idx(&ctx).graph).unwrap();
    let e3 = embed::sync_embeddings(&set, &idx(&ctx), None, &texts, false)
        .await
        .unwrap();
    assert_eq!(e3.cached, e1.embedded, "캐시에서 API 0회 복원");
    assert_eq!(e3.api_calls, 0);

    // 3) 검색: 어휘 + 의미 + 그래프 + 최신성
    let qv = embed::hash_vector("prod 검색 모드는 hybrid");
    let model = common::model();
    let cands = tting_task_manager_knowledge::fetch::kg_candidates(
        &idx(&ctx),
        &KgQuery {
            q: "검색 모드",
            qvec: Some((&model, &qv)),
            vaults: None,
            ctx: QualCtx {
                env: Some("prod".into()),
                ..Default::default()
            },
            per_channel: 20,
        },
    )
    .unwrap();
    let fused = tting_task_manager_search::fuse(cands, Default::default());
    let pos = |k: &str| {
        fused
            .iter()
            .position(|s| s.candidate.id.ends_with(k))
            .unwrap()
    };
    // 낱말이 같은 alpha 보다 prod 맥락 · 뜻이 맞는 prod 가 위. 더 최근의 ⌘K 결정과는 최신성 차이로 다툰다.
    assert!(
        pos("search-env-prod.md") < 2 && pos("search-env-prod.md") < pos("search-env-alpha.md"),
        "{:#?}",
        fused
            .iter()
            .map(|s| (&s.candidate.id, s.score, s.candidate.ranks))
            .collect::<Vec<_>>()
    );
    let prod = &fused[pos("search-env-prod.md")];
    assert!(prod.channels.contains(&"semantic") && prod.channels.contains(&"keyword"));
    assert_eq!(prod.candidate.ranks.semantic, Some(1));
    let out = tting_task_manager_knowledge::hybrid_search(
        &ctx,
        &tting_task_manager_knowledge::SearchReq {
            q: "주식 매매".into(),
            limit: 10,
            semantic: false,
            audience: "team".into(),
            include_app: true,
            ctx: QualCtx::default(),
            surface: "mcp",
            rerank: None,
            quiet: false,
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
    let out = tting_task_manager_knowledge::hybrid_search(
        &ctx,
        &tting_task_manager_knowledge::SearchReq {
            q: "주식 매매".into(),
            limit: 10,
            semantic: false,
            audience: "personal".into(),
            include_app: false,
            ctx: QualCtx::default(),
            surface: "cmdk",
            rerank: None,
            quiet: false,
        },
    )
    .await
    .unwrap();
    assert!(
        out.items
            .iter()
            .any(|s| s.candidate.id.starts_with("home/"))
    );
    let logged = app_i64(&ctx, "SELECT count(*) FROM search_log").await;
    assert_eq!(logged, 2);
    let misses = tting_task_manager_knowledge::search_log::misses(
        &app,
        Utc::now() - chrono::Duration::days(1),
        10,
    )
    .await
    .unwrap();
    assert!(
        misses
            .iter()
            .any(|m| m.query == "주식 매매" && m.surface == "mcp")
    );

    // 4) CQ-3 계보 + as_of
    let t = tting_task_manager_knowledge::trace(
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
    let t = tting_task_manager_knowledge::trace(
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
    let t = tting_task_manager_knowledge::trace(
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
    let m = tting_task_manager_knowledge::team_memory(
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
    let m = tting_task_manager_knowledge::team_memory(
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
    app_exec(&ctx, "INSERT INTO items (id, kind, title, body, source, source_id, url, status, meta, workspace) VALUES ('T1','task','광고그룹 캐시 TTL 줄이기','', 'app','T1', NULL, 'in_progress', '{\"repo\":\"ads-genisys\"}', 'default')").await;
    let d = cq1::WorkDraft {
        title: "ADSDATA-830 캐시 TTL".into(),
        repo: Some("ads-genisys".into()),
        ..Default::default()
    };
    let r = tting_task_manager_knowledge::check_duplicate(&ctx, &d, "team")
        .await
        .unwrap();
    assert_eq!(r.verdict, cq1::Verdict::Duplicate, "{r:#?}");
    assert_eq!(r.matches[0].id, "work/knowledge:work/task-b.md");
    let d = cq1::WorkDraft {
        title: "완전히 새로운 일: 결제 대시보드".into(),
        ..Default::default()
    };
    assert_eq!(
        tting_task_manager_knowledge::check_duplicate(&ctx, &d, "team")
            .await
            .unwrap()
            .verdict,
        cq1::Verdict::New
    );

    // 7) 건강검진
    let h = tting_task_manager_knowledge::health(&ctx).await.unwrap();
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
    let r = tting_task_manager_knowledge::remember(&ctx, &a)
        .await
        .unwrap();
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
    let again = tting_task_manager_knowledge::remember(&ctx, &a)
        .await
        .unwrap();
    assert_eq!(again.status, "merged");
    let p = tting_task_manager_knowledge::pending(&ctx).await.unwrap();
    assert!(
        p["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == r.id.as_str())
    );
    let rv = tting_task_manager_knowledge::review(&ctx, &r.id, "confirm")
        .await
        .unwrap();
    let fpath = rv.file_path.clone().unwrap();
    let text = std::fs::read_to_string(ctx.paths.vault_root().join(&fpath)).unwrap();
    assert!(
        text.contains("urn_id: unv:fact:")
            && text.contains("verified:")
            && text.contains("human:alex")
            && text.contains("rel: supersedes")
            && text.contains("ADSDATA-900"),
        "{text}"
    );
    assert!(
        fpath.starts_with("work/knowledge/ai-tting/"),
        "앞의 진술과 같은 폴더: {fpath}"
    );
    let old = std::fs::read_to_string(
        ctx.paths
            .vault_root()
            .join("work/knowledge/ai-tting/search-env-prod.md"),
    )
    .unwrap();
    assert!(old.contains("status: deprecated"));
    let report = tting_task_manager_vault::okf::check_vault(
        &ctx.paths.vault_root().join("work"),
        "work",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(report.ok, "확정 후에도 OKF 검사 통과: {:#?}", report.errors);
    let n = nodes::of_kind(&idx(&ctx).graph, "concept")
        .unwrap()
        .into_iter()
        .filter(|n| {
            n.fact_key.as_deref() == Some("ai-tting:search.mode")
                && n.status.as_deref() == Some("stable")
        })
        .count();
    assert_eq!(n, 2, "alpha + 새 prod (옛 prod 는 deprecated)");
    assert!(!meta::read_lines(&meta::judgments_path(&ctx.paths.runtime_dir())).is_empty());

    // 9) 사람 확정 지식 보호 → 3단 → resolve
    let r = tting_task_manager_knowledge::remember(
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
    assert_eq!(r.status, "candidate");
    assert!(r.stage1.iter().any(|s| s.starts_with("human_protected:")));
    let replace = judge(FakeJudge(
        json!({"verdict": "supersede", "confidence": 0.9, "reason": "검색 범위를 바꾼다"}),
    ));
    memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        &replace,
        "sys",
        10,
    )
    .await
    .unwrap();
    let p = tting_task_manager_knowledge::pending(&ctx).await.unwrap();
    let chk = p["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["a"]["ref"] == format!("cand:{}", r.id))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    tting_task_manager_knowledge::resolve(&ctx, &chk, "keep_b")
        .await
        .unwrap();
    assert_eq!(
        memory::get_candidate(&app, &r.id).await.unwrap().status,
        "rejected"
    );

    // 10) 2단 판정 (가짜 모델): 결정 vs 결정 모순 → 3단
    let r = tting_task_manager_knowledge::remember(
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
        &idx(&ctx),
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
    let open3 = app_i64(
        &ctx,
        &format!(
            "SELECT count(*) FROM knowledge_checks WHERE a = 'cand:{}' AND stage = 3 AND state = 'open'",
            r.id
        ),
    )
    .await;
    assert_eq!(open3, 1);

    // 11) 출력 사실 추출 (1분 루프 몫)
    app_exec(&ctx, "INSERT INTO outputs (id, target, kind, payload, state, idempotency_key, sent_at) VALUES ('O1','linear','linear_comment','{\"body\":\"배포는 화요일에만 한다\"}','sent','k1', 1765000000000)").await;
    let ex = judge(FakeJudge(
        json!({"statements": [{"quote": "배포는 화요일에만 한다", "reasoning": "팀 규칙", "type": "rule", "title": "배포는 화요일에만 한다"}]}),
    ));
    let n = tting_task_manager_knowledge::extract_sent(&ctx, &ex, 5)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        app_i64(
            &ctx,
            "SELECT count(*) FROM outputs WHERE id = 'O1' AND facts_at IS NOT NULL"
        )
        .await,
        1
    );
    let origin = app_text(
        &ctx,
        "SELECT origin FROM knowledge_candidates WHERE origin_ref = 'output:O1'",
    )
    .await;
    assert_eq!(origin.as_deref(), Some("output"));

    // 12) reaccumulate · export-meta · rebuild (새 kg DB, API 0회)
    std::fs::write(
        ctx.paths.vault_root().join("work/knowledge/work/meeting-816.md"),
        "---\ntype: episode\nid: meeting-816\nurn_id: unv:episode:816816816816\ntitle: ADSDATA-816 회의\ntime:\n  phenomenon_at: \"2026-12-08T10:00:00+09:00\"\n---\n\n회의.\n",
    )
    .unwrap();
    tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let rr = tting_task_manager_knowledge::reaccumulate(&ctx)
        .await
        .unwrap();
    assert!(
        rr["reaccumulate"]["issue_key_edges"].as_u64().unwrap() >= 1,
        "{rr}"
    );
    let df = graph_i64(
        &ctx,
        "SELECT count(*) FROM edges WHERE origin = 'reaccumulate' AND rel = 'derived_from' AND src = 'work/knowledge:ai-tting/cmdk-scope.md' AND dst = 'work/knowledge:work/meeting-816.md'",
    );
    assert_eq!(df, 1);
    assert!(
        rr["reaccumulate"]["supersede_edges"].as_u64().unwrap() >= 2,
        "{rr}"
    );
    let re1 = graph_i64(
        &ctx,
        "SELECT count(*) FROM edges WHERE origin = 'reaccumulate'",
    );
    assert!(meta::entity_links_path(&ctx.paths.runtime_dir()).exists());
    // 파생 색인을 통째로 다시 만들면 kg 가 비고, rebuild 가 vault · 캐시 · 메타 파일에서 되살린다 (API 0회)
    job.rebuild().await.unwrap();
    assert_eq!(graph_i64(&ctx, "SELECT count(*) FROM nodes"), 0);
    let rb = tting_task_manager_knowledge::rebuild(&ctx).await.unwrap();
    assert!(rb.embed.cached > 0, "{rb:?}");
    assert_eq!(rb.embed.api_calls, 0);
    let re = graph_i64(
        &ctx,
        "SELECT count(*) FROM edges WHERE origin = 'reaccumulate'",
    );
    assert_eq!(re, re1);
    assert!(re1 >= 1);

    // 13) 실제 skills/ 로 도구 등록 + 호출
    let mut reg = ToolRegistry::new(
        "tting-task-manager",
        &["app-sessions/app-mcp-tools-knowledge"],
    );
    tting_task_manager_knowledge::tools(ctx.clone(), &mut reg).unwrap();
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
    let rpc = tting_task_manager_knowledge::rpc(ctx.clone());
    for m in [
        "knowledge.search",
        "knowledge.graph",
        "knowledge.node",
        "knowledge.of_run",
        "knowledge.health",
        "knowledge.refresh",
        "knowledge.check_duplicate",
        "knowledge.pending",
        "knowledge.review",
        "knowledge.resolve",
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
    assert!(n["node"]["now"].as_str().unwrap().contains("개인 vault"));
    assert_eq!(n["node"]["topic"], "ai-tting");
    assert_eq!(n["node"]["truth"], "confirmed");
    assert!(!n["sources"].as_array().unwrap().is_empty());
    assert!(
        n["changes"].as_array().unwrap().len() >= 2,
        "이미 supersedes 로 이어진 옛 계보도 「바뀐 것」으로 나온다: {}",
        n["changes"]
    );
    let alone = rpc
        .call(
            "knowledge.node",
            json!({"key": "work/knowledge:ops/deploy-rule.md"}),
        )
        .await
        .unwrap();
    assert!(
        alone["changes"].as_array().unwrap().is_empty(),
        "한 번도 대체되지 않은 옛 한 줄 파일은 바뀐 것이 없다"
    );
    assert_eq!(
        alone["node"]["now"],
        "금요일 오후에는 운영 배포를 하지 않는다."
    );

    // 대체당한 지난 진술을 열어도 같은 보기가 나온다: 「지금」은 계보 맨 앞의 본문, 「바뀐 것」은 계보의 각 대체
    let old_view = rpc
        .call(
            "knowledge.node",
            json!({"key": "work/knowledge:ai-tting/search-env-prod.md"}),
        )
        .await
        .unwrap();
    assert_eq!(old_view["node"]["truth"], "deprecated");
    assert_eq!(
        old_view["node"]["now"],
        "prod 검색 모드는 semantic 으로 바꿨다"
    );
    let changes = old_view["changes"].as_array().unwrap();
    assert_eq!(
        changes.len(),
        2,
        "앞의 진술 + 그것을 대체한 진술: {changes:?}"
    );
    assert_eq!(changes[0]["what"], "prod 검색 모드는 semantic 으로 바꿨다");
    assert_eq!(changes[0]["source"], "Linear ADSDATA-900");
    assert!(
        old_view["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["kind"] == "linear"),
        "근거는 계보 전체에서 모은다"
    );
    let s = rpc
        .call("knowledge.search", json!({"q": "배포", "semantic": false}))
        .await
        .unwrap();
    assert!(!s["items"].as_array().unwrap().is_empty());
    assert_eq!(s["preparing"], false);
    for gone in [
        "settings.kg",
        "settings.set_kg",
        "settings.test_neo4j",
        "settings.sync_neo4j",
    ] {
        assert!(!rpc.names().contains(&gone), "{gone}");
    }
}
