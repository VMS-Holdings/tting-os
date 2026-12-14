//! `config.yml` 의 `knowledge:` 섹션 (설정 크레이트 밖 — `extra` 에서 읽는다).
//!
//! ```yaml
//! knowledge:
//!   rerank: { enabled: true, timeout_ms: 3000, top_k: 12 }   # 판정 모델 listwise 재정렬
//!   vector: { bq_threshold: 10000 }                          # 이진 양자화 전처리 기준 (hot 벡터 수)
//!   rollup: { llm: false }                                   # 기간 요약에 모델을 쓸지
//!   community: { max_summaries: 5, min_size: 3 }
//! ```

use serde::Deserialize;
use tting_os_config::Config;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RerankOpts {
    pub enabled: bool,
    pub timeout_ms: u64,
    pub top_k: usize,
    /// 비우면 models.judge.
    pub model: Option<String>,
}

impl Default for RerankOpts {
    fn default() -> Self {
        Self {
            enabled: false,
            timeout_ms: 3000,
            top_k: 12,
            model: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct VectorOpts {
    pub bq_threshold: i64,
}

impl Default for VectorOpts {
    fn default() -> Self {
        Self {
            bq_threshold: tting_os_search::fetch::BQ_THRESHOLD,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RollupOpts {
    pub llm: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct CommunityOpts {
    pub max_summaries: usize,
    pub min_size: usize,
}

impl Default for CommunityOpts {
    fn default() -> Self {
        Self {
            max_summaries: 5,
            min_size: 3,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct KnowledgeOpts {
    pub rerank: RerankOpts,
    pub vector: VectorOpts,
    pub rollup: RollupOpts,
    pub community: CommunityOpts,
}

pub fn opts(cfg: &Config) -> KnowledgeOpts {
    let Some(v) = cfg.section("knowledge") else {
        return KnowledgeOpts::default();
    };
    serde_yaml::from_value(v.clone()).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "invalid knowledge settings, using defaults");
        KnowledgeOpts::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_section() {
        let c = tting_os_config::parse(
            "knowledge:\n  rerank: {enabled: true, top_k: 5}\n  vector: {bq_threshold: 7}\n",
        )
        .unwrap();
        let o = opts(&c);
        assert!(o.rerank.enabled);
        assert_eq!(o.rerank.top_k, 5);
        assert_eq!(o.rerank.timeout_ms, 3000);
        assert_eq!(o.vector.bq_threshold, 7);
        let d = opts(&tting_os_config::parse("{}").unwrap());
        assert!(!d.rerank.enabled);
        assert_eq!(d.community.min_size, 3);
    }
}
