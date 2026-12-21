//! Slack 글을 읽는 글로: 멘션 · 링크 표기를 풀고, 글이 빈 봇 메시지는 블록과 첨부에서 꺼낸다.
//! <https://docs.slack.dev/messaging/formatting-message-text>

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::{Captures, Regex};
use serde_json::Value;

static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([^<>\n]+)>").expect("mark"));

pub fn ts_time(ts: &str) -> Option<DateTime<Utc>> {
    let secs: f64 = ts.parse().ok()?;
    DateTime::from_timestamp_millis((secs * 1000.0) as i64)
}

/// 글에 나온 사람 id.
pub fn mentioned(text: &str) -> impl Iterator<Item = &str> {
    MARK.captures_iter(text)
        .filter_map(|c| c.get(1)?.as_str().strip_prefix('@'))
        .map(|u| u.split('|').next().unwrap_or(u))
}

/// `name` 은 사람 id 의 이름.
pub fn plain(text: &str, name: impl Fn(&str) -> Option<String>) -> String {
    let out = MARK.replace_all(text, |c: &Captures<'_>| {
        let (head, label) = match c[1].split_once('|') {
            Some((h, l)) => (h, Some(l)),
            None => (&c[1], None),
        };
        let label = label.filter(|l| !l.is_empty());
        if let Some(u) = head.strip_prefix('@') {
            let shown = name(u).or(label.map(str::to_string));
            return format!("@{}", shown.unwrap_or_else(|| u.to_string()));
        }
        if let Some(ch) = head.strip_prefix('#') {
            return format!("#{}", label.unwrap_or(ch));
        }
        if let Some(special) = head.strip_prefix('!') {
            let word = special.split('^').next().unwrap_or(special);
            return label.map_or_else(|| format!("@{word}"), str::to_string);
        }
        match label {
            Some(l) if l != head => format!("{l} ({head})"),
            _ => head.trim_start_matches("mailto:").to_string(),
        }
    });
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn block_text(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| block_text(x, out)),
        Value::Object(o) => match o.get("text") {
            Some(Value::String(s)) => out.push(s.clone()),
            Some(inner) => block_text(inner, out),
            None => {
                for k in ["elements", "fields", "blocks"] {
                    if let Some(x) = o.get(k) {
                        block_text(x, out);
                    }
                }
            }
        },
        _ => {}
    }
}

/// 메시지 하나의 글 전체(표기는 그대로).
pub fn body(m: &Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    match m["text"].as_str().filter(|t| !t.trim().is_empty()) {
        Some(t) => parts.push(t.to_string()),
        None => block_text(&m["blocks"], &mut parts),
    }
    for a in m["attachments"].as_array().into_iter().flatten() {
        let mut inner: Vec<String> = ["pretext", "title", "text"]
            .iter()
            .filter_map(|k| a[*k].as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .collect();
        if inner.is_empty() {
            block_text(&a["blocks"], &mut inner);
        }
        if inner.is_empty() {
            inner.extend(a["fallback"].as_str().map(str::to_string));
        }
        parts.extend(inner);
    }
    parts.dedup();
    parts.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn marks_become_words() {
        let name = |u: &str| (u == "U1").then(|| "Ada".to_string());
        for (raw, want) in [
            ("<@U1> 확인", "@Ada 확인"),
            ("<@U2|bob> hi", "@bob hi"),
            ("<@U3>", "@U3"),
            ("<#C1|general>", "#general"),
            ("<!here> <!subteam^S1|@dev>", "@here @dev"),
            (
                "<https://a.test/x|문서> &amp; <https://b.test>",
                "문서 (https://a.test/x) & https://b.test",
            ),
            ("a &lt; b", "a < b"),
            ("<!date^1392734382^{date}|Feb 18>", "Feb 18"),
        ] {
            assert_eq!(plain(raw, name), want, "{raw}");
        }
        assert_eq!(
            mentioned("<@U1> <@U2|b> <#C1|x>").collect::<Vec<_>>(),
            ["U1", "U2"]
        );
    }

    #[test]
    fn bot_messages_without_text_still_read() {
        let m = json!({"text": "", "blocks": [{"type": "section", "text": {"type": "mrkdwn", "text": "배포 끝"}},
            {"type": "rich_text", "elements": [{"type": "rich_text_section", "elements": [{"type": "text", "text": "v1"}]}]}]});
        assert_eq!(body(&m), "배포 끝\nv1");
        let m = json!({"text": "알림", "attachments": [{"title": "PR 1", "text": "본문"}, {"fallback": "fb"}]});
        assert_eq!(body(&m), "알림\nPR 1\n본문\nfb");
    }

    #[test]
    fn times() {
        assert_eq!(
            ts_time("1355517523.000005").unwrap().timestamp(),
            1_355_517_523
        );
        assert!(ts_time("x").is_none());
    }
}
