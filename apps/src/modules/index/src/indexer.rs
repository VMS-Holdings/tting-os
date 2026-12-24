//! 색인기: 원본 파일의 `outbox` 를 읽어 세 색인에 반영하고, 모든 색인에 반영된 줄을 ack 한다.
//! 변경 내용을 outbox 에서 받지 않고 원본에서 다시 읽으므로 같은 줄을 두 번 적용해도 결과가 같다.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use tting_task_manager_base::AppResult;

use crate::graph::{Edge, Node};
use crate::set::IndexSet;
use crate::text::Doc;

pub(crate) const BATCH: usize = 512;

/// 원본 한 건이 세 색인에 남기는 모양. 키는 세 색인에서 같다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub key: String,
    pub doc: Option<Doc>,
    /// 벡터 색인에 넣을 임베딩 입력. `None` 이면 벡터 색인에서 뺀다(hot 이 아닌 것).
    pub embed_text: Option<String>,
    pub node: Option<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRow {
    pub seq: i64,
    pub key: String,
}

/// 원본 파일 하나의 outbox. 구현은 `sources::SqliteSource`, 시험은 `fake::FakeSource`.
#[async_trait]
pub trait OutboxSource: Send + Sync {
    /// manifest 에 쓰는 이름 (`app` · `memory`).
    fn name(&self) -> &str;
    /// 지금까지 쓴 가장 큰 outbox 번호(지운 줄 포함, 없으면 0).
    async fn head(&self) -> AppResult<i64>;
    async fn since(&self, after: i64, limit: usize) -> AppResult<Vec<OutboxRow>>;
    /// `upto` 이하 줄을 지운다. 원본을 쓰지 못하는 쪽은 아무것도 하지 않는다(쓰는 프로세스가 manifest 를 보고 지운다).
    async fn ack(&self, upto: i64) -> AppResult<()>;
    /// 원본에서 지금 모양을 다시 읽는다. 지워졌으면 `None`.
    async fn load(&self, key: &str) -> AppResult<Option<Item>>;
    /// 다시 만들 때 원본 전체를 키 순으로 `after` 다음부터 `limit` 개씩 훑는다. 빈 목록이면 끝.
    async fn scan(&self, after: Option<&str>, limit: usize) -> AppResult<Vec<Item>>;
}

/// 임베딩 모델 호출. 모델 키는 `IndexSet` 이 들고 있고, 캐시에 없는 입력만 여기로 온다.
#[async_trait]
pub trait Embed: Send + Sync {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>>;
}

pub struct Indexer {
    set: Arc<IndexSet>,
    embed: Option<Arc<dyn Embed>>,
}

impl Indexer {
    pub fn new(set: Arc<IndexSet>, embed: Option<Arc<dyn Embed>>) -> Self {
        Self { set, embed }
    }

    /// 원본마다 outbox 한 묶음을 반영한다. 반영한 줄 수를 돌려준다.
    /// 다시 만드는 중에는 쉰다: 그동안 ack 한 줄은 새 색인이 못 받는다(memory 는 manifest 번호로 지워진다).
    pub async fn run_once(&self, sources: &[&dyn OutboxSource]) -> AppResult<usize> {
        let _turn = self.set.apply_lock.lock().await;
        if self.set.is_rebuilding() {
            return Ok(0);
        }
        let Some(idx) = self.set.live() else {
            return Ok(0);
        };
        let mut done = 0;
        for src in sources {
            let cursor = idx.cursor(src.name());
            let rows = src.since(cursor, BATCH).await?;
            let Some(last) = rows.iter().map(|r| r.seq).max() else {
                continue;
            };
            let keys: BTreeSet<&str> = rows.iter().map(|r| r.key.as_str()).collect();
            let mut pending = Vec::new();
            for key in keys {
                match src.load(key).await? {
                    Some(item) => {
                        idx.apply(&item)?;
                        if let Some(t) = item.embed_text {
                            pending.push((item.key, t));
                        }
                    }
                    None => idx.remove(key)?,
                }
            }
            self.set
                .fill_vectors(&idx, pending, self.embed.as_deref())
                .await?;
            idx.flush(Some((src.name(), last)))?;
            src.ack(last).await?;
            done += rows.len();
        }
        Ok(done)
    }

    pub async fn rebuild(&self, sources: &[&dyn OutboxSource]) -> AppResult<()> {
        self.set.rebuild(sources, self.embed.as_deref()).await
    }

    pub async fn refill_vectors(&self, sources: &[&dyn OutboxSource]) -> AppResult<usize> {
        match &self.embed {
            Some(e) => self.set.refill_vectors(sources, e.as_ref()).await,
            None => Ok(0),
        }
    }
}
