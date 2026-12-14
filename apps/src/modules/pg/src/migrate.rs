//! 이미 나간 내장 Postgres(`~/.tting/data/pg`)의 원본 표를 `app.sqlite` · `memory.sqlite` 로 한 번 옮긴다.
//! 표마다 행 수가 맞아야 SQLite 파일을 바꿔 달고 폴더를 `pg.migrated` 로 바꾼다. 틀리면 아무것도 바꾸지 않아 다음 시작에 다시 한다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};
use tting_os_config::Paths;
use tting_os_db::DbFile;
use tting_os_db::rusqlite::{Connection, types::Value as Sql};

use crate::{Embedded, Options};

/// 옮긴 뒤 이름. 다음 릴리스가 지운다.
pub const MIGRATED_DIR: &str = "pg.migrated";
const SOURCES: [DbFile; 2] = [DbFile::App, DbFile::Memory];
/// sqlx 가 남긴 표와 파생 색인용 표는 옮기지 않는다.
const SKIP_PG: [&str; 1] = ["_sqlx_migrations"];
const SKIP_SQLITE: [&str; 2] = ["outbox", "sqlite_sequence"];

pub struct Plan {
    pub paths: Paths,
    pub bin: PathBuf,
    pub socket_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 옛 Postgres 폴더가 없다.
    Nothing,
    /// 옮길 행이 없어 폴더만 치웠다.
    Cleaned,
    Moved(Vec<TableCount>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableCount {
    pub db: &'static str,
    pub table: String,
    pub rows: u64,
}

pub fn needed(paths: &Paths) -> bool {
    paths.pg_data_dir().is_dir()
}

pub fn run(plan: &Plan) -> AppResult<Outcome> {
    let pg = plan.paths.pg_data_dir();
    if !pg.is_dir() {
        return Ok(Outcome::Nothing);
    }
    if !pg.join("PG_VERSION").is_file() {
        retire(&pg)?;
        return Ok(Outcome::Cleaned);
    }
    let server = crate::start(Options {
        bin: plan.bin.clone(),
        data: pg.clone(),
        socket_dir: plan.socket_dir.clone(),
        port: free_port()?,
        log: plan.paths.logs_dir().join("postgres.log"),
    })?;
    let staged = SOURCES
        .iter()
        .map(|&f| stage(&server, f, &f.path(&plan.paths)))
        .collect::<AppResult<Vec<_>>>();
    server.stop();
    let staged = match staged {
        Ok(s) => s,
        Err(e) => {
            for f in SOURCES {
                remove_sqlite(&temp_path(&f.path(&plan.paths)));
            }
            return Err(e);
        }
    };
    let counts: Vec<TableCount> = staged
        .iter()
        .flatten()
        .flat_map(|s| s.counts.clone())
        .collect();
    for s in staged.iter().flatten() {
        install(s, &plan.paths)?;
    }
    if !counts.is_empty() {
        // 색인 manifest 의 outbox 번호가 새 파일과 맞지 않으니 색인을 원본에서 다시 만들게 한다.
        let index = plan.paths.index_dir();
        if index.exists() {
            std::fs::remove_dir_all(&index).map_err(AppError::internal)?;
        }
    }
    retire(&pg)?;
    Ok(if counts.is_empty() {
        Outcome::Cleaned
    } else {
        Outcome::Moved(counts)
    })
}

struct Staged {
    file: DbFile,
    temp: PathBuf,
    counts: Vec<TableCount>,
}

/// 원본 DB 하나를 임시 SQLite 파일로 옮기고 행 수를 맞춰 본다. 옮길 행이 없으면 `None`.
fn stage(server: &Embedded, file: DbFile, target: &Path) -> AppResult<Option<Staged>> {
    let db = file.name();
    if !server.has_database(db)? {
        return Ok(None);
    }
    let tables = pg_tables(server, db)?;
    let counts = pg_counts(server, db, &tables)?;
    if counts.values().all(|&n| n == 0) {
        tracing::info!(db, "nothing to move");
        return Ok(None);
    }
    let temp = temp_path(target);
    remove_sqlite(&temp);
    let mut conn = Connection::open(&temp).map_err(tting_os_db::db_err)?;
    file.init_schema(&mut conn)?;
    let known = sqlite_tables(&conn)?;
    if let Some(t) = tables.keys().find(|t| !known.contains(*t)) {
        return Err(AppError::internal(format!(
            "{db}.{t} has no place in {}",
            file.file_name()
        )));
    }
    // 표 순서와 상관없이 넣고, 다 넣은 뒤 한 번에 검사한다.
    conn.pragma_update(None, "foreign_keys", false)
        .map_err(tting_os_db::db_err)?;
    let tx = conn.transaction().map_err(tting_os_db::db_err)?;
    let mut out = Vec::new();
    for (table, pg_cols) in &tables {
        let copied = copy_table(server, db, &tx, table, pg_cols)?;
        let have: i64 = tting_os_db::scalar(&tx, &format!("SELECT count(*) FROM \"{table}\""), [])?;
        let want = counts.get(table).copied().unwrap_or(0);
        if copied != want || have as u64 != want {
            return Err(AppError::internal(format!(
                "{db}.{table}: postgres {want} rows, copied {copied}, sqlite {have}"
            )));
        }
        out.push(TableCount {
            db,
            table: table.clone(),
            rows: want,
        });
    }
    let broken: Option<String> =
        tting_os_db::first(&tx, "PRAGMA foreign_key_check", [], |r| r.get(0))?;
    if let Some(t) = broken {
        return Err(AppError::internal(format!(
            "{db}.{t}: foreign key check failed"
        )));
    }
    tx.commit().map_err(tting_os_db::db_err)?;
    conn.close().map_err(|(_, e)| tting_os_db::db_err(e))?;
    out.sort_by(|a, b| a.table.cmp(&b.table));
    for c in &out {
        tracing::info!(db, table = %c.table, rows = c.rows, "moved");
    }
    Ok(Some(Staged {
        file,
        temp,
        counts: out,
    }))
}

/// 표 이름 → (열 이름 → Postgres 자료형).
type PgTables = std::collections::BTreeMap<String, HashMap<String, String>>;

fn pg_tables(server: &Embedded, db: &str) -> AppResult<PgTables> {
    let mut out = PgTables::new();
    server.psql_lines(
        db,
        "SELECT c.table_name, c.column_name, c.data_type
           FROM information_schema.columns c
           JOIN information_schema.tables t
             ON t.table_schema = c.table_schema AND t.table_name = c.table_name
          WHERE c.table_schema = 'public' AND t.table_type = 'BASE TABLE';",
        |l| {
            let mut p = l.splitn(3, '|');
            let (Some(t), Some(c), Some(ty)) = (p.next(), p.next(), p.next()) else {
                return Err(AppError::internal(format!("columns row: {l}")));
            };
            if !SKIP_PG.contains(&t) {
                out.entry(t.to_string())
                    .or_default()
                    .insert(c.to_string(), ty.to_string());
            }
            Ok(())
        },
    )?;
    Ok(out)
}

fn pg_counts(server: &Embedded, db: &str, tables: &PgTables) -> AppResult<HashMap<String, u64>> {
    let mut out = HashMap::new();
    if tables.is_empty() {
        return Ok(out);
    }
    let sql = tables
        .keys()
        .map(|t| format!("SELECT '{t}', count(*) FROM \"{t}\""))
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    server.psql_lines(db, &format!("{sql};"), |l| {
        let (t, n) = l
            .split_once('|')
            .and_then(|(t, n)| Some((t, n.parse::<u64>().ok()?)))
            .ok_or_else(|| AppError::internal(format!("count row: {l}")))?;
        out.insert(t.to_string(), n);
        Ok(())
    })?;
    Ok(out)
}

fn sqlite_tables(c: &Connection) -> AppResult<Vec<String>> {
    let names: Vec<String> = tting_os_db::all(
        c,
        "SELECT name FROM sqlite_schema WHERE type = 'table'",
        [],
        |r| r.get(0),
    )?;
    Ok(names
        .into_iter()
        .filter(|n| !SKIP_SQLITE.contains(&n.as_str()))
        .collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Integer,
    Real,
    Text,
    /// Postgres `jsonb` · `json` · 배열 → JSON 글.
    Json,
}

struct Col {
    name: String,
    kind: Kind,
}

/// SQLite 쪽 열 모양을 기준으로 Postgres 에서 읽을 식을 만든다. 시각은 UTC 밀리초, 날짜는 `YYYY-MM-DD` 로 Postgres 가 바꿔 준다.
fn columns(
    tx: &Connection,
    table: &str,
    pg: &HashMap<String, String>,
) -> AppResult<(Vec<Col>, Vec<String>)> {
    struct Info {
        name: String,
        ty: String,
        required: bool,
    }
    let infos: Vec<Info> = tting_os_db::all(
        tx,
        &format!(
            "SELECT name, type, \"notnull\", dflt_value, hidden FROM pragma_table_xinfo('{table}')"
        ),
        [],
        |r| {
            Ok((
                Info {
                    name: r.get(0)?,
                    ty: r.get::<_, String>(1)?.to_uppercase(),
                    required: r.get::<_, i64>(2)? == 1 && r.get::<_, Option<String>>(3)?.is_none(),
                },
                r.get::<_, i64>(4)?,
            ))
        },
    )?
    .into_iter()
    .filter(|(_, hidden)| *hidden == 0)
    .map(|(i, _)| i)
    .collect();
    let mut cols = Vec::new();
    let mut exprs = Vec::new();
    for i in infos {
        let (expr, pg_type) = match (pg.get(&i.name), legacy(table, &i.name, pg)) {
            (_, Some((expr, ty))) => (expr, ty.to_string()),
            (Some(ty), None) => (read_expr(&i.name, ty), ty.clone()),
            (None, None) if i.required => {
                return Err(AppError::internal(format!(
                    "{table}.{} is missing in postgres",
                    i.name
                )));
            }
            (None, None) => continue,
        };
        let kind = if is_json(&pg_type) {
            Kind::Json
        } else {
            match i.ty.as_str() {
                "INTEGER" => Kind::Integer,
                "REAL" => Kind::Real,
                _ => Kind::Text,
            }
        };
        exprs.push(format!("{expr} AS \"{}\"", i.name));
        cols.push(Col { name: i.name, kind });
    }
    Ok((cols, exprs))
}

fn read_expr(col: &str, pg_type: &str) -> String {
    match pg_type {
        "timestamp with time zone" | "timestamp without time zone" => {
            format!("floor(extract(epoch FROM \"{col}\") * 1000)::bigint")
        }
        "date" => format!("to_char(\"{col}\", 'YYYY-MM-DD')"),
        _ => format!("\"{col}\""),
    }
}

fn is_json(pg_type: &str) -> bool {
    matches!(pg_type, "jsonb" | "json" | "ARRAY")
}

/// 옛 판(0.1.10 이전)의 반복 예약은 주기를 `weekdays` · `at_minute` 칸에 두었다.
fn legacy(table: &str, col: &str, pg: &HashMap<String, String>) -> Option<(String, &'static str)> {
    (table == "run_schedules" && col == "recur" && pg.contains_key("weekdays")).then(|| {
        (
            "COALESCE(recur, jsonb_build_object('kind', 'weekly', 'weekdays', to_jsonb(weekdays), 'at_minute', at_minute))"
                .to_string(),
            "jsonb",
        )
    })
}

fn copy_table(
    server: &Embedded,
    db: &str,
    tx: &Connection,
    table: &str,
    pg: &HashMap<String, String>,
) -> AppResult<u64> {
    let (cols, exprs) = columns(tx, table, pg)?;
    let names = cols
        .iter()
        .map(|c| format!("\"{}\"", c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let marks = (1..=cols.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut insert = tx
        .prepare(&format!(
            "INSERT INTO \"{table}\" ({names}) VALUES ({marks})"
        ))
        .map_err(tting_os_db::db_err)?;
    let select = format!(
        "SELECT row_to_json(t) FROM (SELECT {} FROM \"{table}\") t;",
        exprs.join(", ")
    );
    let mut n = 0u64;
    server.psql_lines(db, &select, |line| {
        let row: serde_json::Map<String, Value> = serde_json::from_str(line)
            .map_err(|e| AppError::internal(format!("{db}.{table} row: {e}")))?;
        let values = cols
            .iter()
            .map(|c| to_sqlite(row.get(&c.name).unwrap_or(&Value::Null), c.kind))
            .collect::<Result<Vec<_>, String>>()
            .map_err(|e| AppError::internal(format!("{db}.{table}: {e}")))?;
        insert
            .execute(tting_os_db::rusqlite::params_from_iter(values))
            .map_err(|e| AppError::internal(format!("{db}.{table}: {e}")))?;
        n += 1;
        Ok(())
    })?;
    Ok(n)
}

fn to_sqlite(v: &Value, kind: Kind) -> Result<Sql, String> {
    Ok(match (v, kind) {
        (Value::Null, _) => Sql::Null,
        (_, Kind::Json) => Sql::Text(v.to_string()),
        (Value::Bool(b), _) => Sql::Integer(i64::from(*b)),
        (Value::Number(n), Kind::Integer) => Sql::Integer(
            n.as_i64()
                .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                .ok_or_else(|| format!("{n} is not an integer"))?,
        ),
        (Value::Number(n), Kind::Real) => {
            Sql::Real(n.as_f64().ok_or_else(|| format!("{n} is not a number"))?)
        }
        (Value::Number(n), Kind::Text) => Sql::Text(n.to_string()),
        (Value::String(s), _) => Sql::Text(s.clone()),
        (other, _) => Sql::Text(other.to_string()),
    })
}

fn temp_path(target: &Path) -> PathBuf {
    target.with_extension("sqlite.migrating")
}

fn remove_sqlite(path: &Path) {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{suffix}", path.display()));
        if p.exists()
            && let Err(e) = std::fs::remove_file(&p)
        {
            tracing::warn!(path = %p.display(), error = %e, "remove failed");
        }
    }
}

/// 이미 있던 원본 파일은 오늘 백업 폴더로 비켜 두고 새 파일을 그 자리에 단다.
fn install(s: &Staged, paths: &Paths) -> AppResult<()> {
    let target = s.file.path(paths);
    if target.exists() {
        let dir = tting_os_db::day_dir(&paths.backup_dir());
        std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
        for suffix in ["", "-wal", "-shm"] {
            let from = PathBuf::from(format!("{}{suffix}", target.display()));
            if from.exists() {
                let to = dir.join(format!("{}.before-pg{suffix}", s.file.file_name()));
                std::fs::rename(&from, &to).map_err(AppError::internal)?;
            }
        }
        tracing::info!(db = s.file.name(), dir = %dir.display(), "previous sqlite kept in backup");
    }
    std::fs::rename(&s.temp, &target).map_err(AppError::internal)
}

/// `pg` 를 `pg.migrated` 로 (이미 있으면 `pg.migrated.2` …).
fn retire(pg: &Path) -> AppResult<()> {
    let parent = pg
        .parent()
        .ok_or_else(|| AppError::internal("pg dir has no parent"))?;
    let mut dest = parent.join(MIGRATED_DIR);
    let mut i = 2;
    while dest.exists() {
        dest = parent.join(format!("{MIGRATED_DIR}.{i}"));
        i += 1;
    }
    std::fs::rename(pg, &dest).map_err(AppError::internal)?;
    tracing::info!(to = %dest.display(), "old postgres folder retired");
    Ok(())
}

fn free_port() -> AppResult<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(AppError::internal)?;
    Ok(l.local_addr().map_err(AppError::internal)?.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_by_sqlite_column_kind() {
        let j: Value = serde_json::json!({"a": [1, "둘"]});
        assert_eq!(
            to_sqlite(&j, Kind::Json),
            Ok(Sql::Text(r#"{"a":[1,"둘"]}"#.into()))
        );
        assert_eq!(
            to_sqlite(&Value::String("x".into()), Kind::Json),
            Ok(Sql::Text(r#""x""#.into()))
        );
        assert_eq!(
            to_sqlite(&Value::Bool(true), Kind::Integer),
            Ok(Sql::Integer(1))
        );
        assert_eq!(
            to_sqlite(&serde_json::json!(1765000000123i64), Kind::Integer),
            Ok(Sql::Integer(1765000000123))
        );
        assert_eq!(
            to_sqlite(&serde_json::json!(0.25), Kind::Real),
            Ok(Sql::Real(0.25))
        );
        assert!(to_sqlite(&serde_json::json!(0.5), Kind::Integer).is_err());
        assert_eq!(to_sqlite(&Value::Null, Kind::Text), Ok(Sql::Null));
    }

    #[test]
    fn retire_picks_a_free_name() {
        let d = tempfile::tempdir().unwrap();
        for _ in 0..2 {
            std::fs::create_dir(d.path().join("pg")).unwrap();
            retire(&d.path().join("pg")).unwrap();
        }
        assert!(d.path().join("pg.migrated").is_dir());
        assert!(d.path().join("pg.migrated.2").is_dir());
        assert!(!d.path().join("pg").exists());
    }
}
