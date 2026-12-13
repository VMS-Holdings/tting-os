//! 허용목록 — Linear 이슈 생성·코멘트·상태, Slack 본인 DM 만. 나머지는 모두 거부.

use serde_json::Value;

/// (target, kind) 허용 쌍.
pub const ALLOWED: [(&str, &str); 4] = [
    ("linear", "linear_create"),
    ("linear", "linear_comment"),
    ("linear", "linear_state"),
    ("slack", "slack_dm"),
];

/// 허용 여부와 거부 사유.
pub fn check(
    target: &str,
    kind: &str,
    payload: &Value,
    dm_user: Option<&str>,
) -> Result<(), String> {
    if !ALLOWED.contains(&(target, kind)) {
        return Err(format!("허용목록 밖의 외부 쓰기: {target}/{kind}"));
    }
    let s = |k: &str| {
        payload
            .get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
    };
    match kind {
        "linear_create" => {
            s("title").ok_or("linear_create: title 이 필요합니다")?;
        }
        "linear_comment" => {
            s("issue_id").ok_or("linear_comment: issue_id 가 필요합니다")?;
            s("body").ok_or("linear_comment: body 가 필요합니다")?;
        }
        "linear_state" => {
            s("issue_id").ok_or("linear_state: issue_id 가 필요합니다")?;
            let st = s("state").ok_or("linear_state: state 가 필요합니다")?;
            if !["review", "done"].contains(&st) {
                return Err(format!("linear_state: review · done 만 허용 ({st})"));
            }
        }
        "slack_dm" => {
            s("text").ok_or("slack_dm: text 가 필요합니다")?;
            let me = dm_user.ok_or("slack_dm: config outputs.slack_dm_user 가 없습니다")?;
            // 채널·타인 DM 금지: 지정했다면 본인이어야 한다.
            if let Some(ch) = s("channel")
                && ch != me
            {
                return Err("slack_dm: 본인 DM 외 대상은 거부됩니다".into());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// 속도제한 키 — 이슈 단위 (없으면 None).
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
