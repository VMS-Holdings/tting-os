//! Linear MCP 의 도구 이름. Linear 를 부르는 곳은 이름을 이 표에서만 가져온다.
//!
//! Linear 는 도구를 새 이름으로 바꾸고 옛 이름을 `tools/list` 에서 뺐다(2026-12). 옛 이름은 부르면 아직 답한다.
//! 새 이름을 먼저 쓰고, 서버에 그 도구가 없으면 옛 이름으로 부른다. 인자와 응답 모양의 차이는 부르는 쪽의 어댑터
//! (사람 확인은 `flow::identify`, 읽기는 collect 의 `linear_mcp`)가 맞춘다.

/// 하는 일 하나의 도구 이름.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    /// 무엇을 하는가
    pub what: &'static str,
    pub new: &'static str,
    pub old: &'static str,
}

/// 로그인한 사람과 워크스페이스.
pub const ME: Tool = Tool {
    what: "who is signed in",
    new: "GetCurrentUser",
    old: "whoami",
};
/// 옛 `whoami` 가 없는 서버에서 사람만 묻던 도구. 새 이름은 [`ME`] 와 같다.
pub const ME_USER: Tool = Tool {
    what: "who is signed in (user only)",
    new: ME.new,
    old: "get_user",
};
/// 옛 `get_user` 로 물었을 때 워크스페이스 이름을 따로 읽던 도구. 새 이름은 [`ME`] 가 함께 준다.
pub const WORKSPACE: Tool = Tool {
    what: "workspace of the signed-in user",
    new: ME.new,
    old: "get_workspace",
};
/// 이슈 목록 (배정된 것 · 바뀐 것 · 글자가 든 것).
pub const ISSUES: Tool = Tool {
    what: "list issues",
    new: "ListIssues",
    old: "list_issues",
};
/// 이슈 하나.
pub const ISSUE: Tool = Tool {
    what: "one issue",
    new: "RetrieveEntities",
    old: "get_issue",
};
/// 이슈의 댓글. 새 이름은 이슈를 읽는 도구가 함께 준다.
pub const COMMENTS: Tool = Tool {
    what: "comments of an issue",
    new: ISSUE.new,
    old: "list_comments",
};
/// 내 알림.
pub const NOTIFICATIONS: Tool = Tool {
    what: "my inbox notifications",
    new: "ListInboxNotifications",
    old: "get_notifications",
};
/// 워크스페이스의 사람들. 옛 이슈 목록은 사람을 id 로만 줘서 이메일을 여기서 찾는다.
pub const USERS: Tool = Tool {
    what: "workspace users",
    new: "ListUsers",
    old: "list_users",
};

/// 앱이 쓰는 Linear MCP 도구 전부.
pub const TOOLS: [Tool; 8] = [
    ME,
    ME_USER,
    WORKSPACE,
    ISSUES,
    ISSUE,
    COMMENTS,
    NOTIFICATIONS,
    USERS,
];

/// [`ME`] 의 새 도구에 주는 인자: 사람의 id · 이름 · 이메일과 워크스페이스.
pub const ME_ARGS: &str = r#"{"select":{"id":true,"name":true,"email":true,"organization":true}}"#;
/// 옛 `get_user` 에 주는 인자.
pub const ME_USER_ARGS: &str = r#"{"query":"me"}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_both_names_and_the_new_ones_are_not_the_old_ones() {
        for t in TOOLS {
            assert!(!t.new.is_empty() && !t.old.is_empty(), "{t:?}");
            assert_ne!(t.new, t.old, "{t:?}");
            assert!(t.new.chars().next().unwrap().is_ascii_uppercase(), "{t:?}");
            assert!(
                t.old.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{t:?}"
            );
        }
        assert!(serde_json::from_str::<serde_json::Value>(ME_ARGS).is_ok());
        assert!(serde_json::from_str::<serde_json::Value>(ME_USER_ARGS).is_ok());
    }
}
