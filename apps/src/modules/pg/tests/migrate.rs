//! 옛 Postgres 를 실제 사이드카로 채워 전환한다. `TTING_OS_TEST_PG_BIN=<pg/bin>` 일 때만.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use tting_os_config::Paths;
use tting_os_db::rusqlite;
use tting_os_pg::migrate::{self, Outcome, Plan};

const APP_SQL: &str = include_str!("fixtures/app.sql");
const MEMORY_SQL: &str = include_str!("fixtures/memory.sql");

struct Env {
    dir: tempfile::TempDir,
    bin: PathBuf,
}

impl Env {
    fn new() -> Option<Self> {
        let bin = std::env::var_os("TTING_OS_TEST_PG_BIN")?.into();
        let dir = tempfile::Builder::new().prefix("tpm").tempdir().unwrap();
        Some(Self { dir, bin })
    }

    fn paths(&self) -> Paths {
        Paths::at(self.dir.path().join("h"), self.dir.path())
    }

    fn sock(&self) -> PathBuf {
        self.dir.path().join("s")
    }

    fn plan(&self) -> Plan {
        Plan {
            paths: self.paths(),
            bin: self.bin.clone(),
            socket_dir: self.sock(),
        }
    }

    /// 옛 앱이 하던 대로 띄우고 `app` · `memory` 스키마와 행을 넣은 뒤 내린다.
    fn seed(&self, app: &str, memory: &str) {
        let port = free_port();
        let pg = tting_os_pg::start(tting_os_pg::Options {
            bin: self.bin.clone(),
            data: self.paths().pg_data_dir(),
            socket_dir: self.sock(),
            port,
            log: self.dir.path().join("seed.log"),
        })
        .expect("start");
        for (db, sql) in [("app", app), ("memory", memory)] {
            self.psql(pg.port(), "postgres", &format!("CREATE DATABASE {db};"));
            self.psql(pg.port(), db, sql);
        }
        pg.stop();
    }

    fn psql(&self, port: u16, db: &str, sql: &str) {
        let mut c = Command::new(
            self.bin
                .join(format!("psql{}", std::env::consts::EXE_SUFFIX)),
        )
        .args(["-X", "-q", "-v", "ON_ERROR_STOP=1", "-h"])
        .arg(self.sock())
        .args([
            "-p",
            &port.to_string(),
            "-U",
            "tting_os",
            "-d",
            db,
            "-f",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
        c.stdin.take().unwrap().write_all(sql.as_bytes()).unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn sqlite(&self, file: tting_os_db::DbFile) -> Connection {
        Connection::open(file.path(&self.paths())).unwrap()
    }
}

const APP_ROWS: &str = "
INSERT INTO items (id, kind, title, body, source, source_id, workspace, status, due, tags, meta, created_at)
VALUES ('T1', 'task', '한글 제목 · 日本語', E'줄\\n바꿈 \"따옴표\" \\\\', 'notion', 'n-1', 'ws', 'todo', '2026-12-15',
        ARRAY['ask', '태그'], '{\"thread_key\": \"c:1\", \"n\": 2, \"s\": \"str\"}', '2026-12-14T03:04:05.678Z'),
       ('T2', 'task', NULL, NULL, 'linear', 'l-1', 'ws', 'done', NULL, '{}', '{}', NULL);
INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, started_at, last_at, cost_usd, engine_started, merged_sent)
VALUES ('S1', 'app', 'c-1', 'T1', '2026-12-14', now(), now(), 0.1234, true, ARRAY['m1']);
INSERT INTO chat_messages (session_id, seq, role, text, meta, at) VALUES ('S1', 1, 'user', '안녕', '{}', now());
INSERT INTO run_schedules (id, title, recur, created_at) VALUES ('R1', '매주', '{\"kind\": \"daily\", \"at_minute\": 540}', now());
INSERT INTO knowledge_candidates (id, vault, type, title, content_hash, origin, sources) VALUES ('K1', 'default', 'fact', '사실', 'h', 'remember', '[{\"ref\": \"T1\"}]');
INSERT INTO truth_judgments (subject, verdict, decided_by) VALUES ('K1', 'confirmed', 'human'), ('K1', 'disputed', 'judge');
INSERT INTO oauth_clients (id, provider, method, client_id) VALUES ('O1', 'linear', 'my_app', 'cid');
";

const MEMORY_ROWS: &str = "
INSERT INTO items (id, kind, title, source, source_id, meta, tags) VALUES
  ('M1', 'message', '노션 원문', 'notion', 'p-1', '{\"channel_id\": \"C1\"}', ARRAY['x']),
  ('M2', 'page', 'second', 'notion', 'p-2', '{}', '{}');
INSERT INTO links (src, dst, rel, origin) VALUES ('M1', 'M2', 'ref', 'sync');
INSERT INTO identities (person_id, source, account_id, origin, confirmed) VALUES ('p1', 'slack', 'U1', 'seed', true);
INSERT INTO collect_runs (subscription_id, status, started_at, counts) VALUES ('sub', 'ok', now(), '{\"items\": 3}');
INSERT INTO enrich_runs (stage, cost_usd) VALUES ('digest', 1.5);
";

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

fn count(c: &Connection, table: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn exists(p: &Path) -> bool {
    p.exists()
}

#[test]
fn moves_rows_and_is_idempotent() {
    let Some(env) = Env::new() else { return };
    env.seed(
        &format!("{APP_SQL}{APP_ROWS}"),
        &format!("{MEMORY_SQL}{MEMORY_ROWS}"),
    );
    let paths = env.paths();
    std::fs::create_dir_all(paths.index_dir()).unwrap();
    Connection::open(paths.app_db_file())
        .unwrap()
        .execute_batch("CREATE TABLE stale (x INTEGER)")
        .unwrap();

    let Outcome::Moved(counts) = migrate::run(&env.plan()).unwrap() else {
        panic!("expected moved");
    };
    let n = |db: &str, t: &str| {
        counts
            .iter()
            .find(|c| c.db == db && c.table == t)
            .unwrap()
            .rows
    };
    assert_eq!(n("app", "items"), 2);
    assert_eq!(n("app", "truth_judgments"), 2);
    assert_eq!(n("app", "runs"), 0);
    assert_eq!(n("memory", "links"), 1);

    assert!(!exists(&paths.pg_data_dir()));
    assert!(exists(&paths.data_dir().join("pg.migrated")));
    assert!(
        !exists(&paths.index_dir()),
        "index is rebuilt from the new files"
    );
    let kept = tting_os_db::day_dir(&paths.backup_dir()).join("app.sqlite.before-pg");
    assert!(exists(&kept), "the previous app.sqlite is kept");

    let app = env.sqlite(tting_os_db::DbFile::App);
    assert_eq!(count(&app, "items"), 2);
    assert_eq!(count(&app, "outbox"), 0);
    let (title, body, due, tags, meta, created): (String, String, String, String, String, i64) =
        app.query_row(
            "SELECT title, body, due, tags, meta, created_at FROM items WHERE id = 'T1'",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(title, "한글 제목 · 日本語");
    assert_eq!(body, "줄\n바꿈 \"따옴표\" \\");
    assert_eq!(due, "2026-12-15");
    assert_eq!(tags, r#"["ask","태그"]"#);
    let meta: serde_json::Value = serde_json::from_str(&meta).unwrap();
    assert_eq!(
        meta,
        serde_json::json!({"thread_key": "c:1", "n": 2, "s": "str"})
    );
    assert_eq!(created, 1_797_217_445_678);
    let (cost, started, sent): (f64, i64, String) = app
        .query_row(
            "SELECT cost_usd, engine_started, merged_sent FROM chat_sessions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert!((cost - 0.1234).abs() < 1e-9);
    assert_eq!((started, sent.as_str()), (1, r#"["m1"]"#));
    let ids: Vec<i64> = app
        .prepare("SELECT id FROM truth_judgments ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(ids, [1, 2]);
    let v: u32 = app
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, tting_os_db::DbFile::App.schema_version());

    let mem = env.sqlite(tting_os_db::DbFile::Memory);
    let (channel, confirmed, counts_json): (String, i64, String) = mem
        .query_row(
            "SELECT i.channel_id, d.confirmed, c.counts FROM items i, identities d, collect_runs c WHERE i.id = 'M1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (channel.as_str(), confirmed, counts_json.as_str()),
        ("C1", 1, r#"{"items":3}"#)
    );

    assert_eq!(migrate::run(&env.plan()).unwrap(), Outcome::Nothing);
    assert_eq!(count(&env.sqlite(tting_os_db::DbFile::App), "items"), 2);
}

#[test]
fn unknown_table_fails_and_leaves_postgres() {
    let Some(env) = Env::new() else { return };
    env.seed(
        &format!("{APP_SQL}{APP_ROWS}CREATE TABLE stray (x int); INSERT INTO stray VALUES (1);"),
        MEMORY_SQL,
    );
    let paths = env.paths();
    let e = migrate::run(&env.plan()).unwrap_err();
    assert!(e.to_string().contains("stray"), "{e}");
    assert!(exists(&paths.pg_data_dir().join("PG_VERSION")));
    assert!(!exists(&paths.app_db_file()));
    assert!(!exists(&paths.data_dir().join("app.sqlite.migrating")));
    // 다시 해도 같은 자리에서 멈춘다 (pg 폴더를 건드리지 않았다).
    assert!(migrate::run(&env.plan()).is_err());
}

#[test]
fn empty_postgres_is_just_retired() {
    let Some(env) = Env::new() else { return };
    env.seed(APP_SQL, MEMORY_SQL);
    let paths = env.paths();
    assert_eq!(migrate::run(&env.plan()).unwrap(), Outcome::Cleaned);
    assert!(!exists(&paths.pg_data_dir()));
    assert!(!exists(&paths.app_db_file()));
    assert!(!exists(&paths.memory_db_file()));
}

#[test]
fn old_weekly_schedules_get_a_recur() {
    let Some(env) = Env::new() else { return };
    let before_0711 = APP_SQL.split("-- 0711_").next().unwrap();
    env.seed(
        &format!(
            "{before_0711}
INSERT INTO items (id, kind, source, source_id, workspace) VALUES ('T1', 'task', 'app', 'a', 'ws');
INSERT INTO run_schedules (id, title, weekdays, at_minute, created_at) VALUES ('R1', '월수', '{{1,3}}', 600, now());"
        ),
        MEMORY_SQL,
    );
    assert!(matches!(
        migrate::run(&env.plan()).unwrap(),
        Outcome::Moved(_)
    ));
    let recur: String = env
        .sqlite(tting_os_db::DbFile::App)
        .query_row("SELECT recur FROM run_schedules", [], |r| r.get(0))
        .unwrap();
    let recur: serde_json::Value = serde_json::from_str(&recur).unwrap();
    assert_eq!(
        recur,
        serde_json::json!({"kind": "weekly", "weekdays": [1, 3], "at_minute": 600})
    );
}

/// 실제 데이터 사본으로 리허설: `TTING_OS_MIGRATE_HOME=<복사한 ~/.tting> TTING_OS_TEST_PG_BIN=<pg/bin>
/// cargo test -p tting-os-pg --test migrate rehearsal -- --ignored --nocapture`
#[test]
#[ignore]
fn rehearsal() {
    let (Some(home), Some(bin)) = (
        std::env::var_os("TTING_OS_MIGRATE_HOME"),
        std::env::var_os("TTING_OS_TEST_PG_BIN"),
    ) else {
        return;
    };
    let sock = tempfile::Builder::new().prefix("tpr").tempdir().unwrap();
    let plan = Plan {
        paths: Paths::at(PathBuf::from(home), PathBuf::from(".")),
        bin: bin.into(),
        socket_dir: sock.path().to_path_buf(),
    };
    match migrate::run(&plan).unwrap() {
        Outcome::Moved(counts) => {
            for c in counts {
                println!("{}\t{}\t{}", c.db, c.table, c.rows);
            }
        }
        other => println!("{other:?}"),
    }
}
