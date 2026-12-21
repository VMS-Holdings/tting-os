//! 변경 기록. 데이터와 같은 트랜잭션에 한 줄 쓰고, 색인기가 번호 순으로 읽어 파생 색인에 반영한다.

use chrono::{DateTime, Utc};
use rusqlite::Transaction;
use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};

use super::{Ms, Store};
use crate::db_err;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Upsert,
    Delete,
}

impl Op {
    fn as_str(self) -> &'static str {
        match self {
            Op::Upsert => "upsert",
            Op::Delete => "delete",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutboxRow {
    pub seq: i64,
    pub table: String,
    pub key: String,
    pub op: Op,
    pub at: DateTime<Utc>,
}

/// 트랜잭션만 받는다: 데이터 변경과 기록이 함께 반영되거나 함께 버려져야 한다.
pub fn outbox(tx: &Transaction<'_>, table: &str, key: &str, op: Op) -> AppResult<()> {
    tx.prepare_cached("INSERT INTO outbox (table_name, row_key, op, at) VALUES (?1, ?2, ?3, ?4)")
        .and_then(|mut s| s.execute((table, key, op.as_str(), Ms::now())))
        .map_err(db_err)?;
    Ok(())
}

impl Store {
    /// `after` 다음 번호부터 `limit` 줄. 번호는 지워도 다시 쓰지 않는다 (AUTOINCREMENT).
    pub async fn outbox_since(&self, after: i64, limit: usize) -> AppResult<Vec<OutboxRow>> {
        self.read(move |c| {
            let mut s = c
                .prepare_cached(
                    "SELECT seq, table_name, row_key, op, at FROM outbox WHERE seq > ?1 ORDER BY seq LIMIT ?2",
                )
                .map_err(db_err)?;
            let rows = s
                .query_map((after, limit as i64), |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get::<_, Ms>(4)?))
                })
                .map_err(db_err)?;
            rows.map(|row| {
                let (seq, table, key, op, at) = row.map_err(db_err)?;
                let op = match op.as_str() {
                    "upsert" => Op::Upsert,
                    "delete" => Op::Delete,
                    other => return Err(AppError::internal(format!("outbox op {other}"))),
                };
                Ok(OutboxRow { seq, table, key, op, at: at.0 })
            })
            .collect()
        })
        .await
    }

    /// 모든 색인에 반영한 `upto` 번까지 지운다. 쓰기라서 그 파일을 쓰는 프로세스에서만 부를 수 있다.
    pub async fn outbox_ack(&self, upto: i64) -> AppResult<usize> {
        self.write(move |tx| {
            tx.execute("DELETE FROM outbox WHERE seq <= ?1", [upto])
                .map_err(db_err)
        })
        .await
    }
}
