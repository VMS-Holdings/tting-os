//! IMAP 받은편지함(네이버 · Gmail 앱 비밀번호 · 다른 서버). 계정 `server` · `username` 과 앱 서버가 내주는 비밀번호로 읽기만 한다.
//! 보낸 사람은 명부 사람이면 `from` 으로 잇는다. 이어 읽을 자리는 `UIDVALIDITY:UID` 커서.

use async_trait::async_trait;
use chrono::Duration;
use serde_json::json;
use tting_os_base::AppResult;
use tting_os_mail::Mail;
use tting_os_store::items::{self, NewItem};
use tting_os_store::ops;

use crate::Collector;
use crate::common::save;
use crate::env::{Account, CollectEnv, Report};

pub(crate) const SOURCE: &str = "imap";
/// 처음 읽을 때 거슬러 올라가는 날수.
const FIRST_DAYS: i64 = 14;
/// 한 회차에 읽는 메일 수. 넘치면 다음 회차에 이어 읽는다.
const PER_RUN: usize = 200;

pub struct Imap;

fn cursor(s: Option<&str>) -> Option<(u32, u32)> {
    let (v, u) = s?.split_once(':')?;
    Some((v.parse().ok()?, u.parse().ok()?))
}

#[async_trait]
impl Collector for Imap {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let password = env.tokens.password(&acc.name).await?;
        let (Some(user), Some(server)) = (acc.extra_str("username"), acc.extra_str("server"))
        else {
            return Err(tting_os_accounts::client::not_connected(&acc.name));
        };
        let srv = tting_os_mail::server(&server)?;
        let sub =
            ops::ensure_subscription(&env.store, &acc.name, SOURCE, "account", &acc.name, None)
                .await?;
        let after = cursor(ops::get_cursor(&env.store, &sub.id).await?.as_deref());
        let since = tting_os_base::time::today_kst() - Duration::days(FIRST_DAYS);
        let batch = env
            .mailbox
            .inbox(&srv, &user, password.expose(), after, since, PER_RUN)
            .await?;
        for m in &batch.mails {
            save_mail(env, acc, &srv.host, batch.uid_validity, m, rep).await?;
        }
        let next = format!("{}:{}", batch.uid_validity, batch.last_uid);
        ops::set_sync(&env.store, &sub.id, Some(&next), "ok", None).await
    }
}

async fn save_mail(
    env: &CollectEnv,
    acc: &Account,
    host: &str,
    validity: u32,
    m: &Mail,
    rep: &mut Report,
) -> AppResult<()> {
    let from = match &m.from {
        Some(a) => items::person_for(&env.store, "email", &a.email).await?,
        None => None,
    };
    let at = m.date.unwrap_or_else(chrono::Utc::now);
    let source_id = match &m.message_id {
        Some(id) => id.clone(),
        None => format!("{host}/{}/{validity}/{}", acc.name, m.uid),
    };
    let body = m.text.as_deref().map(tting_os_scrub::scrub);
    let item = NewItem {
        kind: "mail".into(),
        title: m.subject.clone(),
        body,
        source: SOURCE.into(),
        source_id,
        account: Some(acc.name.clone()),
        meta: json!({
            "from": m.from,
            "to": m.to,
            "cc": m.cc,
            "message_id": m.message_id,
            "list_id": m.list_id,
            "automated": m.automated,
            "uid": m.uid,
            "account": acc.name,
        }),
        created_at: Some(at),
        updated_at: Some(at),
        ..Default::default()
    };
    save(&env.store, acc, rep, item, from.as_deref(), "received", at).await?;
    if m.automated {
        rep.bump("automated");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors() {
        assert_eq!(cursor(Some("7:120")), Some((7, 120)));
        assert_eq!(cursor(Some("bad")), None);
        assert_eq!(cursor(None), None);
    }
}
