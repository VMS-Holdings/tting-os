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

    /// 「답 옴」 열이 생기기 전에 끝난 답은 끝난 때(`answered_at`)가 비어 있다: 업데이트한 직후 옛 답이 안 읽은 답으로 뜨지 않는다.
    #[test]
    fn answers_from_before_the_seen_columns_have_no_end_time() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(DbFile::App);
        let at = all
            .iter()
            .position(|m| m.name.ends_with("_chat_seen.sql"))
            .unwrap();
        let mut c = conn();
        apply(&mut c, DbFile::App, &all[..at], dir.path()).unwrap();
        c.execute_batch(
            "INSERT INTO items (id, kind, source, source_id) VALUES ('T1', 'task', 'app', 'T1');
             INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, started_at, last_at, turns)
               VALUES ('S1', 'app', 'u1', 'T1', '2026-12-19', 1, 9, 3);
             INSERT INTO chat_messages (session_id, seq, role, text, at) VALUES ('S1', 1, 'assistant', 'old answer', 9);",
        )
        .unwrap();
        apply(&mut c, DbFile::App, all, dir.path()).unwrap();
        let times: (Option<i64>, Option<i64>) = c
            .query_row(
                "SELECT answered_at, seen_at FROM chat_sessions WHERE id = 'S1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(times, (None, None));
    }

    /// 토큰 열이 생기기 전의 대화는 쓴 양이 0 이고 맞춘 적이 없다: 처음 열 때 기록 파일에서 센다.
    #[test]
    fn sessions_from_before_the_token_columns_are_not_counted_yet() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(DbFile::App);
        let at = all
            .iter()
            .position(|m| m.name.ends_with("_session_tokens.sql"))
            .unwrap();
        let mut c = conn();
        apply(&mut c, DbFile::App, &all[..at], dir.path()).unwrap();
        c.execute_batch(
            "INSERT INTO chat_sessions (id, kind, claude_session_id, date, started_at, last_at, turns, cost_usd)
               VALUES ('S1', 'run', 'u1', '2026-12-23', 1, 9, 8, 28.17);",
        )
        .unwrap();
        apply(&mut c, DbFile::App, all, dir.path()).unwrap();
        let (spent, unknown, cost): (i64, bool, f64) = c
            .query_row(
                "SELECT tokens_input + tokens_output + tokens_cache_write + tokens_cache_read,
                        COALESCE(cli_tokens_input, cli_tokens_output, cli_tokens_cache_write, cli_tokens_cache_read,
                                 context_tokens, context_max, context_parts) IS NULL, cost_usd
                 FROM chat_sessions WHERE id = 'S1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((spent, unknown, cost), (0, true, 28.17));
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

    #[test]
    fn workspace_columns_come_back_and_projects_point_into_default() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(DbFile::App);
        let at = all
            .iter()
            .position(|m| m.name.starts_with("0023_"))
            .unwrap();
        let mut c = conn();
        apply(&mut c, DbFile::App, &all[..at], dir.path()).unwrap();
        c.execute_batch(
            "INSERT INTO items (id, kind, source, source_id, project) VALUES ('T1', 'task', 'app', 'T1', 'web'), ('T2', 'task', 'app', 'T2', NULL);
             INSERT INTO runs (id, task_id, state, project, started_at, updated_at) VALUES ('R1', 'T1', 'done', 'web', 1, 2);
             INSERT INTO window_folder_kinds (id, name, emoji, sort) VALUES ('k1', 'Bugs', '🐞', 100);
             INSERT INTO window_folders (id, project, kind, name) VALUES ('F1', 'web', 'project', 'web'), ('F2', NULL, 'k1', 'Inbox');
             INSERT INTO window_icon_cells (container, entry, cell_x, cell_y) VALUES ('desktop', 'folder:F2', 1, 0);",
        )
        .unwrap();
        apply(&mut c, DbFile::App, all, dir.path()).unwrap();
        let one = |sql: &str| -> Option<String> { c.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            one("SELECT workspace FROM items WHERE id = 'T1'").as_deref(),
            Some("default")
        );
        assert_eq!(
            one("SELECT project FROM items WHERE id = 'T1'").as_deref(),
            Some("default/web")
        );
        assert_eq!(one("SELECT project FROM items WHERE id = 'T2'"), None);
        assert_eq!(
            one("SELECT project FROM runs WHERE id = 'R1'").as_deref(),
            Some("default/web")
        );
        assert_eq!(
            one("SELECT project FROM window_folders WHERE id = 'F1'").as_deref(),
            Some("default/web")
        );
        assert_eq!(
            one("SELECT workspace FROM window_folders WHERE id = 'F2'").as_deref(),
            Some("default")
        );
        assert_eq!(
            one("SELECT workspace FROM window_folder_kinds WHERE id = 'k1'").as_deref(),
            Some("default")
        );
        assert_eq!(
            one("SELECT workspace FROM window_folder_kinds WHERE id = 'project'"),
            None
        );
        assert_eq!(
            one("SELECT workspace FROM window_icon_cells WHERE entry = 'folder:F2'").as_deref(),
            Some("default")
        );
    }
    #[test]
    fn runs_of_already_hidden_tasks_count_as_deleted_with_them() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(DbFile::App);
        let at = all
            .iter()
            .position(|m| m.name.starts_with("0032_"))
            .unwrap();
        let mut c = conn();
        apply(&mut c, DbFile::App, &all[..at], dir.path()).unwrap();
        c.execute_batch(
            "INSERT INTO items (id, kind, source, source_id, workspace, invalid_at) VALUES
               ('T1', 'task', 'app', 'T1', 'w', 7), ('T2', 'task', 'app', 'T2', 'w', NULL);
             INSERT INTO runs (id, task_id, state, started_at, updated_at, finished_at) VALUES
               ('R1', 'T1', 'working', 1, 2, NULL), ('R2', 'T1', 'done', 1, 2, 3), ('R3', 'T2', 'working', 1, 2, NULL);",
        )
        .unwrap();
        apply(&mut c, DbFile::App, &all[..=at], dir.path()).unwrap();
        let of = |id: &str| -> (String, Option<i64>, Option<i64>) {
            c.query_row(
                "SELECT state, deleted_at, finished_at FROM runs WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        assert_eq!(of("R1"), ("stopped".into(), Some(7), Some(2)));
        assert_eq!(of("R2"), ("done".into(), Some(7), Some(3)));
        assert_eq!(of("R3"), ("working".into(), None, None));
    }
}
