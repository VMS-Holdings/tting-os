//! 플러그인 저장소 `<data>/plugins/<id>/<id>.sqlite`. 묶음의 `migrations/NNNN_*.sql` 을 `user_version` 순번으로 이 파일에만 적용한다.
//! 플러그인은 이 파일을 직접 열고(경로는 `TTING_TASK_MANAGER_PLUGIN_DB` · `host.db_path`), 앱 데이터는 `host.*` 역요청으로만 받는다.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::Paths;
use tting_task_manager_db::rusqlite::{Connection, TransactionBehavior};

const MIGRATIONS_DIR: &str = "migrations";
/// 플러그인 임시 폴더. 샌드박스 안에서는 시스템 임시 폴더에 쓸 수 없다.
pub(crate) const TMP_DIR: &str = "tmp";
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
struct Migration {
    version: u32,
    name: String,
    sql: String,
}

/// 데이터 폴더 · 임시 폴더 · 저장소 파일을 만들고 마이그레이션을 적용한다. 앱 서버와 CLI 심이 플러그인을 띄우기 전에 부른다.
pub(crate) fn prepare(paths: &Paths, id: &str, bundle: &Path) -> AppResult<PathBuf> {
    let failed = |e: &dyn std::fmt::Display| {
        AppError::unavailable(format!("{id} storage: {e}"))
            .with_key("server.error.plugin_storage_failed", vars(&[("id", id)]))
    };
    std::fs::create_dir_all(paths.plugin_data_dir(id).join(TMP_DIR)).map_err(|e| failed(&e))?;
    let file = paths.plugin_db_file(id);
    let list = read_migrations(&bundle.join(MIGRATIONS_DIR)).map_err(|e| failed(&e))?;
    let mut conn = Connection::open(&file).map_err(|e| failed(&e))?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(|e| failed(&e))?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| failed(&e))?;
    apply(&mut conn, id, &list).map_err(|e| failed(&e))?;
    Ok(file)
}

fn read_migrations(dir: &Path) -> Result<Vec<Migration>, String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut list = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".sql") else {
            continue;
        };
        let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
        let version = digits
            .parse::<u32>()
            .map_err(|_| format!("migration {name} must start with its number"))?;
        let sql = std::fs::read_to_string(e.path()).map_err(|e| format!("{name}: {e}"))?;
        list.push(Migration { version, name, sql });
    }
    list.sort_by_key(|m| m.version);
    for (i, m) in list.iter().enumerate() {
        if m.version != i as u32 + 1 {
            return Err(format!("migration {} breaks the 1, 2, 3 … order", m.name));
        }
    }
    Ok(list)
}

/// 한 트랜잭션. 실패하면 파일은 그대로다. 앱 서버와 CLI 심이 동시에 불러도 `BEGIN IMMEDIATE` 로 한쪽만 올린다.
fn apply(conn: &mut Connection, id: &str, list: &[Migration]) -> Result<(), String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let found: u32 = tx
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let known = list.len() as u32;
    if found > known {
        // 새 버전이 올린 파일로 이전 버전을 되살릴 때. 마이그레이션은 더하기만 하도록 플러그인 규칙으로 둔다.
        tracing::warn!(plugin = %id, found, known, "plugin storage is newer than this bundle");
        return Ok(());
    }
    for m in &list[found as usize..] {
        tx.execute_batch(&m.sql)
            .map_err(|e| format!("{}: {e}", m.name))?;
        tx.pragma_update(None, "user_version", m.version)
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    if found < known {
        tracing::info!(plugin = %id, from = found, to = known, "plugin storage migrated");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(MIGRATIONS_DIR)).unwrap();
        for (n, sql) in files {
            std::fs::write(d.path().join(MIGRATIONS_DIR).join(n), sql).unwrap();
        }
        d
    }

    fn version(p: &Path) -> u32 {
        Connection::open(p)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn applies_in_order_once_and_only_to_its_own_file() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        let b = bundle(&[
            ("0002_more.sql", "ALTER TABLE t ADD COLUMN y INTEGER;"),
            ("0001_init.sql", "CREATE TABLE t (x INTEGER) STRICT;"),
            ("README.md", "not sql"),
        ]);
        let file = prepare(&paths, "hello", b.path()).unwrap();
        assert_eq!(file, paths.data_dir().join("plugins/hello/hello.sqlite"));
        assert_eq!(version(&file), 2);
        assert!(paths.plugin_data_dir("hello").join(TMP_DIR).is_dir());
        prepare(&paths, "hello", b.path()).unwrap();
        assert_eq!(version(&file), 2);
        assert!(!paths.app_db_file().exists());
        let mode: String = Connection::open(&file)
            .unwrap()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn failed_migration_leaves_the_file_as_it_was() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        let good = bundle(&[("0001_init.sql", "CREATE TABLE t (x INTEGER) STRICT;")]);
        let file = prepare(&paths, "p", good.path()).unwrap();
        let bad = bundle(&[
            ("0001_init.sql", "CREATE TABLE t (x INTEGER) STRICT;"),
            (
                "0002_bad.sql",
                "CREATE TABLE u (y INTEGER); INSERT INTO nope VALUES (1);",
            ),
        ]);
        let e = prepare(&paths, "p", bad.path()).unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_storage_failed"));
        assert_eq!(version(&file), 1);
        let u: i64 = Connection::open(&file)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'u'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(u, 0);
    }

    #[test]
    fn rejects_gaps_and_unnumbered_files_and_tolerates_newer_files() {
        assert!(
            read_migrations(
                bundle(&[("0002_x.sql", "")])
                    .path()
                    .join(MIGRATIONS_DIR)
                    .as_path()
            )
            .is_err()
        );
        assert!(
            read_migrations(
                bundle(&[("init.sql", "")])
                    .path()
                    .join(MIGRATIONS_DIR)
                    .as_path()
            )
            .is_err()
        );
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        let two = bundle(&[
            ("0001_a.sql", "CREATE TABLE a (x INTEGER) STRICT;"),
            ("0002_b.sql", "CREATE TABLE b (x INTEGER) STRICT;"),
        ]);
        prepare(&paths, "p", two.path()).unwrap();
        let none = tempfile::tempdir().unwrap();
        let file = prepare(&paths, "p", none.path()).unwrap();
        assert_eq!(
            version(&file),
            2,
            "이전 묶음으로 되돌려도 파일을 건드리지 않는다"
        );
    }
}
