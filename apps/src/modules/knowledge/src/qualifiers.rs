//! Statement Qualifier 공존 판정 (`judgeQualifierCompatibility`).

use serde::Serialize;
use serde_json::Value;

const DIMS: [&str; 3] = ["env", "scope", "repo"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QualCompat {
    /// 같은 적용 범위 — 값이 다르면 진짜 충돌 후보.
    Same,
    /// 범위가 달라 둘 다 confirmed 로 공존 (`alpha` vs `prod`).
    ScopedCoexist,
}

fn dim(q: &Value, k: &str) -> Option<String> {
    q.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(str::to_lowercase)
}

/// env · scope · repo 중 하나라도 둘 다 값이 있고('all' 아님) 서로 다르면 scoped_coexist.
pub fn judge_qualifier_compatibility(a: &Value, b: &Value) -> QualCompat {
    for k in DIMS {
        if let (Some(x), Some(y)) = (dim(a, k), dim(b, k))
            && x != y
        {
            return QualCompat::ScopedCoexist;
        }
    }
    QualCompat::Same
}

/// 질의 env 와 맞는가 (비었거나 all 이면 맞음).
pub fn env_compatible(q: &Value, env: Option<&str>) -> bool {
    match (env.map(str::to_lowercase), dim(q, "env")) {
        (Some(want), Some(have)) => want == have,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn examples() {
        assert_eq!(
            judge_qualifier_compatibility(&json!({"env": "alpha"}), &json!({"env": "prod"})),
            QualCompat::ScopedCoexist
        );
        assert_eq!(
            judge_qualifier_compatibility(&json!({"env": "all"}), &json!({"env": "prod"})),
            QualCompat::Same
        );
        assert_eq!(
            judge_qualifier_compatibility(&json!({"env": "prod"}), &json!({})),
            QualCompat::Same
        );
        assert_eq!(
            judge_qualifier_compatibility(
                &json!({"env": "prod", "scope": "a"}),
                &json!({"env": "prod", "scope": "b"})
            ),
            QualCompat::ScopedCoexist
        );
        assert!(env_compatible(&json!({"env": "all"}), Some("prod")));
        assert!(!env_compatible(&json!({"env": "alpha"}), Some("prod")));
    }

    fn arb_q() -> impl Strategy<Value = Value> {
        let v = prop_oneof![
            Just(None),
            Just(Some("all")),
            Just(Some("")),
            Just(Some("alpha")),
            Just(Some("prod")),
            Just(Some("x"))
        ];
        (v.clone(), v.clone(), v).prop_map(|(e, s, r)| {
            let mut m = serde_json::Map::new();
            for (k, x) in [("env", e), ("scope", s), ("repo", r)] {
                if let Some(x) = x {
                    m.insert(k.into(), json!(x));
                }
            }
            Value::Object(m)
        })
    }

    proptest! {
        #[test]
        fn symmetric(a in arb_q(), b in arb_q()) {
            prop_assert_eq!(judge_qualifier_compatibility(&a, &b), judge_qualifier_compatibility(&b, &a));
        }

        #[test]
        fn reflexive_same(a in arb_q()) {
            prop_assert_eq!(judge_qualifier_compatibility(&a, &a), QualCompat::Same);
        }

        #[test]
        fn all_or_empty_never_coexists(a in arb_q()) {
            prop_assert_eq!(judge_qualifier_compatibility(&a, &json!({"env":"all","scope":"all","repo":"all"})), QualCompat::Same);
            prop_assert_eq!(judge_qualifier_compatibility(&a, &json!({})), QualCompat::Same);
        }

        #[test]
        fn coexist_iff_some_dim_differs(a in arb_q(), b in arb_q()) {
            let differs = DIMS.iter().any(|k| matches!((dim(&a, k), dim(&b, k)), (Some(x), Some(y)) if x != y));
            prop_assert_eq!(judge_qualifier_compatibility(&a, &b) == QualCompat::ScopedCoexist, differs);
        }
    }
}
