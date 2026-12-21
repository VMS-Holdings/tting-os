use std::path::Path;

use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{
    Alert, DbFile, Ms, Op, STORAGE_FULL_KEY, STORAGE_READ_ONLY_KEY, Store, db_err, outbox,
};

async fn open(dir: &Path, file: DbFile) -> Store {
    Store::open(file, dir.join(file.file_name()), dir.join("backup"))
        .await
        .unwrap()
}

#[tokio::test]
async fn writes_are_serialized_and_readers_see_commits() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), DbFile::App).await;
    assert!(db.is_writable());
    assert!(db.alerts().is_empty());
    db.write(|tx| {
        tx.execute(
            "INSERT INTO chat_sessions (id, kind, claude_session_id, date, started_at, last_at) VALUES ('s', 'app', 'c', '2026-12-14', ?1, ?1)",
            [Ms::now()],
        )
        .map_err(db_err)
    })
    .await
    .unwrap();

    // 세션 순번을 잠금 안에서 매기므로 동시에 넣어도 어긋나지 않는다.
    let mut tasks = Vec::new();
    for i in 0..32 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            db.write(move |tx| {
                let next: i64 = tx
                    .query_row(
                        "SELECT coalesce(max(seq), 0) + 1 FROM chat_messages WHERE session_id = 's'",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(db_err)?;
                tx.execute(
                    "INSERT INTO chat_messages (session_id, seq, role, text, at) VALUES ('s', ?1, 'user', ?2, ?3)",
                    params![next, format!("m{i}"), Ms::now()],
                )
                .map_err(db_err)?;
                outbox(tx, "chat_messages", &format!("s/{next}"), Op::Upsert)
            })
            .await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    let (n, max): (i64, i64) = db
        .read(|c| {
            c.query_row("SELECT count(*), max(seq) FROM chat_messages", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db_err)
        })
        .await
        .unwrap();
    assert_eq!((n, max), (32, 32));

    let rows = db.outbox_since(0, 10).await.unwrap();
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0].table, "chat_messages");
    assert_eq!(rows[0].op, Op::Upsert);
    assert_eq!(db.outbox_ack(rows[9].seq).await.unwrap(), 10);
    let rest = db.outbox_since(0, 100).await.unwrap();
    assert_eq!(rest.len(), 22);
    assert!(rest[0].seq > rows[9].seq);
}

#[tokio::test]
async fn failed_closure_rolls_back_with_its_outbox_row() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), DbFile::Memory).await;
    let err = db
        .write(|tx| {
            tx.execute(
                "INSERT INTO subscriptions (id, source, account, kind, scope_id) VALUES ('a', 'slack', 'w', 'channel', 'C1')",
                [],
            )
            .map_err(db_err)?;
            outbox(tx, "subscriptions", "a", Op::Upsert)?;
            Err::<(), _>(tting_task_manager_base::AppError::invalid("stop"))
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), "invalid");
    let n: i64 = db
        .read(|c| {
            c.query_row(
                "SELECT (SELECT count(*) FROM subscriptions) + (SELECT count(*) FROM outbox)",
                [],
                |r| r.get(0),
            )
            .map_err(db_err)
        })
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn readers_cannot_write_and_constraints_map_to_codes() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), DbFile::App).await;
    let err = db
        .read(|c| c.execute("DELETE FROM items", []).map_err(db_err))
        .await
        .unwrap_err();
    assert_eq!(err.code(), "internal");

    let insert = |tx: &tting_task_manager_db::rusqlite::Transaction<'_>| {
        tx.execute(
            "INSERT INTO items (id, kind, source, source_id, workspace) VALUES ('t1', 'task', 'manual', 'x', 'w')",
            [],
        )
        .map_err(db_err)
    };
    db.write(insert).await.unwrap();
    assert_eq!(db.write(insert).await.unwrap_err().code(), "conflict");
    let missing = db
        .read(|c| {
            c.query_row("SELECT id FROM items WHERE id = 'nope'", [], |r| {
                r.get::<_, String>(0)
            })
            .map_err(db_err)
        })
        .await
        .unwrap_err();
    assert_eq!(missing.code(), "not_found");
    // foreign_keys = ON
    let fk = db
        .write(|tx| {
            tx.execute(
                "INSERT INTO item_decisions (item_id, action) VALUES ('ghost', 'today')",
                [],
            )
            .map_err(db_err)
        })
        .await
        .unwrap_err();
    assert_eq!(fk.code(), "internal");

    let ro = Store::open_read_only(DbFile::App, dir.path().join("app.sqlite"))
        .await
        .unwrap();
    let n: i64 = ro
        .read(|c| {
            c.query_row("SELECT count(*) FROM items", [], |r| r.get(0))
                .map_err(db_err)
        })
        .await
        .unwrap();
    assert_eq!(n, 1);
    let err = ro.outbox_ack(1).await.unwrap_err();
    assert_eq!(err.key(), Some(STORAGE_READ_ONLY_KEY));
}

#[tokio::test]
async fn disk_full_stops_writes_and_alerts() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), DbFile::App).await;
    let mut alerts = db.watch_alerts();
    let err = db
        .write(|tx| {
            let pages: i64 = tx
                .query_row("PRAGMA page_count", [], |r| r.get(0))
                .map_err(db_err)?;
            tx.query_row(&format!("PRAGMA max_page_count = {pages}"), [], |_| Ok(()))
                .map_err(db_err)?;
            for i in 0..2000 {
                tx.execute(
                    "INSERT INTO search_log (surface, query, hits) VALUES ('cmdk', ?1, 0)",
                    [format!("{i:0>200}")],
                )
                .map_err(db_err)?;
            }
            Ok(())
        })
        .await
        .unwrap_err();
    assert_eq!(err.key(), Some(STORAGE_FULL_KEY));
    alerts.changed().await.unwrap();
    assert_eq!(db.alerts(), vec![Alert::DiskFull]);
    let again = db.write(|_| Ok(())).await.unwrap_err();
    assert_eq!(again.key(), Some(STORAGE_FULL_KEY));
}

#[tokio::test]
async fn corrupt_file_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.sqlite"), vec![7u8; 8192]).unwrap();
    let db = open(dir.path(), DbFile::App).await;
    assert!(!db.is_writable());
    assert_eq!(db.alerts(), vec![Alert::Corrupt]);
    let err = db.write(|_| Ok(())).await.unwrap_err();
    assert_eq!(err.key(), Some(STORAGE_READ_ONLY_KEY));
}

#[tokio::test]
async fn newer_schema_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memory.sqlite");
    {
        let c = tting_task_manager_db::rusqlite::Connection::open(&path).unwrap();
        c.pragma_update(None, "user_version", 999).unwrap();
    }
    let db = open(dir.path(), DbFile::Memory).await;
    assert_eq!(
        db.alerts(),
        vec![Alert::TooNew {
            found: 999,
            known: DbFile::Memory.schema_version()
        }]
    );
}

#[tokio::test]
async fn daily_backup_once_per_day() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), DbFile::App).await;
    db.write(|tx| {
        tx.execute(
            "INSERT INTO trigger_cursors (feed, cursor) VALUES ('activities', '42')",
            [],
        )
        .map_err(db_err)
    })
    .await
    .unwrap();
    let root = dir.path().join("backup");
    let made = db.backup_daily(root.clone()).await.unwrap().unwrap();
    assert!(made.ends_with("app.sqlite"));
    assert_eq!(db.backup_daily(root).await.unwrap(), None);
    let snap = tting_task_manager_db::rusqlite::Connection::open(&made).unwrap();
    let cursor: String = snap
        .query_row("SELECT cursor FROM trigger_cursors", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cursor, "42");
}
