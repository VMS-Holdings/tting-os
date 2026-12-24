use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::json;
use tting_task_manager_index::fake::{FakeEmbed, FakeSource, hash_vector};
use tting_task_manager_index::{
    Bucket, Dir, Doc, Edge, Embed, Filters, IndexSet, Indexer, Item, Layer, Node, OutboxSource,
    Status,
};

const MODEL: &str = "test/hash-embed";

fn item(key: &str, title: &str, supersedes: Option<&str>) -> Item {
    Item {
        key: key.into(),
        doc: Some(Doc {
            id: key.into(),
            kind: "concept".into(),
            bucket: Bucket::Knowledge,
            title: title.into(),
            body: String::new(),
            lang: None,
            at: 1,
        }),
        embed_text: Some(title.into()),
        node: Some(Node {
            key: key.into(),
            kind: "concept".into(),
            typ: Some("decision".into()),
            title: Some(title.into()),
            attrs: json!({}),
        }),
        edges: supersedes
            .map(|old| Edge {
                src: key.into(),
                dst: old.into(),
                kind: "rel".into(),
                rel: "supersedes".into(),
                inferred: false,
            })
            .into_iter()
            .collect(),
    }
}

struct Snapshot {
    search: Vec<String>,
    near: Vec<String>,
    lineage: Vec<String>,
    vectors: usize,
    counts: (usize, usize),
}

fn snapshot(set: &IndexSet) -> Snapshot {
    let idx = set.current().unwrap();
    Snapshot {
        search: idx
            .text
            .search("검색 엔진", &Filters::default(), 10)
            .unwrap()
            .into_iter()
            .map(|h| h.id)
            .collect(),
        near: idx
            .vectors
            .nearest(&hash_vector("검색 엔진 교체"), 3)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
        lineage: idx
            .graph
            .walk(Layer::Sources, "k3", &["supersedes"], Dir::Out, 5)
            .unwrap()
            .into_iter()
            .map(|s| s.key)
            .collect(),
        vectors: idx.vectors.len(),
        counts: idx.graph.counts().unwrap(),
    }
}

fn seed(src: &FakeSource) {
    src.put(item("k1", "검색 엔진 Postgres", None));
    src.put(item("k2", "검색 엔진 교체 결정", Some("k1")));
    src.put(item("k3", "검색 엔진 Tantivy 확정", Some("k2")));
    src.put(item("k4", "점심 메뉴", None));
}

#[tokio::test]
async fn indexer_applies_outbox_idempotently_and_acks() {
    let data = tempfile::tempdir().unwrap();
    let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
    assert_eq!(set.status(), Status::Preparing);
    assert!(set.needs_rebuild());
    let embed = Arc::new(FakeEmbed::default());
    let indexer = Indexer::new(set.clone(), Some(embed.clone() as Arc<dyn Embed>));
    let app = FakeSource::new("app");
    indexer.rebuild(&[&app]).await.unwrap();
    assert_eq!(set.status(), Status::Ready);

    seed(&app);
    app.delete("k4");
    let all = app.pending();
    let n = indexer
        .run_once(&[&app as &dyn OutboxSource])
        .await
        .unwrap();
    assert_eq!(n, 5);
    assert!(app.pending().is_empty());
    let first = snapshot(&set);
    assert_eq!(first.lineage, vec!["k2", "k1"]);
    assert_eq!(first.vectors, 3);
    assert_eq!(first.counts, (3, 2));
    assert_eq!(first.near[0], "k2");
    assert!(first.search.contains(&"k3".to_string()));
    assert!(!first.search.contains(&"k4".to_string()));
    assert_eq!(
        set.current().unwrap().manifest().cursor("app"),
        all.last().unwrap().seq
    );

    // 같은 줄을 다시 적용해도 같은 결과, 캐시 덕에 다시 임베딩하지 않는다.
    let calls = embed.calls.load(Ordering::SeqCst);
    app.replay(all);
    let mut m = set.current().unwrap().manifest();
    m.outbox.insert("app".into(), 0);
    drop(indexer);
    drop(set);
    // manifest 번호를 되돌려 같은 줄을 처음부터 다시 받게 한다.
    m.write(&data.path().join("index/manifest.json")).unwrap();
    let set2 = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
    let indexer2 = Indexer::new(set2.clone(), Some(embed.clone() as Arc<dyn Embed>));
    assert_eq!(indexer2.run_once(&[&app]).await.unwrap(), 5);
    let again = snapshot(&set2);
    assert_eq!(again.search, first.search);
    assert_eq!(again.near, first.near);
    assert_eq!(again.lineage, first.lineage);
    assert_eq!(again.counts, first.counts);
    assert_eq!(embed.calls.load(Ordering::SeqCst), calls);
}

#[tokio::test]
async fn build_change_rebuilds_in_background_and_swaps() {
    let data = tempfile::tempdir().unwrap();
    let app = FakeSource::new("app");
    let memory = FakeSource::new("memory");
    seed(&app);
    memory.put(item("m1", "회의 기록 검색", None));
    let embed = Arc::new(FakeEmbed::default());
    {
        let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
        Indexer::new(set, Some(embed.clone() as Arc<dyn Embed>))
            .rebuild(&[&app, &memory])
            .await
            .unwrap();
    }
    let embedded = embed.calls.load(Ordering::SeqCst);
    assert_eq!(embedded, 5);

    // 임베딩 모델이 바뀐 빌드: 기존 색인을 쓰면서 다시 만든다.
    let set = Arc::new(IndexSet::open(data.path(), Some("test/other-model")).unwrap());
    assert_eq!(set.status(), Status::Rebuilding);
    let old = snapshot(&set);
    assert_eq!(old.counts.0, 5);
    let indexer = Indexer::new(set.clone(), Some(embed.clone() as Arc<dyn Embed>));

    app.put(item("k5", "검색 엔진 새 문서", None));
    indexer.rebuild(&[&app, &memory]).await.unwrap();
    assert_eq!(set.status(), Status::Ready);
    assert!(!data.path().join("index.building").exists());
    assert!(!data.path().join("index.old").exists());
    let m = set.current().unwrap().manifest();
    assert_eq!(m.build.embedding_model.as_deref(), Some("test/other-model"));
    assert_eq!(m.cursor("app"), app.head().await.unwrap());
    assert_eq!(m.cursor("memory"), 1);
    let new = snapshot(&set);
    assert_eq!(new.counts.0, 6);
    assert!(new.search.contains(&"k5".to_string()));
    assert_eq!(embed.calls.load(Ordering::SeqCst), embedded + 6);

    // 같은 빌드로 다시 열면 다시 만들지 않는다.
    drop(indexer);
    drop(set);
    let set = IndexSet::open(data.path(), Some("test/other-model")).unwrap();
    assert_eq!(set.status(), Status::Ready);
    assert!(!set.needs_rebuild());
}

#[tokio::test]
async fn broken_index_is_rebuilt_without_asking() {
    let data = tempfile::tempdir().unwrap();
    let app = FakeSource::new("app");
    seed(&app);
    let embed = Arc::new(FakeEmbed::default());
    {
        let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
        Indexer::new(set, Some(embed.clone() as Arc<dyn Embed>))
            .rebuild(&[&app])
            .await
            .unwrap();
    }
    std::fs::write(data.path().join("index/vectors.usearch"), b"broken").unwrap();
    let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
    assert_eq!(set.status(), Status::Preparing);
    assert!(set.current().is_err());
    let calls = embed.calls.load(Ordering::SeqCst);
    Indexer::new(set.clone(), Some(embed.clone() as Arc<dyn Embed>))
        .rebuild(&[&app])
        .await
        .unwrap();
    assert_eq!(set.status(), Status::Ready);
    assert_eq!(snapshot(&set).vectors, 4);
    assert_eq!(embed.calls.load(Ordering::SeqCst), calls);
}

#[tokio::test]
async fn rebuild_without_embedder_uses_cache_only() {
    let data = tempfile::tempdir().unwrap();
    let app = FakeSource::new("app");
    seed(&app);
    let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
    set.cache()
        .put(
            MODEL,
            &tting_task_manager_base::hash::embed_text_hash("점심 메뉴"),
            &hash_vector("점심 메뉴"),
        )
        .unwrap();
    Indexer::new(set.clone(), None)
        .rebuild(&[&app])
        .await
        .unwrap();
    let idx = set.current().unwrap();
    assert_eq!(idx.vectors.len(), 1);
    assert_eq!(idx.graph.counts().unwrap().0, 4);
}

#[tokio::test]
async fn vectors_left_out_are_filled_once_the_embedder_arrives() {
    let data = tempfile::tempdir().unwrap();
    let app = FakeSource::new("app");
    seed(&app);
    let set = Arc::new(IndexSet::open(data.path(), Some(MODEL)).unwrap());
    // 임베더 없이 만든 색인: 낱말 · 그래프만 있고 벡터는 비어 있다
    Indexer::new(set.clone(), None)
        .rebuild(&[&app])
        .await
        .unwrap();
    assert_eq!(set.current().unwrap().vectors.len(), 0);
    assert_eq!(
        Indexer::new(set.clone(), None)
            .refill_vectors(&[&app])
            .await
            .unwrap(),
        0
    );

    let embed = Arc::new(FakeEmbed::default());
    let indexer = Indexer::new(set.clone(), Some(embed.clone() as Arc<dyn Embed>));
    let before = snapshot(&set);
    assert_eq!(indexer.refill_vectors(&[&app]).await.unwrap(), 4);
    let after = snapshot(&set);
    assert_eq!(after.vectors, 4);
    assert_eq!(after.near[0], "k2");
    // 낱말 · 그래프 색인은 그대로다
    assert_eq!(after.search, before.search);
    assert_eq!(after.counts, before.counts);

    // 다시 채워도 캐시에서 읽어 모델을 부르지 않는다
    let calls = embed.calls.load(Ordering::SeqCst);
    assert_eq!(indexer.refill_vectors(&[&app]).await.unwrap(), 4);
    assert_eq!(embed.calls.load(Ordering::SeqCst), calls);
    assert_eq!(set.current().unwrap().vectors.len(), 4);
}
