//! 질의 도우미: 오류를 `AppError` 로 바꾸고, 행을 `fn(&Row) -> rusqlite::Result<T>` 로 읽는다.

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Params, Row};
use serde::de::DeserializeOwned;
use tting_task_manager_base::AppResult;

use super::{Json, Ms};
use crate::db_err;

pub fn all<T, P: Params>(
    c: &Connection,
    sql: &str,
    params: P,
    f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> AppResult<Vec<T>> {
    let mut s = c.prepare_cached(sql).map_err(db_err)?;
    let rows = s.query_map(params, f).map_err(db_err)?;
    rows.collect::<rusqlite::Result<Vec<T>>>().map_err(db_err)
}

pub fn first<T, P: Params>(
    c: &Connection,
    sql: &str,
    params: P,
    f: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
) -> AppResult<Option<T>> {
    let mut s = c.prepare_cached(sql).map_err(db_err)?;
    s.query_row(params, f).optional().map_err(db_err)
}

/// 한 행 한 값 (`count(*)` 등). 행이 없으면 not_found.
pub fn scalar<T: rusqlite::types::FromSql, P: Params>(
    c: &Connection,
    sql: &str,
    params: P,
) -> AppResult<T> {
    let mut s = c.prepare_cached(sql).map_err(db_err)?;
    s.query_row(params, |r| r.get(0)).map_err(db_err)
}

/// 바뀐 행 수.
pub fn exec<P: Params>(c: &Connection, sql: &str, params: P) -> AppResult<usize> {
    let mut s = c.prepare_cached(sql).map_err(db_err)?;
    s.execute(params).map_err(db_err)
}

/// 열 이름으로 시각 · JSON 열 읽기.
pub trait RowExt {
    fn time(&self, col: &str) -> rusqlite::Result<DateTime<Utc>>;
    fn time_opt(&self, col: &str) -> rusqlite::Result<Option<DateTime<Utc>>>;
    fn json<T: DeserializeOwned>(&self, col: &str) -> rusqlite::Result<T>;
    fn json_opt<T: DeserializeOwned>(&self, col: &str) -> rusqlite::Result<Option<T>>;
}

impl RowExt for Row<'_> {
    fn time(&self, col: &str) -> rusqlite::Result<DateTime<Utc>> {
        Ok(self.get::<_, Ms>(col)?.0)
    }
    fn time_opt(&self, col: &str) -> rusqlite::Result<Option<DateTime<Utc>>> {
        Ok(self.get::<_, Option<Ms>>(col)?.map(|m| m.0))
    }
    fn json<T: DeserializeOwned>(&self, col: &str) -> rusqlite::Result<T> {
        Ok(self.get::<_, Json<T>>(col)?.0)
    }
    fn json_opt<T: DeserializeOwned>(&self, col: &str) -> rusqlite::Result<Option<T>> {
        Ok(self.get::<_, Option<Json<T>>>(col)?.map(|j| j.0))
    }
}

/// `LIKE ? ESCAPE '\'` 에 넣을 `%q%` 패턴. SQLite `LIKE` 는 ASCII 대소문자를 가리지 않는다.
pub fn like_pattern(q: &str) -> String {
    let e = q
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{e}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_read_rows() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE t (id TEXT, at INTEGER, meta TEXT) STRICT;
             INSERT INTO t VALUES ('a', 1765000000000, '{\"k\":1}'), ('b_%', NULL, NULL);",
        )
        .unwrap();
        let rows = all(&c, "SELECT * FROM t ORDER BY id", [], |r| {
            Ok((
                r.get::<_, String>("id")?,
                r.time_opt("at")?,
                r.json_opt::<serde_json::Value>("meta")?,
            ))
        })
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].2.as_ref().unwrap()["k"], 1);
        assert!(rows[1].1.is_none());
        let none = first(&c, "SELECT id FROM t WHERE id = 'z'", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap();
        assert!(none.is_none());
        let n: i64 = scalar(&c, "SELECT count(*) FROM t", []).unwrap();
        assert_eq!(n, 2);
        let hit: Vec<String> = all(
            &c,
            "SELECT id FROM t WHERE id LIKE ?1 ESCAPE '\\'",
            [like_pattern("B_%")],
            |r| r.get(0),
        )
        .unwrap();
        assert_eq!(hit, ["b_%"]);
        let miss: i64 = scalar(
            &c,
            "SELECT count(*) FROM t WHERE id LIKE ?1 ESCAPE '\\'",
            [like_pattern("a_")],
        )
        .unwrap();
        assert_eq!(miss, 0);
    }
}
