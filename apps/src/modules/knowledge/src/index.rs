//! Hot/Warm/Cold 색인 계층 · OWL2Vec* 직렬화 텍스트.

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use crate::ontology::TBox;

/// 계층 판정 재료.
#[derive(Debug, Clone, Default)]
pub struct TierInput<'a> {
    pub kind: &'a str,
    pub typ: Option<&'a str>,
    pub status: Option<&'a str>,
    pub rank: Option<&'a str>,
    pub pinned: bool,
    /// 작업 상태 (frontmatter `state`): done · closed · merged 면 완료.
    pub state: Option<&'a str>,
    pub phenomenon_at: Option<DateTime<Utc>>,
    pub result_at: Option<DateTime<Utc>>,
    pub stale_after: Option<DateTime<Utc>>,
    /// 머리말 `index_tier` (시간 롤업이 단 강등 · 요약 문서 계층).
    pub explicit: Option<&'a str>,
}

pub fn is_done(status: Option<&str>, state: Option<&str>) -> bool {
    status == Some("deprecated")
        || matches!(
            state,
            Some("done" | "closed" | "merged" | "canceled" | "cancelled")
        )
}

/// `computeIndexTier`.
pub fn compute_index_tier(t: &TierInput, tbox: &TBox, now: DateTime<Utc>) -> &'static str {
    if t.kind != "concept" {
        return "warm";
    }
    if let Some(sa) = t.stale_after
        && now - sa > Duration::days(180)
    {
        return "cold";
    }
    if t.pinned {
        return "hot";
    }
    match t.explicit {
        Some("hot") => return "hot",
        Some("warm") => return "warm",
        Some("cold") => return "cold",
        _ => {}
    }
    // 감쇠: 재검증 기한이 지난 지식은 지우지 않고 hot 에서만 뺀다 (cold_stale)
    if t.stale_after.is_some_and(|sa| now > sa) {
        return "warm";
    }
    let at = t.phenomenon_at.or(t.result_at);
    let age = at.map(|a| now - a);
    let typ = t.typ.unwrap_or("");
    if tbox.is_a(typ, "work_item") {
        if !is_done(t.status, t.state) {
            return "hot";
        }
        return match age {
            Some(a) if a <= Duration::days(90) => "hot",
            Some(a) if a <= Duration::days(365) => "warm",
            Some(_) => "cold",
            None => "warm",
        };
    }
    if tbox.is_a(typ, "episode") {
        return match age {
            Some(a) if a <= Duration::days(30) => "hot",
            Some(a) if a <= Duration::days(365) => "warm",
            Some(_) => "cold",
            None => "warm",
        };
    }
    if t.status == Some("deprecated") || t.rank == Some("deprecated") {
        return "warm";
    }
    "hot"
}

/// OWL2Vec* 직렬화 재료.
#[derive(Debug, Clone, Default)]
pub struct Owl2VecInput {
    pub typ: Option<String>,
    pub title: String,
    pub qualifiers: Value,
    pub fact_key: Option<String>,
    pub description: Option<String>,
    /// (rel, 대상 이름)
    pub neighbors: Vec<(String, String)>,
}

/// `"[type] title | scope=k:v,... | key=fact_key | description[:240] | neighbors=rel:target; ..."`
pub fn owl2vec_text(i: &Owl2VecInput) -> String {
    let mut parts = vec![format!(
        "[{}] {}",
        i.typ.as_deref().unwrap_or("concept"),
        i.title.trim()
    )];
    let mut q: Vec<String> = Vec::new();
    if let Some(m) = i.qualifiers.as_object() {
        let order = ["scope", "env", "repo"];
        let mut keys: Vec<&String> = m.keys().collect();
        keys.sort_by_key(|k| (order.iter().position(|o| o == k).unwrap_or(9), (*k).clone()));
        for k in keys {
            match &m[k] {
                Value::String(s) if !s.is_empty() => q.push(format!("{k}:{s}")),
                Value::Array(a) if !a.is_empty() => {
                    q.push(format!(
                        "{k}:{}",
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("+")
                    ));
                }
                _ => {}
            }
        }
    }
    if !q.is_empty() {
        parts.push(format!("scope={}", q.join(",")));
    }
    if let Some(f) = i.fact_key.as_deref().filter(|s| !s.is_empty()) {
        parts.push(format!("key={f}"));
    }
    if let Some(d) = i
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // 임베딩 해시가 바뀌지 않게 `clip` 의 말줄임표를 붙이지 않는다
        parts.push(d.chars().take(240).collect());
    }
    if !i.neighbors.is_empty() {
        let mut nb: Vec<String> = i
            .neighbors
            .iter()
            .map(|(r, t)| format!("{r}:{t}"))
            .collect();
        nb.sort();
        nb.dedup();
        nb.truncate(8);
        parts.push(format!("neighbors={}", nb.join("; ")));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::repo_tbox;
    use serde_json::json;

    #[test]
    fn owl2vec_shape() {
        let t = owl2vec_text(&Owl2VecInput {
            typ: Some("decision".into()),
            title: "⌘K Search에서 개인 vault 제외".into(),
            qualifiers: json!({"env": "all", "scope": "scope:ai-tting"}),
            fact_key: Some("ai-tting:cmdk.scope".into()),
            description: Some("설명".into()),
            neighbors: vec![
                ("derived_from".into(), "ADSDATA-816".into()),
                ("applies_to".into(), "ai-tting".into()),
            ],
        });
        assert_eq!(
            t,
            "[decision] ⌘K Search에서 개인 vault 제외 | scope=scope:scope:ai-tting,env:all | key=ai-tting:cmdk.scope | 설명 | neighbors=applies_to:ai-tting; derived_from:ADSDATA-816"
        );
        assert_eq!(tting_os_base::hash::embed_text_hash(&t).len(), 24);
    }

    #[test]
    fn tiers() {
        let tb = repo_tbox();
        let now: DateTime<Utc> = "2026-12-12T00:00:00Z".parse().unwrap();
        let d = |days: i64| Some(now - Duration::days(days));
        let base = TierInput {
            kind: "concept",
            ..Default::default()
        };
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("decision"),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "hot"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("decision"),
                    status: Some("deprecated"),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "warm"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("fact"),
                    stale_after: d(200),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "cold"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("fact"),
                    stale_after: d(10),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "warm",
            "재검증 기한 경과 → hot 에서 강등"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("episode"),
                    phenomenon_at: d(10),
                    explicit: Some("cold"),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "cold",
            "롤업된 원본"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("episode"),
                    phenomenon_at: d(10),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "hot"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("episode"),
                    phenomenon_at: d(100),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "warm"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("episode"),
                    phenomenon_at: d(400),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "cold"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("issue"),
                    phenomenon_at: d(400),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "hot"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("issue"),
                    state: Some("done"),
                    phenomenon_at: d(200),
                    ..base.clone()
                },
                &tb,
                now
            ),
            "warm"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    kind: "url",
                    ..base.clone()
                },
                &tb,
                now
            ),
            "warm"
        );
        assert_eq!(
            compute_index_tier(
                &TierInput {
                    typ: Some("episode"),
                    pinned: true,
                    phenomenon_at: d(400),
                    ..base
                },
                &tb,
                now
            ),
            "hot"
        );
    }
}
