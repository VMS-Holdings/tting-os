//! IMAP 받은편지함(네이버 · Gmail 앱 비밀번호 · 다른 서버). 계정 `server` · `username` 과 앱 서버가 내주는 비밀번호로 읽기만 한다.
//! 보낸 사람은 명부 사람이면 `from` 으로 잇는다. 이어 읽을 자리는 `UIDVALIDITY:UID` 커서.

use async_trait::async_trait;
use chrono::Duration;
use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_mail::Mail;
use tting_task_manager_store::items::{self, NewItem};
use tting_task_manager_store::ops;

use crate::Collector;
use crate::common::{save, seen_person, taken};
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
        let password = env.tokens.secret(&acc.name).await?;
        let (Some(user), Some(server)) = (acc.extra_str("username"), acc.extra_str("server"))
        else {
            return Err(tting_task_manager_accounts::client::not_connected(
                &acc.name,
            ));
        };
        let srv = tting_task_manager_mail::server(&server)?;
        let sub =
            ops::ensure_subscription(&env.store, &acc.name, SOURCE, "account", &acc.name, None)
                .await?;
        let after = cursor(ops::get_cursor(&env.store, &sub.id).await?.as_deref());
        let since = tting_task_manager_base::time::today_kst() - Duration::days(FIRST_DAYS);
        let batch = env
            .mailbox
            .inbox(&srv, &user, password.expose(), after, since, PER_RUN)
            .await?;
        for m in &batch.mails {
            let source_id = match &m.message_id {
                Some(id) => id.clone(),
                None => format!("{}/{}/{}/{}", srv.host, acc.name, batch.uid_validity, m.uid),
            };
            save_mail(env, acc, SOURCE, source_id, m, json!({"uid": m.uid}), rep).await?;
        }
        let next = format!("{}:{}", batch.uid_validity, batch.last_uid);
        ops::set_sync(&env.store, &sub.id, Some(&next), "ok", None).await
    }
}

/// 메일 하나 → `kind=mail`. `extra` 는 소스마다 다른 meta(UID · 스레드 등).
pub(crate) async fn save_mail(
    env: &CollectEnv,
    acc: &Account,
    source: &str,
    source_id: String,
    m: &Mail,
    extra: serde_json::Value,
    rep: &mut Report,
) -> AppResult<()> {
    // 자동 메일의 보낸 주소는 사람이 아니다: 명부에 있을 때만 잇는다
    let from = match &m.from {
        Some(a) if m.automated => items::person_for(&env.store, "email", &a.email).await?,
        Some(a) => {
            let (mail, name) = (Some(a.email.as_str()), a.name.as_deref());
            seen_person(&env.store, acc, "email", &a.email, None, name, mail).await?
        }
        None => None,
    };
    let at = m.date.unwrap_or_else(chrono::Utc::now);
    let body = m.text.as_deref().map(tting_task_manager_scrub::scrub);
    let mut meta = json!({
        "from": m.from,
        "to": m.to,
        "cc": m.cc,
        "message_id": m.message_id,
        "references": m.references,
        "list_id": m.list_id,
        "automated": m.automated,
        "account": acc.name,
    });
    if let (Some(meta), serde_json::Value::Object(more)) = (meta.as_object_mut(), extra) {
        meta.extend(more);
    }
    let item = NewItem {
        kind: "mail".into(),
        title: m.subject.clone(),
        body,
        source: source.into(),
        source_id,
        account: Some(acc.name.clone()),
        meta,
        created_at: Some(at),
        updated_at: Some(at),
        ..Default::default()
    };
    if let Some(id) = m.message_id.as_deref().filter(|i| i.contains('@'))
        && item.meta.get("sent").is_none()
        && taken(env, &item, "message_id", "mail", id).await?
    {
        rep.bump("drop:duplicate");
        return Ok(());
    }
    let verb = match item.meta.get("sent") {
        Some(_) => "sent",
        None => "received",
    };
    save(&env.store, acc, rep, item, from.as_deref(), verb, at).await?;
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
