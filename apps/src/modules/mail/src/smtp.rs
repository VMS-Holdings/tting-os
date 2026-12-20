//! SMTP 로 메일 한 통 보내기. 465 는 암시적 TLS, 그 밖은 STARTTLS 를 요구하고, 개발용 루프백만 평문을 허락한다.
//! 본문을 다 보낸 뒤 답을 못 받으면 나갔는지 알 수 없어 [`SendError::Unknown`] 으로 나눈다.

use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tting_task_manager_base::{AppError, AppResult};

use crate::{Server, Stream, TIMEOUT, connect, start_tls};

pub const SMTPS_PORT: u16 = 465;
/// 서버가 본문을 받고 답하기까지(RFC 5321 §4.5.3.2.6 은 10분).
const DATA_TIMEOUT: Duration = Duration::from_secs(180);
const LINE_MAX: usize = 2000;
const HELLO: &str = "tting-task-manager";

/// 보내지 못한 이유.
#[derive(Debug)]
pub enum SendError {
    /// 확실히 나가지 않았다.
    NotSent(Box<AppError>),
    /// 나갔을 수도 있다. 다시 보내면 두 통이 될 수 있다.
    Unknown(Box<AppError>),
}

impl SendError {
    pub fn unknown(e: AppError) -> Self {
        Self::Unknown(Box::new(e))
    }
}

impl From<AppError> for SendError {
    fn from(e: AppError) -> Self {
        Self::NotSent(Box::new(e))
    }
}

/// SMTP 경계. 앱은 [`LiveSmtp`], 시험은 가짜나 로컬 서버.
#[async_trait]
pub trait Smtp: Send + Sync {
    /// 로그인만 해 본다.
    async fn check(&self, srv: &Server, user: &str, password: &str) -> AppResult<()>;
    async fn send(
        &self,
        srv: &Server,
        user: &str,
        password: &str,
        from: &str,
        to: &[&str],
        raw: &[u8],
    ) -> Result<(), SendError>;
}

#[derive(Debug, Default)]
pub struct LiveSmtp;

/// `호스트[:포트]`. 포트를 빼면 465.
pub fn server(s: &str) -> AppResult<Server> {
    crate::parse_server(s.trim().trim_start_matches("smtps://"), SMTPS_PORT, "SMTP")
}

fn unavailable(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("SMTP {what}: {e}"))
}

struct Reply {
    code: u16,
    lines: Vec<String>,
}

impl Reply {
    fn text(&self) -> String {
        tting_task_manager_base::text::clip(&self.lines.join(" "), 200)
    }

    fn auth(&self, method: &str) -> bool {
        self.lines.iter().any(|l| {
            let l = l.to_ascii_uppercase().replace('=', " ");
            l.starts_with("AUTH ") && l.split_whitespace().any(|w| w == method)
        })
    }
}

struct Conn {
    io: BufReader<Box<dyn Stream>>,
}

impl Conn {
    async fn reply(&mut self, wait: Duration) -> AppResult<Reply> {
        let read = async {
            let mut lines = Vec::new();
            loop {
                let mut line = String::new();
                let n = self
                    .io
                    .read_line(&mut line)
                    .await
                    .map_err(|e| unavailable("read", e))?;
                if n == 0 || line.len() > LINE_MAX {
                    return Err(unavailable("read", "connection closed"));
                }
                let line = line.trim_end();
                let code = line.get(..3).and_then(|c| c.parse().ok());
                let code: u16 = code.ok_or_else(|| unavailable("read", "unexpected reply"))?;
                lines.push(line.get(4..).unwrap_or_default().to_string());
                if line.as_bytes().get(3) != Some(&b'-') {
                    return Ok(Reply { code, lines });
                }
            }
        };
        tokio::time::timeout(wait, read)
            .await
            .map_err(|_| unavailable("read", "timed out"))?
    }

    async fn write(&mut self, bytes: &[u8]) -> AppResult<()> {
        let w = async {
            self.io.get_mut().write_all(bytes).await?;
            self.io.get_mut().flush().await
        };
        tokio::time::timeout(DATA_TIMEOUT, w)
            .await
            .map_err(|_| unavailable("write", "timed out"))?
            .map_err(|e| unavailable("write", e))
    }

    async fn cmd(&mut self, line: &str) -> AppResult<Reply> {
        self.write(format!("{line}\r\n").as_bytes()).await?;
        self.reply(TIMEOUT).await
    }

    async fn hello(&mut self) -> AppResult<Reply> {
        let r = self.cmd(&format!("EHLO {HELLO}")).await?;
        if r.code == 250 {
            return Ok(r);
        }
        Err(unavailable("EHLO", r.text()))
    }
}

async fn open(srv: &Server, user: &str, password: &str) -> AppResult<Conn> {
    let plain = Server {
        tls: srv.tls && srv.port == SMTPS_PORT,
        ..srv.clone()
    };
    let mut c = Conn {
        io: BufReader::new(connect(&plain).await?),
    };
    let hi = c.reply(TIMEOUT).await?;
    if hi.code != 220 {
        return Err(unavailable("greeting", hi.text()));
    }
    let mut caps = c.hello().await?;
    if srv.tls && !plain.tls {
        let r = c.cmd("STARTTLS").await?;
        // 암호화를 못 하면 비밀번호를 보내지 않는다.
        if r.code != 220 || !c.io.buffer().is_empty() {
            return Err(unavailable(
                "STARTTLS",
                "the server does not offer encryption",
            ));
        }
        c.io = BufReader::new(start_tls(&srv.host, c.io.into_inner()).await?);
        caps = c.hello().await?;
    }
    let r = if caps.auth("PLAIN") || !caps.auth("LOGIN") {
        let token = STANDARD.encode(format!("\0{user}\0{password}"));
        c.cmd(&format!("AUTH PLAIN {token}")).await?
    } else {
        let first = c.cmd("AUTH LOGIN").await?;
        if first.code != 334 {
            return Err(unavailable("AUTH", first.text()));
        }
        c.cmd(&STANDARD.encode(user)).await?;
        c.cmd(&STANDARD.encode(password)).await?
    };
    match r.code {
        235 => Ok(c),
        500..=599 => Err(AppError::forbidden(format!(
            "SMTP login rejected: {}",
            r.text()
        ))),
        _ => Err(unavailable("AUTH", r.text())),
    }
}

/// 줄 끝을 CRLF 로 맞추고 줄 머리의 점을 하나 더 붙인다(RFC 5321 §4.5.2).
fn stuff(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 50);
    for line in raw.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.starts_with(b".") {
            out.push(b'.');
        }
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b".\r\n");
    out
}

fn refused(what: &str, r: &Reply) -> AppError {
    let text = format!("{what}: {} {}", r.code, r.text());
    AppError::invalid(format!("SMTP {text}")).keyed("server.error.mail_refused", "reason", text)
}

#[async_trait]
impl Smtp for LiveSmtp {
    async fn check(&self, srv: &Server, user: &str, password: &str) -> AppResult<()> {
        let mut c = open(srv, user, password).await?;
        let _ = c.cmd("QUIT").await;
        Ok(())
    }

    async fn send(
        &self,
        srv: &Server,
        user: &str,
        password: &str,
        from: &str,
        to: &[&str],
        raw: &[u8],
    ) -> Result<(), SendError> {
        let mut c = open(srv, user, password).await?;
        let r = c.cmd(&format!("MAIL FROM:<{from}>")).await?;
        if r.code != 250 {
            return Err(refused(from, &r).into());
        }
        // 한 사람이라도 거절되면 아무에게도 보내지 않는다.
        for addr in to {
            let r = c.cmd(&format!("RCPT TO:<{addr}>")).await?;
            if !(250..=251).contains(&r.code) {
                return Err(refused(addr, &r).into());
            }
        }
        let r = c.cmd("DATA").await?;
        if r.code != 354 {
            return Err(refused("DATA", &r).into());
        }
        c.write(&stuff(raw)).await.map_err(SendError::unknown)?;
        let r = c.reply(DATA_TIMEOUT).await.map_err(SendError::unknown)?;
        if r.code != 250 {
            return Err(refused("DATA", &r).into());
        }
        let _ = c.cmd("QUIT").await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSmtp, SmtpMode};

    async fn run(srv: &Server) -> Result<(), SendError> {
        let m = crate::compose::tests::sample();
        LiveSmtp
            .send(
                srv,
                "jin",
                "pw",
                &m.from.email,
                &m.recipients(),
                &m.mime().unwrap(),
            )
            .await
    }

    #[tokio::test]
    async fn sends_envelope_and_body() {
        let srv = FakeSmtp::start(SmtpMode::Accept).await;
        run(&srv.server()).await.unwrap();
        let log = srv.log();
        assert!(log.contains("MAIL FROM:<jin@example.com>"));
        assert!(
            log.contains("RCPT TO:<boss@acme.com>"),
            "숨은 참조는 봉투에만"
        );
        assert!(log.contains("Message-ID: <d1@tting-task-manager>"));
    }

    #[tokio::test]
    async fn refused_recipient_sends_nothing_and_lost_reply_is_unknown() {
        let srv = FakeSmtp::start(SmtpMode::Reject("lee@acme.com")).await;
        match run(&srv.server()).await {
            Err(SendError::NotSent(e)) => assert!(e.text().contains("lee@acme.com")),
            o => panic!("{o:?}"),
        }
        assert!(!srv.log().contains("DATA"));
        let srv = FakeSmtp::start(SmtpMode::DropAfterData).await;
        assert!(matches!(
            run(&srv.server()).await,
            Err(SendError::Unknown(_))
        ));
    }

    #[test]
    fn servers_and_stuffing() {
        assert_eq!(server("smtp.naver.com").unwrap().port, 465);
        assert!(
            server("smtp.example.com:587").unwrap().tls,
            "바깥은 늘 암호화"
        );
        assert!(!server("127.0.0.1:3025").unwrap().tls);
        assert_eq!(stuff(b"a\n.b\r\nc"), b"a\r\n..b\r\nc\r\n.\r\n");
    }
}
