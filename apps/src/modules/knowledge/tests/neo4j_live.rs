//! Neo4j 거울 · 검색 · 계보 · 폴백. `TTING_OS_TEST_PG_URL=… TTING_OS_TEST_NEO4J=bolt://127.0.0.1:7787` 일 때만.
//! (`docker compose --profile neo4j up -d neo4j`, 비밀번호 ttingosttingos)

use serde_json::json;
use tting_os_config::Paths;
use tting_os_db::Db;
use tting_os_knowledge::embed::{self, HashEmbedder};
use tting_os_knowledge::neo4j::NeoConn;
use tting_os_knowledge::{kg, neo4j};
use tting_os_runtime::Ctx;
use tting_os_testkit::repo_root;

#[tokio::test]
async fn mirror_search_lineage_and_fallback() {
    let Ok(uri) = std::env::var("TTING_OS_TEST_NEO4J") else {
        return;
    };
    let Some(kgp) = tting_os_db::testing_db(Db::Kg).await else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    for e in walkdir::WalkDir::new(repo_root().join("src/modules/vault/tests/fixtures/good"))
        .into_iter()
        .flatten()
    {
        let rel = e
            .path()
            .strip_prefix(repo_root().join("src/modules/vault/tests/fixtures/good"))
            .unwrap();
        let to = ws.join("vault").join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&to).unwrap();
        } else {
            std::fs::copy(e.path(), &to).unwrap();
        }
    }
    let cfg_text = format!(
        "vaults:\n  work:\n    default: true\n  home:\n    personal: true\nkg:\n  backend: neo4j\n  neo4j:\n    uri: {uri}\n    user: neo4j\n    password: ttingosttingos\n"
    );
    let paths = Paths {
        home: ws,
        apps_home: repo_root(),
    };
    paths.ensure().unwrap();
    let ctx = Ctx::for_test(
        paths,
        tting_os_config::parse(&cfg_text).unwrap(),
        None,
        None,
        Some(kgp.clone()),
    );
    let s = NeoConn {
        uri: uri.clone(),
        user: "neo4j".into(),
        password: "ttingosttingos".into(),
        database: None,
    };
    // 준비될 때까지
    let mut ok = false;
    for _ in 0..30 {
        if neo4j::test(&s).await["ok"] == true {
            ok = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    assert!(ok, "Neo4j 가 뜨지 않았습니다");

    let rep = tting_os_knowledge::run_kg_sync(&ctx, false, true)
        .await
        .unwrap();
    let texts = kg::owl2vec_texts(&kgp).await.unwrap();
    embed::sync_embeddings(
        &kgp,
        &ctx.paths.vectors_dir(),
        Some(&HashEmbedder::default()),
        &texts,
        false,
    )
    .await
    .unwrap();
    assert!(rep.neo4j.is_some());
    let g = neo4j::connect(&s).await.unwrap();
    let r = neo4j::sync(&kgp, &g, true, true).await.unwrap();
    assert!(r.nodes > 10 && r.vectors > 0, "{r:?}");
    // 멱등 스킵
    assert!(neo4j::sync(&kgp, &g, false, true).await.unwrap().skipped);
    let st = neo4j::status(&g).await.unwrap();
    assert_eq!(st["nodes"].as_i64().unwrap() as usize, r.nodes);

    let hits = neo4j::search(
        &g,
        "검색 모드",
        Some(&embed::hash_vector("prod 검색 모드는 hybrid")),
        Some(&["work".to_string()]),
        10,
    )
    .await
    .unwrap();
    assert!(
        hits.iter()
            .any(|h| h["key"] == "work/knowledge:ai-tting/search-env-prod.md"),
        "{hits:?}"
    );
    assert!(
        hits.iter()
            .all(|h| !h["key"].as_str().unwrap().starts_with("home/"))
    );
    let l = neo4j::lineage(&g, "unv:decision:a1b2c3d4e5f6", 5)
        .await
        .unwrap();
    assert!(
        l["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["rel"] == "supersedes"),
        "{l}"
    );

    // knowledge.search 는 neo4j 백엔드로
    let rpc = tting_os_knowledge::rpc(ctx.clone());
    let out = rpc
        .call("knowledge.search", json!({"q": "배포", "semantic": false}))
        .await
        .unwrap();
    assert_eq!(out["backend"], "neo4j");
    assert!(!out["items"].as_array().unwrap().is_empty());
    let st = rpc.call("kg.neo4j_status", json!({})).await.unwrap();
    assert_eq!(st["reachable"], true);

    // 원격 장애 → Postgres 폴백
    let bad = cfg_text.replace(&uri, "bolt://127.0.0.1:9");
    let paths2 = ctx.paths.clone();
    std::fs::write(paths2.config_file(), &bad).unwrap();
    ctx.reload_config().unwrap();
    let out = rpc
        .call("knowledge.search", json!({"q": "배포", "semantic": false}))
        .await
        .unwrap();
    assert_eq!(out["backend"], "postgres");
    assert!(!out["items"].as_array().unwrap().is_empty());
    let l = rpc
        .call("kg.lineage", json!({"query": "unv:decision:a1b2c3d4e5f6"}))
        .await
        .unwrap();
    assert_eq!(l["backend"], "postgres");
    let t = rpc.call("settings.test_neo4j", json!({})).await.unwrap();
    assert_eq!(t["ok"], false);
}
