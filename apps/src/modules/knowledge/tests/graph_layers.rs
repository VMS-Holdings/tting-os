//! 그래프 색인에 memory 항목 노드 · 연결이 들어와도 지식 그래프 계산(커뮤니티 · 허브 · 계보 · kg 정리)은 그대로다.

mod common;

use serde_json::{Value, json};
use tting_task_manager_index::{Edge, Node};
use tting_task_manager_knowledge::queries::TraceArgs;
use tting_task_manager_runtime::Ctx;

use common::{graph_i64, idx};

const CONFIG: &str =
    "people:\n  - handle: alex\n    me: true\nvaults:\n  work:\n    default: true\n";
const CONCEPT: &str = "work/knowledge:ai-tting/cmdk-scope.md";

fn memory_node(key: &str) -> Node {
    Node {
        key: key.into(),
        kind: "item".into(),
        typ: Some("message".into()),
        title: Some("회의 메모".into()),
        attrs: json!({ tting_task_manager_index::GRAPH_SOURCE_ATTR: "memory" }),
    }
}

fn link(src: &str, dst: &str, rel: &str) -> Edge {
    Edge {
        src: src.into(),
        dst: dst.into(),
        kind: "rel".into(),
        rel: rel.into(),
        inferred: false,
    }
}

async fn snapshot(ctx: &std::sync::Arc<Ctx>) -> (Value, Value, Vec<Vec<String>>) {
    let rpc = tting_task_manager_knowledge::rpc(ctx.clone());
    let graph = rpc.call("knowledge.graph", json!({})).await.unwrap();
    let trace = tting_task_manager_knowledge::trace(
        ctx,
        &TraceArgs {
            query: Some("⌘K Search 개인 vault 제외".into()),
            ..Default::default()
        },
        "team",
    )
    .await
    .unwrap();
    let comms = idx(ctx)
        .graph
        .view(&[], &[])
        .unwrap()
        .communities(1)
        .into_iter()
        .map(|c| c.members)
        .collect();
    (graph, trace["timeline"].clone(), comms)
}

#[tokio::test]
async fn memory_nodes_stay_out_of_knowledge_graph_calculations() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let before = snapshot(&ctx).await;
    assert!(!before.2.is_empty());

    // 가장 나쁜 경우: 원본 연결이 지식 노드에 바로 닿고, 계보 관계 이름까지 같다.
    let g = &idx(&ctx).graph;
    g.put(
        tting_task_manager_index::Layer::Sources,
        &memory_node("memory:items:m1"),
        &[
            link("memory:items:m1", CONCEPT, "supersedes"),
            link("memory:items:m1", "memory:items:m2", "about"),
        ],
    )
    .unwrap();
    g.put(
        tting_task_manager_index::Layer::Sources,
        &memory_node("memory:items:m2"),
        &[link("memory:items:m2", CONCEPT, "ref")],
    )
    .unwrap();

    let after = snapshot(&ctx).await;
    assert_eq!(after.0, before.0, "knowledge.graph");
    assert_eq!(after.1, before.1, "trace timeline");
    assert_eq!(after.2, before.2, "communities");

    tting_task_manager_knowledge::run_kg_sync(&ctx, false, true)
        .await
        .unwrap();
    assert_eq!(
        graph_i64(&ctx, "SELECT count(*) FROM nodes WHERE key LIKE 'memory:%'"),
        2,
        "kg sync keeps source nodes"
    );
    assert_eq!(
        graph_i64(&ctx, "SELECT count(*) FROM edges WHERE origin = 'outbox'"),
        3
    );
}
