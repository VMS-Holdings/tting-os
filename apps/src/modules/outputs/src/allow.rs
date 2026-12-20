//! 허용목록 — Linear 이슈 생성·코멘트·상태, Slack 본인 DM 만. 나머지는 모두 거부.

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

pub const ALLOWED: [(&str, &str); 4] = [
    ("linear", "linear_create"),
    ("linear", "linear_comment"),
    ("linear", "linear_state"),
    ("slack", "slack_dm"),
];

/// 허용목록 밖이거나 필요한 칸이 없으면 `forbidden`.
pub fn check(target: &str, kind: &str, payload: &Value, dm_user: Option<&str>) -> AppResult<()> {
    if !ALLOWED.contains(&(target, kind)) {
        return Err(AppError::forbidden(format!(
            "external write not on the allowlist: {target}/{kind}"
        )));
    }
    let deny = |m: &str| AppError::forbidden(format!("{kind}: {m}"));
    let s = |k: &str| {
        payload
            .get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
    };
    match kind {
        "linear_create" => {
            s("title").ok_or_else(|| deny("title is required"))?;
        }
        "linear_comment" => {
            s("issue_id").ok_or_else(|| deny("issue_id is required"))?;
            s("body").ok_or_else(|| deny("body is required"))?;
        }
        "linear_state" => {
            s("issue_id").ok_or_else(|| deny("issue_id is required"))?;
            let st = s("state").ok_or_else(|| deny("state is required"))?;
            if !["review", "done"].contains(&st) {
                return Err(deny(&format!("only review or done is allowed ({st})")));
            }
        }
        "slack_dm" => {
            s("text").ok_or_else(|| deny("text is required"))?;
            let me = dm_user.ok_or_else(|| deny("outputs.slack_dm_user is not set"))?;
            if let Some(ch) = s("channel")
                && ch != me
            {
                return Err(deny("only a DM to yourself is allowed"));
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// 속도제한 키(이슈 단위).
pub fn issue_key(kind: &str, payload: &Value) -> Option<String> {
    match kind {
        "linear_comment" | "linear_state" => payload
            .get("issue_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refuses_everything_else() {
        let p = json!({"text": "x"});
        assert!(check("slack", "slack_channel", &p, Some("U1")).is_err());
        assert!(check("notion", "notion_page", &p, Some("U1")).is_err());
        assert!(check("github", "github_comment", &p, Some("U1")).is_err());
        assert!(check("slack", "slack_dm", &p, Some("U1")).is_ok());
        assert!(
            check(
                "slack",
                "slack_dm",
                &json!({"text":"x","channel":"C123"}),
                Some("U1")
            )
            .is_err()
        );
        assert!(check("slack", "slack_dm", &p, None).is_err());
        assert!(
            check(
                "linear",
                "linear_state",
                &json!({"issue_id":"A-1","state":"canceled"}),
                None
            )
            .is_err()
        );
        assert!(
            check(
                "linear",
                "linear_state",
                &json!({"issue_id":"A-1","state":"done"}),
                None
            )
            .is_ok()
        );
    }
}
