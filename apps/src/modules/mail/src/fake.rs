//! 시험용 가짜 받은편지함. 원문을 넣으면 UID 를 차례로 붙이고, 비밀번호가 다르면 거절한다.

use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use tting_os_base::{AppError, AppResult};

use crate::{Batch, Mail, Mailbox, Server, parse};

#[derive(Debug)]
pub struct FakeMailbox {
    password: String,
    pub uid_validity: u32,
    mails: Mutex<Vec<Mail>>,
    /// 로그인한 `(호스트, 아이디)`.
    pub logins: Mutex<Vec<(String, String)>>,
}

impl FakeMailbox {
    pub fn new(password: &str) -> Self {
        Self {
            password: password.into(),
            uid_validity: 1,
            mails: Mutex::default(),
            logins: Mutex::default(),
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
        if password != self.password {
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
