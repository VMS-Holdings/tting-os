//! 빈 그래프 · 색인을 새로 만든 직후 vault 적재 루프 한 번이 kg 를 다시 채운다.

mod common;

use serde_json::json;
use tting_task_manager_index::{Edge, Node};
use tting_task_manager_knowledge::load_vault;
use tting_task_manager_runtime::Ctx;

use common::graph_i64;

const CONFIG: &str =
    "people:\n  - handle: alex\n    me: true\nvaults:\n  work:\n    default: true\n";
const KNOWLEDGE_NODES: &str =
    "SELECT count(*) FROM nodes WHERE json_extract(attrs, '$.index_source') IS NULL";
const KNOWLEDGE_EDGES: &str = "SELECT count(*) FROM edges WHERE origin <> 'outbox'";

fn put_memory_items(ctx: &Ctx) {
    let item = |key: &str| Node {
        key: key.into(),
        kind: "item".into(),
        typ: Some("message".into()),
        title: Some("회의 메모".into()),
        attrs: json!({ tting_task_manager_index::GRAPH_SOURCE_ATTR: "memory" }),
    };
    common::idx(ctx)
        .graph
        .put(
            tting_task_manager_index::Layer::Sources,
            &item("memory:items:m1"),
            &[Edge {
                src: "memory:items:m1".into(),
                dst: "memory:items:m2".into(),
                kind: "rel".into(),
                rel: "about".into(),
                inferred: false,
            }],
        )
        .unwrap();
    common::idx(ctx)
        .graph
        .put(
            tting_task_manager_index::Layer::Sources,
            &item("memory:items:m2"),
            &[],
        )
        .unwrap();
}

async fn search_keys(ctx: &std::sync::Arc<Ctx>, q: &str) -> Vec<String> {
    let rpc = tting_task_manager_knowledge::rpc(ctx.clone());
    let v = rpc
        .call("knowledge.search", json!({ "q": q, "semantic": false }))
        .await
        .unwrap();
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["key"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn empty_graph_is_loaded_from_vault() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    assert_eq!(graph_i64(&ctx, KNOWLEDGE_NODES), 0);

    let load = load_vault(&ctx).await.unwrap().expect("first load");
    assert!(load.full);
    assert!(load.sync.concepts >= 10, "{load:?}");
    assert_eq!(graph_i64(&ctx, KNOWLEDGE_NODES) as usize, load.sync.nodes);
    assert!(graph_i64(&ctx, KNOWLEDGE_EDGES) > 0);
    assert!(
        search_keys(&ctx, "cmdk")
            .await
            .iter()
            .any(|k| k.starts_with("work/knowledge:")),
        "지식 노드가 검색된다"
    );

    assert!(
        load_vault(&ctx).await.unwrap().is_none(),
        "vault 그대로면 건너뛴다"
    );
}

#[tokio::test]
async fn reloads_after_index_rebuild_with_memory_items_kept() {
    let (t, job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let first = load_vault(&ctx).await.unwrap().unwrap();
    let edges = graph_i64(&ctx, KNOWLEDGE_EDGES);

    // 전환 직후: 원본(vault · memory)은 그대로, 색인만 새로 만들어 kg 가 비고 memory 항목만 있다.
    job.rebuild().await.unwrap();
    put_memory_items(&ctx);
    assert_eq!(graph_i64(&ctx, KNOWLEDGE_NODES), 0);
    assert!(search_keys(&ctx, "cmdk").await.is_empty());

    let again = load_vault(&ctx)
        .await
        .unwrap()
        .expect("reload after rebuild");
    assert!(again.full);
    assert_eq!(again.sync.nodes, first.sync.nodes);
    assert_eq!(graph_i64(&ctx, KNOWLEDGE_EDGES), edges);
    assert_eq!(
        graph_i64(&ctx, "SELECT count(*) FROM nodes WHERE kind = 'item'"),
        2,
        "memory 항목은 그대로"
    );
    assert!(!search_keys(&ctx, "cmdk").await.is_empty());
}

#[tokio::test]
async fn changed_vault_is_synced_without_full_reload() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let first = load_vault(&ctx).await.unwrap().unwrap();

    let doc = t
        .paths()
        .vault_root()
        .join("work/knowledge/ai-tting/new-note.md");
    std::fs::write(
        &doc,
        "---\ntitle: 새 메모 zebra\ntype: decision\n---\n\nzebra 결정.\n",
    )
    .unwrap();
    let load = load_vault(&ctx).await.unwrap().expect("vault changed");
    assert!(!load.full);
    assert!(!load.sync.skipped);
    assert_eq!(load.sync.nodes, first.sync.nodes + 1);
}
