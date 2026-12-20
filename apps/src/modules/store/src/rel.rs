//! 16종 관계 계약. 저장 시점에 `check_rel` 로 막는다.

use tting_task_manager_base::{AppError, AppResult};

/// memory DB `items.kind` 전체.
pub(crate) const ITEM_KINDS: [&str; 10] = [
    "issue", "commit", "message", "doc", "event", "mail", "project", "person", "topic", "task",
];

#[derive(Debug, Clone, Copy)]
pub struct RelSpec {
    pub rel: &'static str,
    /// 빈 배열 = `*`.
    pub src: &'static [&'static str],
    pub dst: &'static [&'static str],
    /// src 하나에 이 rel 은 dst 하나만.
    pub one: bool,
}

const ANY: &[&str] = &[];

pub(crate) const REL_SPECS: [RelSpec; 16] = [
    RelSpec {
        rel: "part_of",
        src: ANY,
        dst: &["issue", "doc", "message", "project", "topic"],
        one: true,
    },
    RelSpec {
        rel: "from",
        src: ANY,
        dst: &["person"],
        one: true,
    },
    RelSpec {
        rel: "assigned_to",
        src: &["task", "issue"],
        dst: &["person"],
        one: true,
    },
    RelSpec {
        rel: "review_requested",
        src: &["issue"],
        dst: &["person"],
        one: false,
    },
    RelSpec {
        rel: "implements",
        src: &["issue", "commit"],
        dst: &["issue"],
        one: false,
    },
    RelSpec {
        rel: "mentions",
        src: &["message", "doc", "issue", "event"],
        dst: &["person", "issue", "doc", "message"],
        one: false,
    },
    RelSpec {
        rel: "attendee",
        src: &["event"],
        dst: &["person"],
        one: false,
    },
    RelSpec {
        rel: "follow_up",
        src: &["task"],
        dst: &["message", "issue", "doc"],
        one: true,
    },
    RelSpec {
        rel: "discussed_in",
        src: &["issue"],
        dst: &["message", "doc"],
        one: false,
    },
    RelSpec {
        rel: "about",
        src: &["memory", "note", "daily", "output"],
        dst: &["person", "project", "topic"],
        one: false,
    },
    RelSpec {
        rel: "supersedes",
        src: &["memory"],
        dst: &["memory"],
        one: true,
    },
    RelSpec {
        rel: "duplicate_of",
        src: &["memory", "message"],
        dst: &["memory", "message"],
        one: true,
    },
    RelSpec {
        rel: "resolves",
        src: &["output"],
        dst: &["task", "issue"],
        one: false,
    },
    RelSpec {
        rel: "sent_as",
        src: &["output"],
        dst: &["message", "issue"],
        one: true,
    },
    RelSpec {
        rel: "derived_from",
        src: &["memory"],
        dst: &["output", "message", "doc", "issue"],
        one: false,
    },
    RelSpec {
        rel: "related",
        src: ANY,
        dst: ANY,
        one: false,
    },
];

pub(crate) fn rel_spec(rel: &str) -> Option<&'static RelSpec> {
    REL_SPECS.iter().find(|s| s.rel == rel)
}

fn allows(set: &[&str], kind: &str) -> bool {
    set.is_empty() || set.contains(&kind)
}

/// 정의되지 않은 관계·양 끝 kind 불일치는 `Invalid`.
pub fn check_rel(rel: &str, src_kind: &str, dst_kind: &str) -> AppResult<&'static RelSpec> {
    let spec = rel_spec(rel)
        .ok_or_else(|| AppError::invalid(format!("RelError: unknown relation `{rel}`")))?;
    if !allows(spec.src, src_kind) {
        return Err(AppError::invalid(format!(
            "RelError: `{src_kind}` cannot be the src of `{rel}`"
        )));
    }
    if !allows(spec.dst, dst_kind) {
        return Err(AppError::invalid(format!(
            "RelError: `{dst_kind}` cannot be the dst of `{rel}`"
        )));
    }
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 관계 끝에 올 수 있는 앱 쪽 종류.
    const EXTRA_KINDS: [&str; 4] = ["memory", "note", "daily", "output"];

    fn all_kinds() -> Vec<&'static str> {
        ITEM_KINDS
            .iter()
            .chain(EXTRA_KINDS.iter())
            .copied()
            .collect()
    }

    #[test]
    fn sixteen_unique() {
        let mut names: Vec<_> = REL_SPECS.iter().map(|s| s.rel).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 16);
        assert!(check_rel("nope", "task", "person").is_err());
    }

    #[test]
    fn known_cases() {
        assert!(check_rel("follow_up", "task", "message").is_ok());
        assert!(check_rel("follow_up", "message", "message").is_err());
        assert!(check_rel("from", "commit", "person").is_ok());
        assert!(check_rel("from", "commit", "issue").is_err());
        assert!(check_rel("related", "event", "mail").is_ok());
        assert!(rel_spec("assigned_to").unwrap().one);
    }

    proptest! {
        // 표와 같은 결과인지 모든 kind 조합에 대해 확인
        #[test]
        fn matrix(r in 0usize..16, s in 0usize..14, d in 0usize..14) {
            let kinds = all_kinds();
            let spec = &REL_SPECS[r];
            let (sk, dk) = (kinds[s], kinds[d]);
            let expect = (spec.src.is_empty() || spec.src.contains(&sk)) && (spec.dst.is_empty() || spec.dst.contains(&dk));
            prop_assert_eq!(check_rel(spec.rel, sk, dk).is_ok(), expect);
        }
    }
}
