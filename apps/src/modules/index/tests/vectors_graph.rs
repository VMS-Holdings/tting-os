use serde_json::json;
use tting_task_manager_index::fake::hash_vector;
use tting_task_manager_index::{Dir, Edge, GraphStore, Layer, Node, VectorIndex};

#[test]
fn nearest_neighbours_survive_save_and_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vectors.usearch");
    let v = VectorIndex::open(&path).unwrap();
    let texts = [
        ("a", "sqlite outbox indexer rebuild"),
        ("b", "tantivy lindera korean search"),
        ("c", "lunch menu bibimbap"),
    ];
    for (id, t) in texts {
        v.upsert(id, &hash_vector(t)).unwrap();
    }
    let near = v
        .nearest(&hash_vector("korean search with lindera"), 2)
        .unwrap();
    assert_eq!(near[0].0, "b");
    assert!(near[0].1 > near[1].1);

    v.upsert("b", &hash_vector("lunch menu")).unwrap();
    v.remove("a").unwrap();
    v.save().unwrap();
    drop(v);

    let v = VectorIndex::open(&path).unwrap();
    assert_eq!(v.len(), 2);
    let near = v.nearest(&hash_vector("lunch menu"), 1).unwrap();
    assert_eq!(near[0].0, "b");
    assert!(near[0].1 > 0.99);
    assert!(v.upsert("x", &[0.0; 3]).is_err());
}

fn node(key: &str) -> Node {
    Node {
        key: key.into(),
        kind: "concept".into(),
        typ: Some("decision".into()),
        title: Some(key.to_uppercase()),
        attrs: json!({"status": "stable"}),
    }
}

fn rel(src: &str, dst: &str, rel: &str) -> Edge {
    Edge {
        src: src.into(),
        dst: dst.into(),
        kind: "rel".into(),
        rel: rel.into(),
        inferred: false,
    }
}

#[test]
fn supersedes_lineage_by_recursive_cte() {
    let dir = tempfile::tempdir().unwrap();
    let g = GraphStore::open(&dir.path().join("graph.sqlite")).unwrap();
    // d3 → d2 → d1 (새 결정이 옛 결정을 대체), d1 ↔ t 는 다른 관계.
    g.put(
        Layer::Knowledge,
        &node("d1"),
        &[rel("d1", "t", "applies_to")],
    )
    .unwrap();
    g.put(
        Layer::Knowledge,
        &node("d2"),
        &[rel("d2", "d1", "supersedes")],
    )
    .unwrap();
    g.put(
        Layer::Knowledge,
        &node("d3"),
        &[rel("d3", "d2", "supersedes")],
    )
    .unwrap();
    g.put(Layer::Knowledge, &node("t"), &[rel("t", "d3", "about")])
        .unwrap();

    let older: Vec<(String, usize)> = g
        .walk(Layer::Knowledge, "d3", &["supersedes"], Dir::Out, 10)
        .unwrap()
        .into_iter()
        .map(|s| (s.key, s.depth))
        .collect();
    assert_eq!(older, vec![("d2".into(), 1), ("d1".into(), 2)]);

    let newer = g
        .walk(Layer::Knowledge, "d1", &["supersedes"], Dir::In, 10)
        .unwrap();
    assert_eq!(
        newer.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
        vec!["d2", "d3"]
    );
    assert_eq!(newer[1].from, "d2");

    // 순환(d1 → t → d3 → d2 → d1)에서도 끝나고, 각 노드는 가장 짧은 거리로 한 번만 나온다.
    let all = g.walk(Layer::Knowledge, "d1", &[], Dir::Both, 5).unwrap();
    let mut keys: Vec<&str> = all.iter().map(|s| s.key.as_str()).collect();
    keys.sort();
    assert_eq!(keys, vec!["d2", "d3", "t"]);
    let depth = |k: &str| all.iter().find(|s| s.key == k).map(|s| s.depth);
    assert_eq!(
        (depth("d2"), depth("t"), depth("d3")),
        (Some(1), Some(1), Some(2))
    );

    let ranked = g
        .graph_rank(Layer::Knowledge, &["d3".into(), "t".into()], 1)
        .unwrap();
    assert_eq!(ranked.first().map(String::as_str), Some("d2"));

    g.put(Layer::Knowledge, &node("d2"), &[]).unwrap();
    g.put(Layer::Knowledge, &node("d2"), &[]).unwrap();
    assert_eq!(
        g.walk(Layer::Knowledge, "d3", &["supersedes"], Dir::Out, 10)
            .unwrap()
            .len(),
        1
    );
    g.remove("d3").unwrap();
    assert!(g.node("d3").unwrap().is_none());
    assert_eq!(g.node("d1").unwrap().unwrap().attrs["status"], "stable");
    assert_eq!(g.counts().unwrap(), (3, 2));
}

#[test]
fn petgraph_communities_from_store() {
    let dir = tempfile::tempdir().unwrap();
    let g = GraphStore::open(&dir.path().join("graph.sqlite")).unwrap();
    let groups = [["a1", "a2", "a3"], ["b1", "b2", "b3"]];
    for grp in groups {
        for (i, k) in grp.iter().enumerate() {
            let edges: Vec<Edge> = grp
                .iter()
                .skip(i + 1)
                .map(|o| Edge {
                    src: k.to_string(),
                    dst: o.to_string(),
                    kind: "ref".into(),
                    rel: String::new(),
                    inferred: false,
                })
                .collect();
            g.put(Layer::Knowledge, &node(k), &edges).unwrap();
        }
    }
    let tag = Node {
        kind: "tag".into(),
        ..node("tag:x")
    };
    g.put(Layer::Knowledge, &tag, &[rel("tag:x", "a1", "tag")])
        .unwrap();
    let view = g.view(&["concept"], &["ref", "rel"]).unwrap();
    let c = view.communities(2);
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].members.len(), 3);
    assert_eq!(view.hubs(1)[0], ("a1".to_string(), 2));
}
