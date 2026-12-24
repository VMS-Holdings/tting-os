//! 검색 품질: 한국어 · 일본어 질의로 knowledge.search · app.search · ⌘K(둘을 함께) 가 원하는 항목을 찾는지,
//! 의미 채널(가짜 임베딩 라우터) · 모델이 다르면 의미 채널을 건너뜀 · 색인이 없을 때 "검색 준비 중".

mod common;

use axum::routing::post;
use axum::{Json as AxJson, Router};
use serde_json::{Value, json};
use tting_task_manager_db::{Op, outbox};
use tting_task_manager_knowledge::embed::hash_vector;
use tting_task_manager_testkit::{TestCtx, copy_dir, repo_root, serve};

const CONFIG: &str = "people:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n  home: {title: 개인, personal: true}\n";

/// 한국어 · 일본어 · 사전에 없는 고유명사 개념.
const DOCS: [(&str, &str, &str); 4] = [
    (
        "lang/cache-ttl.md",
        "광고그룹 캐시 만료 시간을 줄인다",
        "광고그룹 응답 캐시의 만료 시간을 10분에서 3분으로 줄였다.",
    ),
    (
        "lang/reindex-ja.md",
        "検索インデックスの再構築手順",
        "アプリを更新したら検索インデックスを作り直す。",
    ),
    (
        "lang/keynote.md",
        "젠슨황 기조연설 요약",
        "GPU 로드맵과 추론 비용 이야기.",
    ),
    (
        "lang/payment.md",
        "결제 대시보드 지표 정의",
        "월간 결제 성공률과 환불률을 본다.",
    ),
];

fn write_docs(t: &TestCtx) {
    let dir = t.paths().vault_root().join("work/knowledge");
    for (i, (rel, title, body)) in DOCS.iter().enumerate() {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            &p,
            format!(
                "---\ntype: fact\nid: lang-{i}\nurn_id: unv:fact:{i:012}\ntitle: {title}\ntime:\n  phenomenon_at: \"2026-12-0{}T10:00:00+09:00\"\n---\n\n{body}\n",
                i + 1
            ),
        )
        .unwrap();
    }
}

async fn knowledge_search(t: &TestCtx, q: &str) -> Value {
    tting_task_manager_knowledge::rpc(t.ctx.clone())
        .call("knowledge.search", json!({"q": q, "semantic": true}))
        .await
        .unwrap()
}

fn top_key(v: &Value) -> String {
    v["items"][0]["key"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// 할 일 · Run · 대화를 원본에 쓰고 같은 트랜잭션에 outbox 를 남긴다 (모듈 쓰기와 같은 모양).
async fn seed_app(t: &TestCtx) {
    t.ctx
        .app_sqlite()
        .unwrap()
        .write(|tx| {
            tx.execute_batch(
                "INSERT INTO items (id, kind, title, body, source, source_id, workspace, updated_at) VALUES
                   ('T-ko', 'task', '광고그룹 캐시 만료 줄이기', '응답이 느려서 캐시를 손본다', 'app', 'T-ko', 'default', 1765000000000),
                   ('T-ja', 'task', '検索インデックスを高速化する', '再構築を夜間に回す', 'app', 'T-ja', 'default', 1765000000001),
                   ('T-x', 'task', '회의록 정리', '지난주 회의', 'app', 'T-x', 'default', 1765000000002);
                 INSERT INTO chat_sessions (id, kind, claude_session_id, date, title, started_at, last_at) VALUES ('S1', 'app', 'c1', '2026-12-14', '캐시 이야기', 1765000000000, 1765000000000);
                 INSERT INTO chat_messages (session_id, seq, role, text, at) VALUES ('S1', 1, 'user', '광고그룹 캐시 만료 시간은 얼마가 좋을까', 1765000000000);",
            )
            .unwrap();
            for id in ["T-ko", "T-ja", "T-x"] {
                outbox(tx, "items", id, Op::Upsert)?;
            }
            outbox(tx, "chat_messages", "S1/1", Op::Upsert)?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn korean_japanese_and_proper_nouns_find_the_concept() {
    let (t, _job) = common::fixture(CONFIG).await;
    write_docs(&t);
    tting_task_manager_knowledge::run_kg_sync(&t.ctx, false, false)
        .await
        .unwrap();
    for (q, want) in [
        ("캐시 만료", "lang/cache-ttl.md"),
        ("インデックス 再構築", "lang/reindex-ja.md"),
        ("検索インデックス", "lang/reindex-ja.md"),
        ("젠슨황", "lang/keynote.md"),
        ("결제 지표", "lang/payment.md"),
        ("금요일 배포", "ops/deploy-rule.md"),
    ] {
        let v = knowledge_search(&t, q).await;
        assert!(top_key(&v).ends_with(want), "{q}: {v:#}");
        assert_eq!(v["preparing"], false);
    }
}

#[tokio::test]
async fn app_search_and_cmdk_use_the_text_index() {
    let (t, job) = common::fixture(CONFIG).await;
    write_docs(&t);
    tting_task_manager_knowledge::run_kg_sync(&t.ctx, false, false)
        .await
        .unwrap();
    seed_app(&t).await;
    assert!(job.run_once().await.unwrap() >= 4);
    let app = tting_task_manager_app::rpc(t.ctx.clone());
    for (q, want) in [("캐시 만료", "T-ko"), ("インデックス", "T-ja")] {
        let s = app.call("app.search", json!({"q": q})).await.unwrap();
        assert_eq!(s["preparing"], false);
        let tasks = s["sections"]["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 1, "{q}: {s:#}");
        assert!(
            tasks[0]["ref"].as_str().unwrap().contains(want),
            "{q}: {s:#}"
        );
    }
    let s = app
        .call("app.search", json!({"q": "캐시 만료 시간"}))
        .await
        .unwrap();
    assert_eq!(s["sections"]["chats"][0]["route"]["session"], "S1", "{s:#}");
    // ⌘K 는 app.search 와 knowledge.search 를 함께 부른다: 같은 질의로 지식 · 할 일이 모두 나온다
    let k = knowledge_search(&t, "캐시 만료").await;
    assert!(top_key(&k).ends_with("lang/cache-ttl.md"), "{k:#}");
    // MCP search_knowledge 처럼 app 버킷까지: 버킷별 쿼터 안에서 지식 · 할 일 · 대화가 함께
    let out = tting_task_manager_knowledge::hybrid_search(
        &t.ctx,
        &tting_task_manager_knowledge::SearchReq {
            q: "캐시 만료".into(),
            limit: 10,
            semantic: false,
            audience: "personal".into(),
            include_app: true,
            surface: "mcp",
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let ids: Vec<&str> = out.items.iter().map(|s| s.candidate.id.as_str()).collect();
    assert!(ids.contains(&"T-ko") && ids.contains(&"S1:1"), "{ids:?}");
    assert!(ids.iter().any(|i| i.ends_with("lang/cache-ttl.md")));
}

async fn fake_router() -> String {
    async fn embed(AxJson(b): AxJson<Value>) -> AxJson<Value> {
        let data: Vec<Value> = b["input"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"index": i, "embedding": hash_vector(t.as_str().unwrap())}))
            .collect();
        AxJson(json!({"data": data}))
    }
    let base = serve(Router::new().route("/v1/embeddings", post(embed))).await;
    format!("{base}/v1/embeddings")
}

#[tokio::test]
async fn semantic_channel_with_fake_embeddings() {
    let url = fake_router().await;
    let config = format!("{CONFIG}embeddings:\n  router_url: {url}\n");
    let cfg = tting_task_manager_config::parse(&config).unwrap();
    let (t, _job) = common::fixture_with(
        &config,
        tting_task_manager_knowledge::embed::for_index(
            &cfg.embeddings,
            std::path::Path::new("unused"),
        ),
    )
    .await;
    write_docs(&t);
    let rep = tting_task_manager_knowledge::run_kg_sync(&t.ctx, true, false)
        .await
        .unwrap();
    let emb = rep.embed.unwrap();
    assert!(emb.embedded > 0 && emb.missed == 0, "{emb:?}");
    let v = knowledge_search(&t, "광고그룹 응답 캐시 만료").await;
    assert_eq!(v["semantic"], true, "{v:#}");
    let first = &v["items"][0];
    assert!(
        first["key"]
            .as_str()
            .unwrap()
            .ends_with("lang/cache-ttl.md"),
        "{v:#}"
    );
    assert!(
        first["channels"]
            .as_array()
            .unwrap()
            .contains(&json!("semantic")),
        "{v:#}"
    );
}

#[tokio::test]
async fn other_embedding_model_skips_the_semantic_channel() {
    let url = fake_router().await;
    let config = format!("{CONFIG}embeddings:\n  router_url: {url}\n  router_model: other/model\n");
    // 색인은 다른 모델(가짜 3-gram)로 만들어져 있다: 질의 벡터와 섞으면 안 된다
    let (t, _job) = common::fixture(&config).await;
    tting_task_manager_knowledge::run_kg_sync(&t.ctx, true, false)
        .await
        .unwrap();
    let v = knowledge_search(&t, "금요일 배포").await;
    assert_eq!(v["semantic"], false, "{v:#}");
    assert!(top_key(&v).ends_with("ops/deploy-rule.md"));
}

#[tokio::test]
async fn preparing_answers_from_titles() {
    let t = TestCtx::sqlite(CONFIG).await;
    copy_dir(
        &repo_root().join("src/modules/vault/tests/fixtures/good"),
        &t.paths().vault_root(),
    );
    write_docs(&t);
    seed_app(&t).await;
    let v = knowledge_search(&t, "젠슨황").await;
    assert_eq!(v["preparing"], true);
    assert!(top_key(&v).ends_with("lang/keynote.md"), "{v:#}");
    let s = tting_task_manager_app::rpc(t.ctx.clone())
        .call("app.search", json!({"q": "캐시 만료"}))
        .await
        .unwrap();
    assert_eq!(s["preparing"], true);
    assert_eq!(s["sections"]["tasks"].as_array().unwrap().len(), 1);
    let out = tting_task_manager_knowledge::hybrid_search(
        &t.ctx,
        &tting_task_manager_knowledge::SearchReq {
            q: "캐시".into(),
            limit: 10,
            audience: "personal".into(),
            include_app: true,
            surface: "mcp",
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(out.preparing);
    assert!(out.items.iter().any(|s| s.candidate.id == "T-ko"));
}

#[tokio::test]
async fn lineage_and_communities_from_the_graph() {
    let (t, _job) = common::fixture(CONFIG).await;
    tting_task_manager_knowledge::run_kg_sync(&t.ctx, false, false)
        .await
        .unwrap();
    let rpc = tting_task_manager_knowledge::rpc(t.ctx.clone());
    let tr = tting_task_manager_knowledge::trace(
        &t.ctx,
        &tting_task_manager_knowledge::queries::TraceArgs {
            node_key: Some("work/knowledge:ai-tting/cmdk-scope-old.md".into()),
            ..Default::default()
        },
        "team",
    )
    .await
    .unwrap();
    let tl = tr["timeline"].as_array().unwrap();
    let newer = tl
        .iter()
        .find(|x| x["key"] == "work/knowledge:ai-tting/cmdk-scope.md")
        .unwrap();
    assert_eq!(
        newer["supersedes"][0],
        "work/knowledge:ai-tting/cmdk-scope-old.md"
    );
    let g = rpc.call("knowledge.graph", json!({})).await.unwrap();
    assert!(!g["hubs"].as_array().unwrap().is_empty(), "{g:#}");
    let groups = tting_task_manager_index::index_set(&t.ctx)
        .unwrap()
        .current()
        .unwrap()
        .graph
        .view(&["concept"], &["rel"])
        .unwrap()
        .groups("same_work_as");
    assert!(
        groups
            .iter()
            .any(|g| g.len() == 3 && g.iter().all(|k| k.contains("/task-"))),
        "{groups:?}"
    );
}
