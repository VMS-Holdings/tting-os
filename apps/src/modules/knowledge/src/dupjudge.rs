//! CQ-1 `ambiguous`(0.55~0.82) 구간 — 판정 모델 4지선다 토너먼트, LLMEA 챔피언 방어전.
//!
//! 3채널 상위 후보(최대 4건)를 점수 순으로 챔피언 → 도전자로 비교해 최종 챔피언 하나와
//! 관계(`duplicate|follow_up|subtask|new`)를 받는다. 비동기 (UI 는 배너를 나중에 고친다).

use std::time::Duration;
use tting_os_base::text::clip;

use serde::Serialize;
use serde_json::{Value, json};

use crate::cq1::{DupResult, Match, Verdict, WorkDraft};
use crate::memory::Judge;

pub const SKILL: &str = "knowledge/knowledge-duplicate-judge";
const MAX_CANDIDATES: usize = 4;
const RELATIONS: [&str; 4] = ["duplicate", "follow_up", "subtask", "new"];

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "rounds": {"type": "array", "items": {"type": "object", "properties": {
                "champion": {"type": "integer"}, "challenger": {"type": "integer"}, "winner": {"type": "integer"}, "why": {"type": "string"}
            }, "required": ["champion", "challenger", "winner"]}},
            "champion": {"type": "integer", "description": "final champion candidate i, or -1 if none"},
            "relation": {"type": "string", "enum": RELATIONS},
            "confidence": {"type": "number", "minimum": 0, "maximum": 1},
            "reason": {"type": "string"}
        },
        "required": ["champion", "relation", "confidence", "reason"]
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct JudgedDup {
    pub verdict: Verdict,
    /// 3채널 판정 그대로.
    pub base_verdict: Verdict,
    pub judged: bool,
    pub champion: Option<Match>,
    pub relation: Option<String>,
    pub confidence: Option<f64>,
    pub reason: Option<String>,
    pub rounds: Value,
    pub matches: Vec<Match>,
    pub error: Option<String>,
}

pub fn input(d: &WorkDraft, cands: &[Match]) -> String {
    let c: Vec<Value> = cands
        .iter()
        .enumerate()
        .map(|(i, m)| json!({"i": i, "title": m.title, "status": m.status, "score": m.score, "source": m.source, "reason": m.reason}))
        .collect();
    tting_os_scrub::scrub(
        &json!({
            "draft": {"title": d.title, "description": d.description.as_deref().map(|s| clip(s, 600)), "repo": d.repo, "topic": d.topic},
            "candidates": c,
        })
        .to_string(),
    )
}

fn rel_verdict(r: &str) -> Verdict {
    match r {
        "duplicate" => Verdict::Duplicate,
        "follow_up" => Verdict::FollowUp,
        "subtask" => Verdict::Subtask,
        _ => Verdict::New,
    }
}

/// `needsLlmJudge` 가 아니면 모델을 부르지 않는다. 실패 · 시간 초과면 3채널 판정을 그대로 돌려준다.
pub async fn tournament(
    judge: &Judge,
    system: &str,
    d: &WorkDraft,
    base: DupResult,
    timeout: Duration,
) -> JudgedDup {
    let mut out = JudgedDup {
        verdict: base.verdict,
        base_verdict: base.verdict,
        judged: false,
        champion: None,
        relation: None,
        confidence: None,
        reason: None,
        rounds: json!([]),
        matches: base.matches.clone(),
        error: None,
    };
    if !base.needs_llm_judge || base.matches.is_empty() {
        out.champion = base.matches.first().cloned();
        return out;
    }
    let cands: Vec<Match> = base.matches.iter().take(MAX_CANDIDATES).cloned().collect();
    let res =
        tokio::time::timeout(timeout, judge.judge(system, &input(d, &cands), &schema())).await;
    let v = match res {
        Err(_) => {
            out.error = Some("timeout".into());
            return out;
        }
        Ok(Err(e)) => {
            out.error = Some(e.to_string());
            return out;
        }
        Ok(Ok(v)) => v,
    };
    let rel = v
        .get("relation")
        .and_then(Value::as_str)
        .filter(|r| RELATIONS.contains(r))
        .unwrap_or("new")
        .to_string();
    let champ = v
        .get("champion")
        .and_then(Value::as_i64)
        .filter(|i| *i >= 0 && (*i as usize) < cands.len())
        .map(|i| cands[i as usize].clone());
    out.judged = true;
    out.verdict = if champ.is_none() {
        Verdict::New
    } else {
        rel_verdict(&rel)
    };
    out.champion = if out.verdict == Verdict::New {
        None
    } else {
        champ
    };
    out.relation = Some(rel);
    out.confidence = v.get("confidence").and_then(Value::as_f64);
    out.reason = v.get("reason").and_then(Value::as_str).map(str::to_string);
    out.rounds = v.get("rounds").cloned().unwrap_or_else(|| json!([]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use tting_os_base::AppResult;
    use tting_os_base::chat_models::Engine;
    use tting_os_model::{JsonModel, ModelCall, ModelOutput};

    struct Fixed(Value);

    #[async_trait::async_trait]
    impl JsonModel for Fixed {
        async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
            assert!(c.input.contains("candidates"));
            Ok(ModelOutput {
                value: self.0.clone(),
                cost_usd: 0.0,
                engine: Engine::Claude,
            })
        }
    }

    fn fixed(v: Value) -> Judge {
        Judge {
            runner: Arc::new(Fixed(v)),
            model: String::new(),
            timeout: Duration::from_secs(60),
            language: String::new(),
        }
    }

    fn m(id: &str, score: f64) -> Match {
        Match {
            id: id.into(),
            reference: format!("#{id}"),
            title: id.into(),
            status: "todo".into(),
            score,
            channels: BTreeMap::new(),
            ccm_penalty: 0.0,
            reason: String::new(),
            source: "task".into(),
        }
    }

    fn base(needs: bool) -> DupResult {
        DupResult {
            verdict: if needs {
                Verdict::Ambiguous
            } else {
                Verdict::Duplicate
            },
            needs_llm_judge: needs,
            matches: vec![
                m("a", 0.7),
                m("b", 0.6),
                m("c", 0.58),
                m("d", 0.56),
                m("e", 0.55),
            ],
            semantic: false,
        }
    }

    #[tokio::test]
    async fn champion_and_relation() {
        let d = WorkDraft {
            title: "x".into(),
            ..Default::default()
        };
        let j = fixed(
            json!({"champion": 1, "relation": "subtask", "confidence": 0.8, "reason": "포함"}),
        );
        let r = tournament(&j, "s", &d, base(true), Duration::from_secs(1)).await;
        assert!(r.judged);
        assert_eq!(r.verdict, Verdict::Subtask);
        assert_eq!(r.base_verdict, Verdict::Ambiguous);
        assert_eq!(r.champion.unwrap().id, "b");
        // 챔피언 없음 → new
        let j = fixed(
            json!({"champion": -1, "relation": "duplicate", "confidence": 0.3, "reason": "-"}),
        );
        let r = tournament(&j, "s", &d, base(true), Duration::from_secs(1)).await;
        assert_eq!(r.verdict, Verdict::New);
        assert!(r.champion.is_none());
        // 범위 밖 인덱스(4건 상한) → new
        let j = fixed(
            json!({"champion": 4, "relation": "duplicate", "confidence": 0.9, "reason": "-"}),
        );
        assert_eq!(
            tournament(&j, "s", &d, base(true), Duration::from_secs(1))
                .await
                .verdict,
            Verdict::New
        );
        // 모호하지 않으면 부르지 않는다
        let r = tournament(
            &fixed(json!({})),
            "s",
            &d,
            base(false),
            Duration::from_secs(1),
        )
        .await;
        assert!(!r.judged);
        assert_eq!(r.verdict, Verdict::Duplicate);
    }
}
