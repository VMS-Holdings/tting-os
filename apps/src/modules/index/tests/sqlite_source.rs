use std::path::Path;
use std::sync::Arc;

use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{DbFile, Ms, Op, Store, db_err, outbox};
use tting_task_manager_index::fake::FakeEmbed;
use tting_task_manager_index::{
    Bucket, Embed, Filters, IndexSet, Indexer, Layer, OutboxSource, SqliteSource, trim_acked,
};

const MODEL: &str = "test/hash-embed";

async fn open(dir: &Path, file: DbFile) -> Store {
    Store::open(file, dir.join(file.file_name()), dir.join("backup"))
        .await
        .unwrap()
}

async fn put_item(db: &Store, file: DbFile, id: &str, kind: &str, title: &str) {
    let (id, kind, title) = (id.to_string(), kind.to_string(), title.to_string());
    db.write(move |tx| {
        let sql = match file {
            DbFile::App => {
                "INSERT INTO items (id, kind, title, source, source_id, workspace, updated_at)
                 VALUES (?1, ?2, ?3, 'app', ?1, 'w', ?4)
                 ON CONFLICT (id) DO UPDATE SET title = excluded.title"
            }
            DbFile::Memory => {
                "INSERT INTO items (id, kind, title, source, source_id, observed_at)
                 VALUES (?1, ?2, ?3, 'slack', ?1, ?4)
                 ON CONFLICT (id) DO UPDATE SET title = excluded.title"
            }
        };
        tx.execute(sql, params![id, kind, title, Ms::now()])
            .map_err(db_err)?;
        outbox(tx, "items", &id, Op::Upsert)
    })
    .await
    .unwrap();
}

async fn outbox_len(db: &Store) -> i64 {
    db.read(|c| {
        c.query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
            .map_err(db_err)
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn app_and_memory_outbox_reach_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let app_db = open(dir.path(), DbFile::App).await;
    let mem_db = open(dir.path(), DbFile::Memory).await;
    put_item(&app_db, DbFile::App, "t1", "task", "검색 엔진 교체").await;
    put_item(&app_db, DbFile::App, "t2", "task", "점심 메뉴").await;
    put_item(&mem_db, DbFile::Memory, "m1", "message", "검색 엔진 회의").await;

    let mem_ro = Store::open_read_only(DbFile::Memory, dir.path().join("memory.sqlite"))
        .await
        .unwrap();
    let app = SqliteSource::new(app_db.clone());
    let memory = SqliteSource::new(mem_ro);
    assert_eq!(app.head().await.unwrap(), 2);

    let data = dir.path().join("data");
    let set = Arc::new(IndexSet::open(&data, Some(MODEL)).unwrap());
    let embed = Arc::new(FakeEmbed::default());
    let indexer = Indexer::new(set.clone(), Some(embed.clone() as Arc<dyn Embed>));
    let sources: [&dyn OutboxSource; 2] = [&app, &memory];
    indexer.rebuild(&sources).await.unwrap();
    let idx = set.current().unwrap();
    assert_eq!(idx.manifest().cursor("app"), 2);
    assert_eq!(idx.manifest().cursor("memory"), 1);
    let hits = idx.text.search("검색", &Filters::default(), 10).unwrap();
    let mut ids: Vec<String> = hits.into_iter().map(|h| h.id).collect();
    ids.sort();
    assert_eq!(ids, vec!["app:items:t1", "memory:items:m1"]);
    let chat = Filters {
        buckets: vec![Bucket::Chat],
        ..Default::default()
    };
    assert_eq!(outbox_len(&app_db).await, 0);
    assert_eq!(
        idx.text.search("검색", &chat, 10).unwrap()[0].id,
        "memory:items:m1"
    );
    assert_eq!(idx.vectors.len(), 2);

    put_item(&app_db, DbFile::App, "t2", "task", "검색 결과 화면").await;
    app_db
        .write(|tx| {
            tx.execute("DELETE FROM items WHERE id = 't1'", [])
                .map_err(db_err)?;
            outbox(tx, "items", "t1", Op::Delete)
        })
        .await
        .unwrap();
    put_item(&mem_db, DbFile::Memory, "m2", "note", "검색 메모").await;
    assert_eq!(indexer.run_once(&sources).await.unwrap(), 3);
    let mut ids: Vec<String> = idx
        .text
        .search("검색", &Filters::default(), 10)
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        vec!["app:items:t2", "memory:items:m1", "memory:items:m2"]
    );
    assert_eq!(idx.vectors.len(), 1);

    // app 은 색인기가 바로 지우고, memory 는 읽기 전용으로 열어 memory 쪽 정리 작업이 manifest 번호로 지운다.
    assert_eq!(outbox_len(&app_db).await, 0);
    assert_eq!(outbox_len(&mem_db).await, 2);
    assert_eq!(trim_acked(&mem_db, &data.join("index")).await.unwrap(), 2);
    assert_eq!(outbox_len(&mem_db).await, 0);
    assert_eq!(indexer.run_once(&sources).await.unwrap(), 0);

    // memory 연결은 src 항목의 나가는 간선으로 그래프 색인에 들어간다.
    mem_db
        .write(|tx| {
            tx.execute(
                "INSERT INTO links (src, dst, rel, origin) VALUES ('m2', 'm1', 'about', 'test')",
                [],
            )
            .map_err(db_err)?;
            outbox(tx, "items", "m2", Op::Upsert)
        })
        .await
        .unwrap();
    assert_eq!(indexer.run_once(&sources).await.unwrap(), 1);
    let node = idx.graph.node("memory:items:m2").unwrap().unwrap();
    assert_eq!(node.typ.as_deref(), Some("note"));
    let near = idx
        .graph
        .graph_rank(Layer::Sources, &["memory:items:m2".to_string()], 1)
        .unwrap();
    assert!(near.contains(&"memory:items:m1".to_string()), "{near:?}");
}
