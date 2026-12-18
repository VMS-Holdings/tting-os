//! `apps/db/sqlite/<파일>/NNNN_*.sql` 을 `PRAGMA user_version` 순번으로 한 트랜잭션에 적용한다.

use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

use super::{Alert, DbFile, ops};

pub(crate) struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/sqlite_migrations.rs"));

pub(crate) fn list(file: DbFile) -> &'static [Migration] {
    match file {
        DbFile::App => APP,
        DbFile::Memory => MEMORY,
    }
}

pub(crate) fn user_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// 실패하면 아무것도 바꾸지 않고 알림을 돌려준다. 이미 쓰던 파일이면 적용 전에 `backup_dir` 에 스냅샷을 남긴다.
pub(crate) fn apply(
    conn: &mut Connection,
    file: DbFile,
    list: &[Migration],
    backup_dir: &Path,
) -> Result<(), Alert> {
    let fail = |e: &dyn std::fmt::Display| Alert::MigrationFailed(e.to_string());
    let known = list.len() as u32;
    let found = user_version(conn).map_err(|e| fail(&e))?;
    if found > known {
        return Err(Alert::TooNew { found, known });
    }
    if found == known {
        return Ok(());
    }
    if found > 0 {
        let snap = ops::day_dir(backup_dir).join(format!("{}.v{found}.sqlite", file.name()));
        ops::vacuum_into(conn, &snap).map_err(|e| fail(&e))?;
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| fail(&e))?;
    for m in &list[found as usize..] {
        tx.execute_batch(m.sql)
            .map_err(|e| fail(&format!("{}: {e}", m.name)))?;
        tx.pragma_update(None, "user_version", m.version)
            .map_err(|e| fail(&e))?;
    }
    let broken: Option<String> = tx
        .query_row("PRAGMA foreign_key_check", [], |r| r.get(0))
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
        .map_err(|e| fail(&e))?;
    if let Some(table) = broken {
        return Err(fail(&format!("foreign key check failed in {table}")));
    }
    tx.commit().map_err(|e| fail(&e))?;
    tracing::info!(
        db = file.name(),
        from = found,
        to = known,
        "sqlite migrated"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        c
    }

    #[test]
    fn shipped_migrations_apply_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        for file in [DbFile::App, DbFile::Memory] {
            let mut c = conn();
            apply(&mut c, file, list(file), dir.path()).unwrap();
            assert_eq!(user_version(&c).unwrap(), file.schema_version());
            let loose: i64 = c
                .query_row(
                    "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND sql NOT LIKE '%STRICT'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(loose, 0, "{} has non-STRICT tables", file.name());
            apply(&mut c, file, list(file), dir.path()).unwrap();
        }
    }

    #[test]
    fn old_design_comments_move_onto_the_run_preview() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(DbFile::App);
        let at = all
            .iter()
            .position(|m| m.name.starts_with("0017_"))
            .unwrap();
        let mut c = conn();
        apply(&mut c, DbFile::App, &all[..at], dir.path()).unwrap();
        c.execute_batch(
            "INSERT INTO items (id, kind, source, source_id, workspace) VALUES ('T1', 'task', 'app', 'T1', 'w');
             INSERT INTO runs (id, task_id, state, preview, started_at, updated_at) VALUES ('R1', 'T1', 'waiting', '/x/p.html', 1, 2);
             INSERT INTO runs (id, task_id, state, started_at, updated_at) VALUES ('R2', 'T1', 'done', 1, 2);
             INSERT INTO preview_comments (id, task_id, n, run_id, anchor, body, sent_at, sent_to, created_at)
               VALUES ('C1', 'T1', 1, 'R1', 'card', 'bigger', 5, 'run:R1', 3);",
        )
        .unwrap();
        apply(&mut c, DbFile::App, all, dir.path()).unwrap();
        let (pid, path, kind, origin): (String, String, String, String) = c
            .query_row(
                "SELECT id, path, kind, origin FROM previews WHERE run_id = 'R1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            (path.as_str(), kind.as_str(), origin.as_str()),
            ("/x/p.html", "html", "handed")
        );
        let (cp, anchor, sent): (String, String, i64) = c
            .query_row(
                "SELECT preview_id, anchor, sent_at FROM preview_comments WHERE id = 'C1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((cp, anchor.as_str(), sent), (pid, "card", 5));
        let n: i64 = c
            .query_row("SELECT count(*) FROM previews", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn failed_migration_leaves_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let good = Migration {
            version: 1,
            name: "0001_a",
            sql: "CREATE TABLE a (x INTEGER) STRICT;",
        };
        let bad = Migration {
            version: 2,
            name: "0002_b",
            sql: "CREATE TABLE b (y INTEGER) STRICT; INSERT INTO nope VALUES (1);",
        };
        let mut c = conn();
        apply(&mut c, DbFile::App, std::slice::from_ref(&good), dir.path()).unwrap();
        let list = [good, bad];
        let err = apply(&mut c, DbFile::App, &list, dir.path()).unwrap_err();
        assert!(matches!(err, Alert::MigrationFailed(ref m) if m.starts_with("0002_b")));
        assert_eq!(user_version(&c).unwrap(), 1);
        let b: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(b, 0);
        assert!(
            ops::day_dir(dir.path()).join("app.v1.sqlite").is_file(),
            "snapshot before upgrading"
        );
        assert_eq!(
            apply(&mut c, DbFile::App, &list[..0], dir.path()).unwrap_err(),
            Alert::TooNew { found: 1, known: 0 }
        );
    }
}
