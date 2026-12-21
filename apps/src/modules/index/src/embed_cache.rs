//! 임베딩 캐시 (`cache/embeddings.sqlite`): (모델 · 입력 해시) → f16 벡터. 색인을 다시 만들 때 다시 임베딩하지 않게 한다.

use std::path::Path;
use std::sync::Mutex;

use half::f16;
use rusqlite::{Connection, OptionalExtension, params};
use tting_task_manager_base::{AppError, AppResult};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS embeddings (
  model      TEXT NOT NULL,
  text_hash  TEXT NOT NULL,
  vector     BLOB NOT NULL,
  updated_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  PRIMARY KEY (model, text_hash)
) STRICT;";

pub struct EmbeddingCache {
    conn: Mutex<Connection>,
}

fn to_f16_bytes(v: &[f32]) -> Vec<u8> {
    v.iter()
        .flat_map(|x| f16::from_f32(*x).to_le_bytes())
        .collect()
}

fn from_f16_bytes(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<2>()
        .0
        .iter()
        .map(|c| f16::from_le_bytes(*c).to_f32())
        .collect()
}

impl EmbeddingCache {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(AppError::internal)?;
        }
        let conn = Connection::open(path).map_err(AppError::internal)?;
        conn.execute_batch(&format!(
            "PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000; {SCHEMA}"
        ))
        .map_err(AppError::internal)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get(&self, model: &str, text_hash: &str) -> AppResult<Option<Vec<f32>>> {
        let c = self.conn.lock().expect("embedding cache lock");
        let blob: Option<Vec<u8>> = c
            .query_row(
                "SELECT vector FROM embeddings WHERE model = ?1 AND text_hash = ?2",
                params![model, text_hash],
                |r| r.get(0),
            )
            .optional()
            .map_err(AppError::internal)?;
        Ok(blob.map(|b| from_f16_bytes(&b)))
    }

    pub fn put(&self, model: &str, text_hash: &str, v: &[f32]) -> AppResult<()> {
        let c = self.conn.lock().expect("embedding cache lock");
        c.execute(
            "INSERT INTO embeddings (model, text_hash, vector) VALUES (?1, ?2, ?3)
             ON CONFLICT (model, text_hash) DO UPDATE SET vector = excluded.vector,
               updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER)",
            params![model, text_hash, to_f16_bytes(v)],
        )
        .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn len(&self, model: &str) -> AppResult<usize> {
        let c = self.conn.lock().expect("embedding cache lock");
        let n: i64 = c
            .query_row(
                "SELECT count(*) FROM embeddings WHERE model = ?1",
                [model],
                |r| r.get(0),
            )
            .map_err(AppError::internal)?;
        Ok(n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_is_f16() {
        let dir = tempfile::tempdir().unwrap();
        let c = EmbeddingCache::open(&dir.path().join("cache/embeddings.sqlite")).unwrap();
        let v: Vec<f32> = (0..crate::EMBED_DIM).map(|i| i as f32 / 1024.0).collect();
        c.put("m", "h", &v).unwrap();
        let back = c.get("m", "h").unwrap().unwrap();
        assert_eq!(back.len(), crate::EMBED_DIM);
        assert!(back.iter().zip(&v).all(|(a, b)| (a - b).abs() < 1e-3));
        assert!(c.get("other", "h").unwrap().is_none());
        assert_eq!(c.len("m").unwrap(), 1);
    }
}
