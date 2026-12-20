//! 시험용 원본: 메모리 표 + outbox, 결정적 임베더.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::sha256_hex;

use crate::EMBED_DIM;
use crate::indexer::{Embed, Item, OutboxRow, OutboxSource};

#[derive(Default)]
pub struct FakeSource {
    name: String,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    rows: BTreeMap<String, Item>,
    outbox: Vec<OutboxRow>,
    next: i64,
}

impl FakeSource {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }

    /// 원본 쓰기와 outbox 한 줄을 함께 (원본의 같은 트랜잭션에 해당).
    pub fn put(&self, item: Item) {
        let mut s = self.state.lock().expect("fake source lock");
        s.next += 1;
        let seq = s.next;
        s.outbox.push(OutboxRow {
            seq,
            key: item.key.clone(),
        });
        s.rows.insert(item.key.clone(), item);
    }

    pub fn delete(&self, key: &str) {
        let mut s = self.state.lock().expect("fake source lock");
        s.next += 1;
        let seq = s.next;
        s.outbox.push(OutboxRow {
            seq,
            key: key.into(),
        });
        s.rows.remove(key);
    }

    /// 이미 ack 한 줄을 다시 넣어 두 번 적용을 흉내 낸다.
    pub fn replay(&self, rows: Vec<OutboxRow>) {
        let mut s = self.state.lock().expect("fake source lock");
        s.outbox.extend(rows);
        s.outbox.sort_by_key(|r| r.seq);
    }

    pub fn pending(&self) -> Vec<OutboxRow> {
        self.state.lock().expect("fake source lock").outbox.clone()
    }
}

#[async_trait]
impl OutboxSource for FakeSource {
    fn name(&self) -> &str {
        &self.name
    }

    async fn head(&self) -> AppResult<i64> {
        Ok(self.state.lock().expect("fake source lock").next)
    }

    async fn since(&self, after: i64, limit: usize) -> AppResult<Vec<OutboxRow>> {
        let s = self.state.lock().expect("fake source lock");
        Ok(s.outbox
            .iter()
            .filter(|r| r.seq > after)
            .take(limit)
            .cloned()
            .collect())
    }

    async fn ack(&self, upto: i64) -> AppResult<()> {
        let mut s = self.state.lock().expect("fake source lock");
        s.outbox.retain(|r| r.seq > upto);
        Ok(())
    }

    async fn load(&self, key: &str) -> AppResult<Option<Item>> {
        Ok(self
            .state
            .lock()
            .expect("fake source lock")
            .rows
            .get(key)
            .cloned())
    }

    async fn scan(&self, after: Option<&str>, limit: usize) -> AppResult<Vec<Item>> {
        let s = self.state.lock().expect("fake source lock");
        Ok(s.rows
            .values()
            .filter(|i| after.is_none_or(|a| i.key.as_str() > a))
            .take(limit)
            .cloned()
            .collect())
    }
}

/// 낱말 해시를 더해 정규화한 벡터: 같은 낱말을 많이 나누는 글끼리 가깝다. 부른 횟수를 센다.
#[derive(Default)]
pub struct FakeEmbed {
    pub calls: AtomicUsize,
}

pub fn hash_vector(text: &str) -> Vec<f32> {
    let mut v = vec![0f32; EMBED_DIM];
    for w in text.split_whitespace() {
        let h = sha256_hex(w.to_lowercase());
        let i = usize::from_str_radix(&h[..8], 16).unwrap_or_default() % EMBED_DIM;
        v[i] += 1.0;
    }
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

#[async_trait]
impl Embed for FakeEmbed {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.calls.fetch_add(texts.len(), Ordering::SeqCst);
        Ok(texts.iter().map(|t| hash_vector(t)).collect())
    }
}
