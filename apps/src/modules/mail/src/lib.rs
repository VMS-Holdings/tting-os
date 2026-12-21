//! 메일: IMAP 받은편지함 읽기, 보낼 원문 만들기([`compose`]), SMTP([`smtp`]).
//! IMAP 은 993 암시적 TLS 만 쓰고, 개발용 루프백만 평문을 허락한다.
//! 메일 원문은 크기 상한 안에서만 받아 머리와 글 부분만 꺼낸다.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_imap::Client;
use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use futures::TryStreamExt;
use mail_parser::{AddressList, MessageParser};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tting_task_manager_base::{AppError, AppResult};

pub mod compose;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod smtp;

const IMAPS_PORT: u16 = 993;
const TIMEOUT: Duration = Duration::from_secs(30);
const INBOX: &str = "INBOX";
/// 로그인 뒤 IMAP ID(RFC 2971)를 보내지 않으면 받은편지함을 열지 못하게 막는 서버.
/// <https://help.mail.163.com/faqDetail.do?code=d7a5dc8471cd0c0e8b4b8f4f8e49998b374173cfe9171305fa1ce630d7f67ac2eda07326646e6eb0>
const NEEDS_ID: [&str; 3] = ["imap.163.com", "imap.126.com", "imap.yeah.net"];
/// 이보다 큰 메일은 머리만 남긴다(첨부가 큰 메일을 통째로 받지 않는다).
const BODY_MAX_BYTES: u32 = 512 * 1024;
const TEXT_MAX_CHARS: usize = 4000;
/// 보이지 않는 글자가 이만큼 이어지면 채움으로 본다. 하나씩은 낱말 안에서도 쓰인다.
const FILLER_MIN: usize = 3;

// 앱 HTTP(reqwest rustls-tls)와 같은 ring 공급자를 쓴다. aws-lc-rs 는 C 빌드가 붙어 들이지 않는다.
#[allow(deprecated)]
static TLS: LazyLock<TlsConnector> = LazyLock::new(|| {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let cfg = ClientConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("tls versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    TlsConnector::from(Arc::new(cfg))
});

#[derive(Debug, Clone, PartialEq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

/// `호스트[:포트]`. 포트를 빼면 993.
pub fn server(s: &str) -> AppResult<Server> {
    parse_server(s.trim().trim_start_matches("imaps://"), IMAPS_PORT, "IMAP")
}

/// 평문은 루프백의 기본 아닌 포트만(개발용 시험 서버).
fn parse_server(s: &str, default_port: u16, what: &str) -> AppResult<Server> {
    let bad = || AppError::invalid(format!("{what} server: {s}"));
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
        None => (s, default_port),
    };
    if host.is_empty() || host.contains('/') {
        return Err(bad());
    }
    let loopback = matches!(host, "127.0.0.1" | "localhost" | "::1");
    Ok(Server {
        host: host.to_ascii_lowercase(),
        port,
        tls: !(loopback && port != default_port),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Addr {
    /// 소문자
    pub email: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mail {
    pub uid: u32,
    /// `<>` 없이
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub subject: Option<String>,
    pub from: Option<Addr>,
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub date: Option<DateTime<Utc>>,
    pub text: Option<String>,
    pub list_id: Option<String>,
    /// 사람이 아니라 기계가 보낸 메일(Auto-Submitted · Precedence bulk/list · List-Unsubscribe)
    pub automated: bool,
}

/// 받은 메일과 다음에 이어 읽을 자리(UIDVALIDITY · 마지막 UID).
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub uid_validity: u32,
    pub last_uid: u32,
    pub mails: Vec<Mail>,
}

/// IMAP 경계. 앱은 [`LiveMailbox`], 시험은 `fake::FakeMailbox`.
#[async_trait]
pub trait Mailbox: Send + Sync {
    /// 로그인하고 받은편지함을 열어 본다. 비밀번호 확인용.
    async fn check(&self, srv: &Server, user: &str, password: &str) -> AppResult<()>;
    /// 받은편지함에서 `after`(UIDVALIDITY, UID) 다음 메일을, 자리가 없거나 바뀌었으면 `since` 날짜부터 읽는다. 최대 `limit` 통(오래된 것부터).
    async fn inbox(
        &self,
        srv: &Server,
        user: &str,
        password: &str,
        after: Option<(u32, u32)>,
        since: NaiveDate,
        limit: usize,
    ) -> AppResult<Batch>;
}

#[derive(Debug, Default)]
pub struct LiveMailbox;

#[async_trait]
impl Mailbox for LiveMailbox {
    async fn check(&self, srv: &Server, user: &str, password: &str) -> AppResult<()> {
        let mut s = login(srv, user, password).await?;
        s.examine(INBOX)
            .await
            .map_err(|e| unavailable("examine", e))?;
        s.logout().await.map_err(|e| unavailable("logout", e))
    }

    async fn inbox(
        &self,
        srv: &Server,
        user: &str,
        password: &str,
        after: Option<(u32, u32)>,
        since: NaiveDate,
        limit: usize,
    ) -> AppResult<Batch> {
        fetch_inbox(srv, user, password, after, since, limit).await
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug> Stream for T {}

fn unavailable(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("mail server {what}: {e}"))
}

async fn connect(srv: &Server) -> AppResult<Box<dyn Stream>> {
    let tcp = tokio::time::timeout(TIMEOUT, TcpStream::connect((srv.host.as_str(), srv.port)))
        .await
        .map_err(|_| unavailable("connect", "timed out"))?
        .map_err(|e| unavailable("connect", e))?;
    if !srv.tls {
        return Ok(Box::new(tcp));
    }
    start_tls(&srv.host, Box::new(tcp)).await
}

async fn start_tls(host: &str, io: Box<dyn Stream>) -> AppResult<Box<dyn Stream>> {
    let name = ServerName::try_from(host.to_string()).map_err(|e| unavailable("server name", e))?;
    let tls = tokio::time::timeout(TIMEOUT, TLS.connect(name, io))
        .await
        .map_err(|_| unavailable("tls", "timed out"))?
        .map_err(|e| unavailable("tls", e))?;
    Ok(Box::new(tls))
}

async fn login(
    srv: &Server,
    user: &str,
    password: &str,
) -> AppResult<async_imap::Session<Box<dyn Stream>>> {
    let mut client = Client::new(connect(srv).await?);
    client
        .read_response()
        .await
        .map_err(|e| unavailable("greeting", e))?;
    match tokio::time::timeout(TIMEOUT, client.login(user, password)).await {
        Err(_) => Err(unavailable("login", "timed out")),
        Ok(Ok(mut s)) => {
            if NEEDS_ID.contains(&srv.host.as_str()) {
                s.id([("name", Some("tting-task-manager"))])
                    .await
                    .map_err(|e| unavailable("id", e))?;
            }
            Ok(s)
        }
        Ok(Err((async_imap::error::Error::No(m), _))) => {
            Err(AppError::forbidden(format!("IMAP login rejected: {m}")))
        }
        Ok(Err((e, _))) => Err(unavailable("login", e)),
    }
}

async fn fetch_inbox(
    srv: &Server,
    user: &str,
    password: &str,
    after: Option<(u32, u32)>,
    since: NaiveDate,
    limit: usize,
) -> AppResult<Batch> {
    let mut s = login(srv, user, password).await?;
    let mbox = s
        .examine(INBOX)
        .await
        .map_err(|e| unavailable("examine", e))?;
    let validity = mbox.uid_validity.unwrap_or(0);
    let query = match after {
        Some((v, uid)) if v == validity => format!("UID {}:*", uid + 1),
        _ => format!("SINCE {}", since.format("%d-%b-%Y")),
    };
    let floor = after.filter(|(v, _)| *v == validity).map_or(0, |(_, u)| u);
    let mut uids: Vec<u32> = s
        .uid_search(&query)
        .await
        .map_err(|e| unavailable("search", e))?
        .into_iter()
        .filter(|u| *u > floor)
        .collect();
    uids.sort_unstable();
    uids.truncate(limit);
    let mut mails = Vec::new();
    for chunk in uids.chunks(50) {
        let set = chunk
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let sizes: Vec<(u32, u32)> = s
            .uid_fetch(&set, "(UID RFC822.SIZE)")
            .await
            .map_err(|e| unavailable("fetch", e))?
            .try_filter_map(|f| async move { Ok(f.uid.map(|u| (u, f.size.unwrap_or(0)))) })
            .try_collect()
            .await
            .map_err(|e| unavailable("fetch", e))?;
        let (small, big): (Vec<_>, Vec<_>) =
            sizes.into_iter().partition(|(_, n)| *n <= BODY_MAX_BYTES);
        for (set, item, whole) in [
            (
                small
                    .iter()
                    .map(|(u, _)| u.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
                "(UID INTERNALDATE BODY.PEEK[])",
                true,
            ),
            (
                big.iter()
                    .map(|(u, _)| u.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
                "(UID INTERNALDATE BODY.PEEK[HEADER])",
                false,
            ),
        ] {
            if set.is_empty() {
                continue;
            }
            let fetched: Vec<_> = s
                .uid_fetch(&set, item)
                .await
                .map_err(|e| unavailable("fetch", e))?
                .try_collect()
                .await
                .map_err(|e| unavailable("fetch", e))?;
            for f in fetched {
                let Some(uid) = f.uid else { continue };
                let raw = if whole { f.body() } else { f.header() };
                if let Some(raw) = raw {
                    mails.push(parse(uid, raw, f.internal_date().map(|d| d.to_utc())));
                }
            }
        }
    }
    s.logout().await.map_err(|e| unavailable("logout", e))?;
    mails.sort_by_key(|m| m.uid);
    let last_uid = mails.last().map_or(floor, |m| m.uid.max(floor));
    Ok(Batch {
        uid_validity: validity,
        last_uid,
        mails,
    })
}

fn addrs(a: Option<AddressList<'_>>) -> Vec<Addr> {
    let Some(a) = a else { return vec![] };
    a.mailboxes()
        .filter_map(|x| {
            Some(Addr {
                email: x.address()?.trim().to_ascii_lowercase(),
                name: x
                    .name()
                    .map(str::to_string)
                    .filter(|n| !n.trim().is_empty()),
            })
        })
        .filter(|x| x.email.contains('@'))
        .collect()
}

/// 소식 메일이 목록의 미리 보기를 밀어내려고 넣는 보이지 않는 글자 묶음을 빈칸 하나로 바꾼다.
pub fn without_filler(s: &str) -> String {
    let hidden = |c: char| {
        matches!(
            c,
            '\u{34f}' | '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{feff}'
        )
    };
    let blank = |c: char| hidden(c) || matches!(c, ' ' | '\u{a0}' | '\u{2007}');
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(blank) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let (run, after) = rest.split_at(rest.find(|c| !blank(c)).unwrap_or(rest.len()));
        let filler = run.chars().filter(|c| hidden(*c)).count() >= FILLER_MIN;
        out.push_str(if filler { " " } else { run });
        rest = after;
    }
    out + rest
}

fn ids(v: Option<mail_parser::TextList<'_>>) -> Vec<String> {
    v.iter()
        .flat_map(|l| l.iter())
        .filter_map(compose::message_id)
        .collect()
}

fn header_raw(m: &mail_parser::Message<'_>, name: &str) -> Option<String> {
    let h = m.headers().get(name)?;
    let v = String::from_utf8_lossy(h.raw_value()).trim().to_string();
    (!v.is_empty()).then_some(v)
}

pub fn parse(uid: u32, raw: &[u8], internal: Option<DateTime<Utc>>) -> Mail {
    let Some(m) = MessageParser::default().parse(raw) else {
        return Mail {
            uid,
            message_id: None,
            in_reply_to: None,
            references: vec![],
            subject: None,
            from: None,
            to: vec![],
            cc: vec![],
            date: internal,
            text: None,
            list_id: None,
            automated: false,
        };
    };
    let lower = |s: Option<String>| s.map(|v| v.trim().to_ascii_lowercase());
    let auto = lower(header_raw(&m, "Auto-Submitted")).is_some_and(|v| v != "no")
        || lower(header_raw(&m, "Precedence"))
            .is_some_and(|v| matches!(v.as_str(), "bulk" | "list" | "junk"))
        || header_raw(&m, "List-Unsubscribe").is_some();
    let text = m
        .body_text(0)
        .map(|t| tting_task_manager_base::text::clip(without_filler(&t).trim(), TEXT_MAX_CHARS));
    Mail {
        uid,
        message_id: m.message_id().map(str::to_string),
        in_reply_to: ids(m.in_reply_to()).into_iter().next(),
        references: ids(m.references()),
        subject: m
            .subject()
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty()),
        from: addrs(m.from()).into_iter().next(),
        to: addrs(m.to()),
        cc: addrs(m.cc()),
        date: m
            .date()
            .and_then(|d| DateTime::from_timestamp(d.to_timestamp(), 0))
            .or(internal),
        text: text.filter(|t| !t.is_empty()),
        list_id: header_raw(&m, "List-Id"),
        automated: auto,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers() {
        assert_eq!(
            server("imap.naver.com").unwrap(),
            Server {
                host: "imap.naver.com".into(),
                port: 993,
                tls: true
            }
        );
        assert_eq!(server("IMAP.gmail.com:993").unwrap().host, "imap.gmail.com");
        assert!(
            !server("127.0.0.1:3143").unwrap().tls,
            "루프백 시험 서버만 평문"
        );
        assert!(server("mail.example.com:143").unwrap().tls, "바깥은 늘 TLS");
        assert!(server("a/b").is_err());
        assert!(server("x:port").is_err());
    }

    #[test]
    fn drops_only_long_runs_of_hidden_characters() {
        let filler = "\u{34f} \u{a0} \u{ad} ".repeat(40);
        assert_eq!(
            without_filler(&format!("See what’s changed {filler}Mina edited")),
            "See what’s changed Mina edited"
        );
        let words = "می\u{200c}خواهم  두 칸 · co\u{ad}operate";
        assert_eq!(without_filler(words), words);
        let raw =
            format!("From: n@x.com\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{filler}소식");
        assert_eq!(parse(1, raw.as_bytes(), None).text.as_deref(), Some("소식"));
    }

    #[test]
    fn parses_mail() {
        let raw = "Message-ID: <m1@example.com>\r\nFrom: =?UTF-8?B?6rmA7LKg7IiY?= <Kim@Example.com>\r\nTo: me@acme.com, Bob <bob@acme.com>\r\nCc: \"Lee\" <lee@acme.com>\r\nSubject: =?UTF-8?Q?=EC=A3=BC=EA=B0=84_=ED=9A=8C=EC=9D=98?=\r\nDate: Tue, 15 Dec 2026 10:00:00 +0900\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n안녕하세요\r\n";
        let m = parse(7, raw.as_bytes(), None);
        assert_eq!(m.message_id.as_deref(), Some("m1@example.com"));
        assert_eq!(m.subject.as_deref(), Some("주간 회의"));
        assert_eq!(m.from.as_ref().unwrap().email, "kim@example.com");
        assert_eq!(m.from.as_ref().unwrap().name.as_deref(), Some("김철수"));
        assert_eq!(
            m.to.iter().map(|a| a.email.as_str()).collect::<Vec<_>>(),
            ["me@acme.com", "bob@acme.com"]
        );
        assert_eq!(m.cc[0].email, "lee@acme.com");
        assert_eq!(m.date.unwrap().to_rfc3339(), "2026-12-15T01:00:00+00:00");
        assert_eq!(m.text.as_deref(), Some("안녕하세요"));
        assert!(!m.automated);
        let bulk = parse(
            8,
            b"From: n@x.com\r\nList-Unsubscribe: <mailto:u@x.com>\r\nSubject: news\r\n\r\nhi",
            None,
        );
        assert!(bulk.automated);
        let junk = parse(
            9,
            b"\xff\xfe",
            Some(DateTime::from_timestamp(0, 0).unwrap()),
        );
        assert_eq!(junk.uid, 9);
    }
}
