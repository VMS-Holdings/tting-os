//! 시험용 가짜 받은편지함과 SMTP 서버. 원문을 넣으면 UID 를 차례로 붙이고, 비밀번호가 다르면 거절한다.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::NaiveDate;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tting_task_manager_base::{AppError, AppResult};

use crate::{Batch, Mail, Mailbox, Server, parse};

#[derive(Debug)]
pub struct FakeMailbox {
    password: String,
    user: Option<String>,
    pub uid_validity: u32,
    mails: Mutex<Vec<Mail>>,
    /// 로그인한 `(호스트, 아이디)`.
    pub logins: Mutex<Vec<(String, String)>>,
}

impl FakeMailbox {
    pub fn new(password: &str) -> Self {
        Self {
            password: password.into(),
            user: None,
            uid_validity: 1,
            mails: Mutex::default(),
            logins: Mutex::default(),
        }
    }

    pub fn only(self, user: &str) -> Self {
        Self {
            user: Some(user.into()),
            ..self
        }
    }

    pub fn deliver(&self, raw: &str) -> u32 {
        let mut mails = self.mails.lock().unwrap();
        let uid = mails.last().map_or(1, |m| m.uid + 1);
        mails.push(parse(uid, raw.as_bytes(), None));
        uid
    }

    fn login(&self, srv: &Server, user: &str, password: &str) -> AppResult<()> {
        self.logins
            .lock()
            .unwrap()
            .push((srv.host.clone(), user.into()));
        if password != self.password || self.user.as_deref().is_some_and(|u| u != user) {
            return Err(AppError::forbidden("IMAP login rejected: fake"));
        }
        Ok(())
    }
}

#[async_trait]
impl Mailbox for FakeMailbox {
    async fn check(&self, srv: &Server, user: &str, password: &str) -> AppResult<()> {
        self.login(srv, user, password)
    }

    async fn inbox(
        &self,
        srv: &Server,
        user: &str,
        password: &str,
        after: Option<(u32, u32)>,
        _since: NaiveDate,
        limit: usize,
    ) -> AppResult<Batch> {
        self.login(srv, user, password)?;
        let floor = after
            .filter(|(v, _)| *v == self.uid_validity)
            .map_or(0, |(_, u)| u);
        let mails: Vec<Mail> = self
            .mails
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.uid > floor)
            .take(limit)
            .cloned()
            .collect();
        Ok(Batch {
            uid_validity: self.uid_validity,
            last_uid: mails.last().map_or(floor, |m| m.uid),
            mails,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SmtpMode {
    Accept,
    /// 이 글이 든 명령을 거절한다.
    Reject(&'static str),
    /// 본문을 받고 답 없이 끊는다.
    DropAfterData,
}

/// 정한 대로 답하는 로컬 SMTP 서버. 받은 줄을 모두 남긴다.
pub struct FakeSmtp {
    port: u16,
    mode: Arc<Mutex<SmtpMode>>,
    log: Arc<Mutex<String>>,
}

impl FakeSmtp {
    pub async fn start(mode: SmtpMode) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let me = Self {
            port: l.local_addr().unwrap().port(),
            mode: Arc::new(Mutex::new(mode)),
            log: Arc::default(),
        };
        let (mode, log) = (me.mode.clone(), me.log.clone());
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let mode = *mode.lock().unwrap();
                tokio::spawn(smtp_session(s, mode, log.clone()));
            }
        });
        me
    }

    pub fn set(&self, mode: SmtpMode) {
        *self.mode.lock().unwrap() = mode;
    }

    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn server(&self) -> Server {
        crate::smtp::server(&self.address()).unwrap()
    }

    pub fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }
}

async fn smtp_session(s: TcpStream, mode: SmtpMode, log: Arc<Mutex<String>>) -> Option<()> {
    let (r, mut w) = s.into_split();
    let mut r = BufReader::new(r);
    w.write_all(b"220 hi\r\n").await.ok()?;
    let mut data = false;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        log.lock().unwrap().push_str(&line);
        let out: &[u8] = match (data, mode) {
            (true, _) if line != ".\r\n" => continue,
            (true, SmtpMode::DropAfterData) => return None,
            (true, _) => {
                data = false;
                b"250 queued\r\n"
            }
            (_, SmtpMode::Reject(what)) if line.contains(what) => b"550 refused\r\n",
            _ if line.starts_with("EHLO") => b"250-hello\r\n250 AUTH LOGIN PLAIN\r\n",
            _ if line.starts_with("AUTH") => b"235 ok\r\n",
            _ if line.starts_with("DATA") => {
                data = true;
                b"354 go\r\n"
            }
            _ => b"250 ok\r\n",
        };
        w.write_all(out).await.ok()?;
    }
}
