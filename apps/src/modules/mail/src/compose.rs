//! 보낼 메일 하나를 RFC 5322 · MIME 원문으로 만든다.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use mail_builder::MessageBuilder;
use mail_builder::headers::address::Address;
use mail_builder::headers::content_type::ContentType;
use regex::Regex;
use tting_task_manager_base::{AppError, AppResult};

use crate::Addr;

static EMAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)*$"#)
        .unwrap()
});

#[derive(Debug, Clone)]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Outgoing {
    pub from: Addr,
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub text: String,
    /// `<>` 없이
    pub message_id: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub date: DateTime<Utc>,
    pub attachments: Vec<Attachment>,
}

/// `kim@example.com` 또는 `김철수 <kim@example.com>`. 국제화 주소(SMTPUTF8)는 받지 않는다.
pub fn address(s: &str) -> AppResult<Addr> {
    let s = s.trim();
    let (name, email) = match s.strip_suffix('>').and_then(|x| x.rsplit_once('<')) {
        Some((n, e)) => (n.trim().trim_matches('"').trim(), e.trim()),
        None => ("", s),
    };
    if !EMAIL_RE.is_match(email) || name.chars().any(char::is_control) {
        return Err(
            AppError::invalid(format!("not an email address: {s}")).keyed(
                "server.error.mail_address_invalid",
                "address",
                s,
            ),
        );
    }
    Ok(Addr {
        email: email.to_ascii_lowercase(),
        name: (!name.is_empty()).then(|| name.to_string()),
    })
}

/// 머리말에 넣을 메시지 ID. `<>` 를 벗기고 줄바꿈 · 공백이 든 값은 버린다.
pub fn message_id(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('<').trim_end_matches('>');
    let ok = s.contains('@')
        && !s.contains(|c: char| c.is_whitespace() || c.is_control() || c == '<' || c == '>');
    ok.then(|| s.to_string())
}

fn header(list: &[Addr]) -> Address<'_> {
    Address::new_list(
        list.iter()
            .map(|a| Address::new_address(a.name.as_deref(), a.email.as_str()))
            .collect(),
    )
}

impl Outgoing {
    /// 봉투에 적는 받는 사람 전부(숨은 참조 포함).
    pub fn recipients(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for a in self.to.iter().chain(&self.cc).chain(&self.bcc) {
            if !out.contains(&a.email.as_str()) {
                out.push(&a.email);
            }
        }
        out
    }

    /// 원문. 숨은 참조는 원문에 남기지 않는다.
    pub fn mime(&self) -> AppResult<Vec<u8>> {
        let mut m = MessageBuilder::new()
            .from(Address::new_address(
                self.from.name.as_deref(),
                self.from.email.as_str(),
            ))
            .subject(self.subject.as_str())
            .message_id(self.message_id.as_str())
            .date(self.date.timestamp())
            .text_body(self.text.as_str());
        if !self.to.is_empty() {
            m = m.to(header(&self.to));
        }
        if !self.cc.is_empty() {
            m = m.cc(header(&self.cc));
        }
        if let Some(id) = &self.in_reply_to {
            m = m.in_reply_to(id.as_str());
        }
        if !self.references.is_empty() {
            m = m.references(self.references.clone());
        }
        for a in &self.attachments {
            let mut kind = ContentType::new(a.mime.as_str());
            if a.mime.starts_with("text/") && std::str::from_utf8(&a.data).is_ok() {
                kind = kind.attribute("charset", "utf-8");
            }
            m = m.attachment(kind, a.name.as_str(), a.data.as_slice());
        }
        m.write_to_vec().map_err(AppError::internal)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> Outgoing {
        Outgoing {
            from: address("진 <jin@example.com>").unwrap(),
            to: vec![address("Kim@Example.com").unwrap()],
            cc: vec![address("\"Lee, J\" <lee@acme.com>").unwrap()],
            bcc: vec![
                address("boss@acme.com").unwrap(),
                address("kim@example.com").unwrap(),
            ],
            subject: "주간 회의 자료\r\nBcc: evil@example.com".into(),
            text: "안녕하세요.\n.한 줄 점\n끝".into(),
            message_id: "d1@tting-task-manager".into(),
            in_reply_to: Some("m1@example.com".into()),
            references: vec!["m0@example.com".into(), "m1@example.com".into()],
            date: DateTime::from_timestamp(1_797_120_000, 0).unwrap(),
            attachments: vec![Attachment {
                name: "보고서.txt".into(),
                mime: "text/plain".into(),
                data: "첨부".into(),
            }],
        }
    }

    #[test]
    fn addresses() {
        let a = address(" 김철수 <Kim@Example.com> ").unwrap();
        assert_eq!(
            (a.email.as_str(), a.name.as_deref()),
            ("kim@example.com", Some("김철수"))
        );
        for bad in [
            "",
            "kim",
            "a@b, c@d",
            "a@b\r\nRCPT TO:<x@y>",
            "x <a@b>\n",
            "한글@example.com",
            "a b@c.d",
        ] {
            let e = address(bad);
            assert!(
                e.is_err() || !e.unwrap().email.contains(['\r', '\n', ' ', ',']),
                "{bad:?}"
            );
        }
        assert!(address("a@b\r\nRCPT TO:<x@y>").is_err());
        assert_eq!(message_id("<a@b>").as_deref(), Some("a@b"));
        assert_eq!(message_id("a@b\r\nX: y"), None);
    }

    #[test]
    fn mime_round_trip() {
        let raw = sample().mime().unwrap();
        let text = String::from_utf8(raw.clone()).unwrap();
        let head = text.split("\r\n\r\n").next().unwrap();
        assert!(!text.contains("boss@acme.com"), "숨은 참조는 원문에 없다");
        assert!(
            !head
                .lines()
                .any(|l| l.to_ascii_lowercase().starts_with("bcc:")),
            "제목의 줄바꿈으로 머리말이 늘지 않는다: {head}"
        );
        assert!(text.contains("charset=\"utf-8\"") || text.contains("charset=utf-8"));
        let m = crate::parse(1, &raw, None);
        assert_eq!(m.message_id.as_deref(), Some("d1@tting-task-manager"));
        assert_eq!(m.in_reply_to.as_deref(), Some("m1@example.com"));
        assert_eq!(m.references, ["m0@example.com", "m1@example.com"]);
        assert_eq!(m.from.unwrap().name.as_deref(), Some("진"));
        assert_eq!(m.cc[0].name.as_deref(), Some("Lee, J"));
        assert!(m.text.unwrap().contains("안녕하세요."));
        assert_eq!(
            sample().recipients(),
            ["kim@example.com", "lee@acme.com", "boss@acme.com"]
        );
    }
}
