//! 수집기 공용: 원문 저장 + 작성자 링크 + 활동, 링크 원문 찾기.

use std::sync::LazyLock;

use chrono::{DateTime, TimeDelta, Utc};
use regex::Regex;
use tting_task_manager_base::AppResult;
use tting_task_manager_db::Store;
use tting_task_manager_store::items::{self, Item, NewActivity, NewItem};
use tting_task_manager_store::ops;
use tting_task_manager_store::people::{self, SeenAccount};

use crate::env::{Account, CollectEnv, Report};

/// 링크가 든 글을 모은 뒤 이만큼 지나도 원문이 안 들어오면 `pending` 에서 `missing` 으로 옮긴다.
const LINK_WAIT: TimeDelta = TimeDelta::days(14);

static URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"https?://[^\s<>|"')\]]+"#).expect("url re"));

/// 본문 속 세부 수집 대상 링크 (GitHub · Linear · Notion · Slack · Jira).
pub fn detail_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = URL_RE
        .find_iter(text)
        .map(|m| m.as_str().trim_end_matches(['.', ',', '>']).to_string())
        .filter(|u| {
            [
                "github.com/",
                "linear.app/",
                "notion.so/",
                "notion.site/",
                "notion.com/",
                "slack.com/archives/",
                "atlassian.net/browse/",
            ]
            .iter()
            .any(|h| u.contains(h))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// JSON 포인터 자리의 문자열.
pub fn ptr_str<'a>(v: &'a serde_json::Value, path: &str) -> Option<&'a str> {
    v.pointer(path).and_then(serde_json::Value::as_str)
}

pub fn parse_time(s: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// 원문 저장 → `from` 링크 → 활동(collect_from 이후만). 저장된 원문을 돌려준다.
/// 다른 연결이 이미 가져온 같은 일정 · 메일인가. 구독한 캘린더 주소는 늘 양보한다.
pub(crate) async fn taken(
    env: &CollectEnv,
    item: &NewItem,
    field: &'static str,
    kind: &'static str,
    key: &str,
) -> AppResult<bool> {
    let same = items::same_key(&env.store, field, kind, key).await?;
    let own = |i: &Item| i.source == item.source && i.source_id == item.source_id;
    let feed = |source: &str| source == crate::ics::SOURCE;
    let others: Vec<&Item> = same
        .iter()
        .filter(|i| !own(i) && i.meta.get("sent").is_none())
        .filter(|i| {
            let account = i.account.as_deref().unwrap_or_default();
            env.config.accounts.contains_key(account) && Some(account) != item.account.as_deref()
        })
        .collect();
    let mine = same.iter().find(|i| own(i));
    if feed(&item.source) {
        if let (Some(m), false) = (mine, others.is_empty()) {
            items::retire(&env.store, &m.id, "duplicate").await?;
        }
        return Ok(!others.is_empty());
    }
    for i in others.iter().filter(|i| feed(&i.source)) {
        items::retire(&env.store, &i.id, "duplicate").await?;
    }
    Ok(mine.is_none() && others.iter().any(|i| !feed(&i.source)))
}

/// 수집 자료에 나온 계정의 사람. 명부에 없어도 이름 · 핸들 · 메일 가운데 하나를 알면 사람 노드가 생긴다.
pub async fn seen_person(
    store: &Store,
    acc: &Account,
    source: &str,
    id: &str,
    handle: Option<&str>,
    name: Option<&str>,
    email: Option<&str>,
) -> AppResult<Option<String>> {
    people::person_seen(
        store,
        SeenAccount {
            source: source.into(),
            account: Some(acc.name.clone()),
            account_id: id.into(),
            handle: handle.map(str::to_string),
            name: name.map(str::to_string),
            email: email.map(str::to_string),
        },
    )
    .await
}

/// 한 회차에 보낸 사람을 다시 잇는 옛 원문 수.
pub const OLD_SENDERS_PER_RUN: i64 = 200;

/// 예전에 모은 메일 가운데 보낸 사람이 이어지지 않은 것을 잇는다 (그때는 명부 사람만 이었다). 이은 수.
pub async fn link_old_mail_senders(store: &Store) -> AppResult<usize> {
    let mut linked = 0;
    for it in people::without_sender(store, "mail", None, OLD_SENDERS_PER_RUN).await? {
        let from = &it.meta["from"];
        let human = it.meta.get("sent").is_none() && it.meta["automated"] != true;
        let person = match from["email"].as_str().filter(|_| human) {
            Some(mail) => {
                let seen = SeenAccount {
                    source: "email".into(),
                    account: it.account.clone(),
                    account_id: mail.into(),
                    name: from["name"].as_str().map(str::to_string),
                    email: Some(mail.into()),
                    ..Default::default()
                };
                people::person_seen(store, seen).await?
            }
            None => None,
        };
        people::set_sender(store, &it.id, person.as_deref()).await?;
        linked += usize::from(person.is_some());
    }
    Ok(linked)
}

pub async fn save(
    store: &Store,
    acc: &Account,
    rep: &mut Report,
    item: NewItem,
    actor: Option<&str>,
    verb: &str,
    at: DateTime<Utc>,
) -> AppResult<Item> {
    let source = item.source.clone();
    let up = items::upsert_item(store, item).await?;
    rep.bump(if up.inserted {
        "inserted"
    } else if up.changed {
        "changed"
    } else {
        "seen"
    });
    if let Some(p) = actor {
        items::add_link(store, &up.item.id, p, "from", "collect", None).await?;
    }
    if acc.allows(at) {
        let ev = NewActivity {
            source,
            source_event_id: format!("{}@{}", up.item.source_id, at.timestamp_millis()),
            verb: verb.into(),
            actor_id: actor.map(str::to_string),
            object_id: Some(up.item.id.clone()),
            occurred_at: at,
            ..Default::default()
        };
        if items::insert_activity(store, ev, acc.collect_from).await? {
            rep.bump("activities");
        }
    }
    Ok(up.item)
}

/// 본문 링크를 link_refs 에 적고, 이미 있는 원문이면 `mentions` 로 잇는다.
pub async fn record_link_refs(
    store: &Store,
    item: &Item,
    text: &str,
    rep: &mut Report,
) -> AppResult<()> {
    for url in detail_urls(text) {
        let target = items::find_by_url(store, &url).await?;
        ops::add_link_ref(
            store,
            &item.id,
            &url,
            target.as_ref().map(|t| t.id.as_str()),
        )
        .await?;
        rep.bump("link_refs");
        if let Some(t) = target
            && t.id != item.id
            && tting_task_manager_store::check_rel("mentions", &item.kind, &t.kind).is_ok()
        {
            items::add_link(store, &item.id, &t.id, "mentions", "collect", Some(&url)).await?;
        }
    }
    Ok(())
}

/// 원문을 못 찾은 link_refs 를 다시 맞춰 본다 (나중에 수집된 원문).
pub async fn resolve_link_refs(store: &Store) -> AppResult<usize> {
    let mut n = 0;
    for r in ops::resolvable_link_refs(store).await? {
        let Some(target) = r.target_item_id.as_deref() else {
            continue;
        };
        ops::add_link_ref(store, &r.message_id, &r.url, Some(target)).await?;
        if let (Ok(src), Ok(t)) = (
            items::get_item(store, &r.message_id).await,
            items::get_item(store, target).await,
        ) && tting_task_manager_store::check_rel("mentions", &src.kind, &t.kind).is_ok()
            && src.id != t.id
        {
            items::add_link(store, &src.id, &t.id, "mentions", "collect", Some(&r.url)).await?;
        }
        n += 1;
    }
    ops::stop_waiting_for_links(store, Utc::now() - LINK_WAIT).await?;
    Ok(n)
}

/// `mentions` 사람 링크. 이미 보강된 글에 새로 붙은 멘션이면 late_addressed 로 표시한다.
pub async fn mention_person(
    store: &Store,
    item: &Item,
    person_id: &str,
    evidence: Option<&str>,
) -> AppResult<()> {
    let added =
        items::add_link(store, &item.id, person_id, "mentions", "collect", evidence).await?;
    if added && item.meta.get("enriched_at").is_some() {
        items::merge_meta(
            store,
            &item.id,
            &serde_json::json!({"late_addressed": person_id}),
        )
        .await?;
    }
    Ok(())
}

/// 담당 지정 · 리뷰 요청 활동 (`target_id` = 받은 사람). 링크가 새로 생겼을 때만 부른다.
/// 자동 트리거(runs)가 이 활동을 읽는다.
pub async fn target_activity(
    store: &Store,
    acc: &Account,
    rep: &mut Report,
    item: &Item,
    person_id: &str,
    verb: &str,
    at: DateTime<Utc>,
) -> AppResult<()> {
    if !acc.allows(at) {
        return Ok(());
    }
    let ev = NewActivity {
        source: item.source.clone(),
        source_event_id: format!("{}#{verb}@{person_id}", item.source_id),
        verb: verb.into(),
        object_id: Some(item.id.clone()),
        target_id: Some(person_id.to_string()),
        occurred_at: at,
        ..Default::default()
    };
    if items::insert_activity(store, ev, acc.collect_from).await? {
        rep.bump(verb);
    }
    Ok(())
}

/// URL 질의 문자열 (`application/x-www-form-urlencoded`).
pub(crate) fn query(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_urls_include_jira_issues() {
        assert_eq!(
            detail_urls(
                "봐 주세요 <https://acme.atlassian.net/browse/OPS-7>, https://linear.app/x/issue/AD-1. https://example.com/a"
            ),
            vec![
                "https://acme.atlassian.net/browse/OPS-7",
                "https://linear.app/x/issue/AD-1"
            ]
        );
    }
}
