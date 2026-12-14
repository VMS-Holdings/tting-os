//! 하이브리드 검색 상위 K 재정렬 — 판정 모델 listwise (설정 `knowledge.rerank`, 엄격한 시간 제한 · 실패 시 원래 순서).

use std::time::{Duration, Instant};
use tting_os_base::text::clip;

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_search::Scored;

use crate::memory::Judge;

pub const SKILL: &str = "knowledge/knowledge-rerank";

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {"order": {"type": "array", "items": {"type": "integer"}}},
        "required": ["order"]
    })
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RerankInfo {
    pub applied: bool,
    pub ms: u128,
    pub fallback: Option<String>,
}

pub fn input(q: &str, items: &[Scored], top_k: usize) -> String {
    let cands: Vec<Value> = items
        .iter()
        .take(top_k)
        .enumerate()
        .map(|(i, s)| {
            json!({
                "i": i,
                "type": s.candidate.meta.get("type"),
                "title": s.candidate.title,
                "snippet": clip(&s.candidate.snippet, 200),
            })
        })
        .collect();
    tting_os_scrub::scrub(&json!({"query": q, "candidates": cands}).to_string())
}

/// 상위 `top_k` 만 모델 순서로 바꾼다. 시간 초과 · 오류 · 빈 순서면 그대로.
pub async fn rerank(
    judge: &Judge,
    system: &str,
    q: &str,
    items: Vec<Scored>,
    top_k: usize,
    timeout: Duration,
) -> (Vec<Scored>, RerankInfo) {
    let start = Instant::now();
    if items.len() < 2 || top_k < 2 {
        return (items, RerankInfo::default());
    }
    let inp = input(q, &items, top_k);
    let res = tokio::time::timeout(timeout, judge.judge(system, &inp, &schema())).await;
    let ms = start.elapsed().as_millis();
    let order: Result<Vec<usize>, String> = match res {
        Err(_) => Err("timeout".into()),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(v)) => Ok(v
            .get("order")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64().map(|n| n as usize))
                    .collect()
            })
            .unwrap_or_default()),
    };
    match order {
        Ok(o) if !o.is_empty() => (
            tting_os_search::apply_order(items, &o, top_k),
            RerankInfo {
                applied: true,
                ms,
                fallback: None,
            },
        ),
        Ok(_) => (
            items,
            RerankInfo {
                applied: false,
                ms,
                fallback: Some("empty order".into()),
            },
        ),
        Err(e) => {
            tracing::debug!(error = %e, "rerank failed, keeping order");
            (
                items,
                RerankInfo {
                    applied: false,
                    ms,
                    fallback: Some(e),
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use tting_os_base::AppResult;
    use tting_os_base::chat_models::Engine;
    use tting_os_model::{JsonModel, ModelCall, ModelOutput};
    use tting_os_search::{Bucket, Candidate, Ranks, Truth};

    struct Fixed(Value, u64);

    #[async_trait::async_trait]
    impl JsonModel for Fixed {
        async fn run(&self, _c: ModelCall<'_>) -> AppResult<ModelOutput> {
            tokio::time::sleep(Duration::from_millis(self.1)).await;
            Ok(ModelOutput {
                value: self.0.clone(),
                cost_usd: 0.0,
                engine: Engine::Claude,
            })
        }
    }

    fn fixed(v: Value, delay_ms: u64) -> Judge {
        Judge {
            runner: Arc::new(Fixed(v, delay_ms)),
            model: String::new(),
            timeout: Duration::from_secs(60),
            language: String::new(),
        }
    }

    fn items(n: usize) -> Vec<Scored> {
        (0..n)
            .map(|i| Scored {
                candidate: Candidate {
                    id: format!("k{i}"),
                    bucket: Bucket::Knowledge,
                    ranks: Ranks::default(),
                    truth: Truth::Confirmed,
                    qualifier_match: 0.0,
                    title: format!("t{i}"),
                    snippet: String::new(),
                    meta: Value::Null,
                },
                score: 1.0 / (i as f64 + 1.0),
                channels: vec![],
            })
            .collect()
    }

    fn ids(v: &[Scored]) -> Vec<String> {
        v.iter().map(|s| s.candidate.id.clone()).collect()
    }

    #[tokio::test]
    async fn applies_order_and_falls_back() {
        let j = fixed(json!({"order": [2, 0]}), 0);
        let (out, info) = rerank(&j, "s", "q", items(5), 3, Duration::from_secs(1)).await;
        assert!(info.applied);
        assert_eq!(ids(&out), vec!["k2", "k0", "k1", "k3", "k4"]);
        // 시간 초과 → 원래 순서
        let slow = fixed(json!({"order": [4, 3]}), 300);
        let (out, info) = rerank(&slow, "s", "q", items(5), 5, Duration::from_millis(50)).await;
        assert!(!info.applied);
        assert_eq!(info.fallback.as_deref(), Some("timeout"));
        assert_eq!(ids(&out), ids(&items(5)));
        // 빈 순서 → 그대로
        let (out, info) = rerank(
            &fixed(json!({}), 0),
            "s",
            "q",
            items(3),
            3,
            Duration::from_secs(1),
        )
        .await;
        assert!(!info.applied);
        assert_eq!(ids(&out), ids(&items(3)));
    }
}
