//! 열 타입 대응: 시각은 UTC 밀리초 INTEGER, JSON · 배열은 TEXT. 참거짓(0 · 1)과 날짜(`NaiveDate` ↔ `YYYY-MM-DD`)는 rusqlite 기본 변환을 쓴다.

use chrono::{DateTime, Utc};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// `timestamptz` 열. `row.get::<_, Ms>(i)?.0`, 바인딩은 `Ms(t)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ms(pub DateTime<Utc>);

impl Ms {
    pub fn now() -> Self {
        Self(Utc::now())
    }
}

pub fn to_ms(t: DateTime<Utc>) -> i64 {
    t.timestamp_millis()
}

pub fn from_ms(ms: i64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms)
}

impl From<DateTime<Utc>> for Ms {
    fn from(t: DateTime<Utc>) -> Self {
        Self(t)
    }
}

impl ToSql for Ms {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(to_ms(self.0)))
    }
}

impl FromSql for Ms {
    fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
        let ms = v.as_i64()?;
        from_ms(ms).map(Ms).ok_or(FromSqlError::OutOfRange(ms))
    }
}

/// `jsonb` · `text[]` 열. 읽을 때 `T` 로 풀고, 쓸 때 JSON 글로 만든다.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Json<T>(pub T);

impl<T: Serialize> ToSql for Json<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let s = serde_json::to_string(&self.0)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        Ok(ToSqlOutput::from(s))
    }
}

impl<T: DeserializeOwned> FromSql for Json<T> {
    fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
        let s = v.as_str()?;
        serde_json::from_str(s)
            .map(Json)
            .map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn round_trips_through_strict_columns() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE t (at INTEGER NOT NULL, tags TEXT NOT NULL, ok INTEGER NOT NULL, day TEXT) STRICT",
        )
        .unwrap();
        let at = from_ms(1_765_000_000_123).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        c.execute(
            "INSERT INTO t VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![Ms(at), Json(vec!["a", "b"]), true, day],
        )
        .unwrap();
        let (got, tags, ok, d): (Ms, Json<Vec<String>>, bool, chrono::NaiveDate) = c
            .query_row("SELECT at, tags, ok, day FROM t", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        assert_eq!(got.0, at);
        assert_eq!(tags.0, ["a", "b"]);
        assert!(ok);
        assert_eq!(d, day);
        let raw: String = c.query_row("SELECT day FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(raw, "2026-12-14");
        // STRICT 가 시각을 글로 넣는 실수를 막는다.
        assert!(
            c.execute(
                "INSERT INTO t VALUES ('2026-12-14T00:00:00Z', '[]', 0, NULL)",
                []
            )
            .is_err()
        );
    }
}
