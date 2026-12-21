//! 대화 · 사람을 이름으로 찾고 메시지를 읽는 줄로 바꾼다. 이름은 계정마다 메모리에만 잠깐 둔다.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use crate::api::Api;
use crate::text::{body, mentioned, plain, ts_time};

const KEEP: Duration = Duration::from_secs(10 * 60);
const PAGE: &str = "500";
const PAGES_MAX: usize = 10;
/// 모르는 사람이 이보다 많으면 한 명씩 묻지 않고 명단을 받는다.
const ASK_ONE_BY_ONE: usize = 8;
pub(crate) const KINDS: [&str; 4] = ["public", "private", "dm", "group_dm"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub handle: String,
    pub title: Option<String>,
    pub email: Option<String>,
    pub bot: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub id: String,
    /// 1:1 이면 상대 이름
    pub name: String,
    /// [`KINDS`]
    pub kind: &'static str,
    pub topic: Option<String>,
    /// 1:1 의 상대
    pub user: Option<String>,
}

/// 메시지 링크나 대화 id 가 가리키는 곳.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub channel: String,
    pub ts: Option<String>,
    pub thread: Option<String>,
}

#[derive(Default)]
struct Known {
    people: HashMap<String, Person>,
    /// 명단을 다 받은 때
    all_people: Option<Instant>,
    channels: Option<(Instant, Vec<Channel>)>,
}

static KNOWN: LazyLock<Mutex<HashMap<String, Known>>> = LazyLock::new(Default::default);

fn is_id(s: &str, first: &[char]) -> bool {
    s.len() >= 9
        && s.starts_with(first)
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// 사람 id. `<@U…>` 모양도 받는다.
pub fn person_of(s: &str) -> Option<&str> {
    let s = s.trim().trim_start_matches("<@").trim_end_matches('>');
    let s = s.split('|').next().unwrap_or(s);
    is_id(s, &['U', 'W']).then_some(s)
}

/// 대화 id 또는 `https://<팀>.slack.com/archives/C…/p…?thread_ts=…`.
pub fn place_of(s: &str) -> Option<Place> {
    let s = s.trim();
    if is_id(s, &['C', 'D', 'G']) {
        return Some(Place {
            channel: s.to_string(),
            ..Default::default()
        });
    }
    let u = url::Url::parse(s).ok()?;
    u.host_str().filter(|h| h.ends_with("slack.com"))?;
    let mut path = u.path_segments()?.skip_while(|p| *p != "archives").skip(1);
    let channel = path.next().filter(|c| is_id(c, &['C', 'D', 'G']))?;
    let ts = path.next().and_then(|p| {
        let d = p
            .strip_prefix('p')
            .filter(|d| d.len() > 6 && d.chars().all(|c| c.is_ascii_digit()))?;
        let (secs, micros) = d.split_at(d.len() - 6);
        Some(format!("{secs}.{micros}"))
    });
    let thread = u
        .query_pairs()
        .find(|(k, _)| k == "thread_ts")
        .map(|(_, v)| v.to_string());
    Some(Place {
        channel: channel.to_string(),
        ts,
        thread,
    })
}

fn person(u: &Value) -> Option<Person> {
    let text = |p: &str| {
        let s = u.pointer(p)?.as_str()?.trim();
        (!s.is_empty()).then(|| s.to_string())
    };
    let id = text("/id")?;
    let handle = text("/name").unwrap_or_else(|| id.clone());
    Some(Person {
        name: text("/profile/display_name")
            .or_else(|| text("/profile/real_name"))
            .or_else(|| text("/real_name"))
            .unwrap_or_else(|| handle.clone()),
        handle,
        title: text("/profile/title"),
        email: text("/profile/email"),
        bot: u["is_bot"] == true,
        id,
    })
}

fn channel(c: &Value) -> Option<Channel> {
    let on = |k: &str| c[k] == true;
    let kind = if on("is_im") {
        "dm"
    } else if on("is_mpim") {
        "group_dm"
    } else if on("is_private") {
        "private"
    } else {
        "public"
    };
    let raw = c["name"].as_str().unwrap_or_default();
    // 여럿이 하는 DM 의 이름은 `mpdm-ada--bob--1`
    let name = match raw.strip_prefix("mpdm-") {
        Some(m) => m
            .rsplit_once('-')
            .map_or(m, |(names, _)| names)
            .split("--")
            .collect::<Vec<_>>()
            .join(", "),
        None => raw.to_string(),
    };
    Some(Channel {
        id: c["id"].as_str()?.to_string(),
        name,
        kind,
        topic: ["/topic/value", "/purpose/value"]
            .iter()
            .filter_map(|p| c.pointer(p)?.as_str())
            .find(|s| !s.trim().is_empty())
            .map(str::to_string),
        user: c["user"].as_str().map(str::to_string),
    })
}

pub(crate) fn local_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
}

fn folded(s: &str) -> String {
    s.trim().trim_start_matches(['@', '#']).to_lowercase()
}

fn unclear(what: &str, asked: &str, found: Vec<String>) -> AppError {
    if found.is_empty() {
        return AppError::not_found(format!("no Slack {what} named {asked}"));
    }
    AppError::invalid(format!(
        "more than one Slack {what} matches {asked}; use an id: {}",
        found.join(", ")
    ))
}

pub struct Slack<'a> {
    pub api: Api<'a>,
}

impl Slack<'_> {
    fn known<T>(&self, f: impl FnOnce(&mut Known) -> T) -> T {
        f(KNOWN
            .lock()
            .expect("slack names")
            .entry(self.api.account.to_string())
            .or_default())
    }

    async fn pages(
        &self,
        method: &str,
        key: &str,
        params: &[(&str, String)],
    ) -> AppResult<Vec<Value>> {
        let mut out = Vec::new();
        let mut cursor = String::new();
        for _ in 0..PAGES_MAX {
            let mut p = params.to_vec();
            p.push(("limit", PAGE.into()));
            if !cursor.is_empty() {
                p.push(("cursor", cursor));
            }
            let v = self.api.call(method, &p).await?;
            out.extend(v[key].as_array().cloned().unwrap_or_default());
            cursor = v["response_metadata"]["next_cursor"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            if cursor.is_empty() {
                break;
            }
        }
        Ok(out)
    }

    /// 워크스페이스 사람. 나간 사람은 뺀다.
    pub async fn people(&self) -> AppResult<Vec<Person>> {
        let fresh = |at: &Option<Instant>| at.is_some_and(|t| t.elapsed() < KEEP);
        if !self.known(|k| fresh(&k.all_people)) {
            let all = self.pages("users.list", "members", &[]).await?;
            self.known(|k| {
                k.people.extend(
                    all.iter()
                        .filter(|u| u["deleted"] != true)
                        .filter_map(person)
                        .map(|p| (p.id.clone(), p)),
                );
                k.all_people = Some(Instant::now());
            });
        }
        let mut out: Vec<Person> = self.known(|k| k.people.values().cloned().collect());
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    /// id → 이름. 모르는 사람은 id 가 그대로 남는다.
    pub async fn names<'i>(
        &self,
        ids: impl IntoIterator<Item = &'i str>,
    ) -> HashMap<String, String> {
        let ids: HashSet<&str> = ids.into_iter().collect();
        let missing = |k: &mut Known| -> Vec<String> {
            ids.iter()
                .filter(|i| !k.people.contains_key(**i))
                .map(|i| i.to_string())
                .collect()
        };
        let mut left = self.known(missing);
        if left.len() > ASK_ONE_BY_ONE {
            if let Err(e) = self.people().await {
                tracing::debug!(error = %e, "slack people");
            }
            left = self.known(missing);
        }
        for id in left.into_iter().take(ASK_ONE_BY_ONE) {
            match self.api.call("users.info", &[("user", id.clone())]).await {
                Ok(v) => {
                    if let Some(p) = person(&v["user"]) {
                        self.known(|k| k.people.insert(id, p));
                    }
                }
                Err(e) => tracing::debug!(error = %e, id, "slack person"),
            }
        }
        self.known(|k| {
            ids.iter()
                .filter_map(|i| Some((i.to_string(), k.people.get(*i)?.name.clone())))
                .collect()
        })
    }

    /// 내가 들어 있는 대화.
    pub async fn channels(&self) -> AppResult<Vec<Channel>> {
        let kept = self.known(|k| {
            k.channels
                .as_ref()
                .filter(|(at, _)| at.elapsed() < KEEP)
                .map(|(_, c)| c.clone())
        });
        if let Some(c) = kept {
            return Ok(c);
        }
        let params = [
            (
                "types",
                "public_channel,private_channel,mpim,im".to_string(),
            ),
            ("exclude_archived", "true".into()),
        ];
        let all = self
            .pages("users.conversations", "channels", &params)
            .await?;
        let mut out: Vec<Channel> = all.iter().filter_map(channel).collect();
        let names = self
            .names(out.iter().filter_map(|c| c.user.as_deref()))
            .await;
        for c in &mut out {
            if let Some(u) = &c.user {
                c.name = names.get(u).unwrap_or(u).clone();
            }
        }
        self.known(|k| k.channels = Some((Instant::now(), out.clone())));
        Ok(out)
    }

    pub async fn find_person(&self, asked: &str) -> AppResult<Person> {
        if let Some(id) = person_of(asked) {
            self.names([id]).await;
            return self
                .known(|k| k.people.get(id).cloned())
                .ok_or_else(|| unclear("person", asked, vec![]));
        }
        let want = folded(asked);
        let all = self.people().await?;
        let mut hits: Vec<&Person> = all
            .iter()
            .filter(|p| {
                [Some(&p.name), Some(&p.handle), p.email.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|n| folded(n) == want)
            })
            .collect();
        if hits.len() == 1 {
            return Ok(hits.remove(0).clone());
        }
        Err(unclear(
            "person",
            asked,
            hits.iter()
                .map(|p| format!("{} ({})", p.id, p.handle))
                .collect(),
        ))
    }

    /// `#이름` · 대화 id · 메시지 링크 · `@사람`(그 사람과의 1:1).
    pub async fn find_channel(&self, asked: &str) -> AppResult<Channel> {
        let mine = self.channels().await?;
        let id = place_of(asked).map(|p| p.channel);
        if let Some(id) = id {
            if let Some(c) = mine.into_iter().find(|c| c.id == id) {
                return Ok(c);
            }
            let v = self
                .api
                .call("conversations.info", &[("channel", id)])
                .await?;
            return channel(&v["channel"]).ok_or_else(|| unclear("channel", asked, vec![]));
        }
        if asked.trim().starts_with('@') || person_of(asked).is_some() {
            let p = self.find_person(asked).await?;
            return mine
                .into_iter()
                .find(|c| c.user.as_ref() == Some(&p.id))
                .ok_or_else(|| {
                    AppError::not_found(format!("no direct messages with {} yet", p.name))
                });
        }
        let want = folded(asked);
        let named = |all: Vec<Channel>| -> Vec<Channel> {
            all.into_iter()
                .filter(|c| c.user.is_none() && folded(&c.name) == want)
                .collect()
        };
        let mut hits = named(mine);
        if hits.is_empty() {
            let params = [
                ("types", "public_channel".to_string()),
                ("exclude_archived", "true".into()),
            ];
            let all = self
                .pages("conversations.list", "channels", &params)
                .await?;
            hits = named(all.iter().filter_map(channel).collect());
        }
        if hits.len() == 1 {
            return Ok(hits.remove(0));
        }
        Err(unclear(
            "channel",
            asked,
            hits.into_iter().map(|c| c.id).collect(),
        ))
    }

    /// 메시지를 읽는 줄로. `with_channel` 이면 어느 대화인지도 적는다.
    pub async fn rows(&self, messages: &[Value], with_channel: bool) -> Vec<Value> {
        let texts: Vec<String> = messages.iter().map(body).collect();
        let writers = messages.iter().filter_map(|m| m["user"].as_str());
        let others = messages
            .iter()
            .filter_map(|m| m.pointer("/channel/user")?.as_str());
        let ids = texts
            .iter()
            .flat_map(|t| mentioned(t))
            .chain(writers)
            .chain(others);
        let names = self.names(ids).await;
        let name = |id: &str| names.get(id).cloned();
        messages
            .iter()
            .zip(&texts)
            .map(|(m, text)| {
                let ts = m["ts"].as_str().unwrap_or_default();
                let from = m["user"]
                    .as_str()
                    .map(|u| name(u).unwrap_or_else(|| u.to_string()))
                    .or_else(|| m["username"].as_str().map(str::to_string))
                    .or_else(|| m.pointer("/bot_profile/name")?.as_str().map(str::to_string));
                let mut row = json!({"ts": ts, "at": ts_time(ts).map(local_time), "from": from, "text": plain(text, name)});
                if let Some(n) = m["reply_count"].as_i64().filter(|n| *n > 0) {
                    row["replies"] = json!(n);
                }
                if let Some(t) = m["thread_ts"].as_str().filter(|t| *t != ts) {
                    row["thread_ts"] = json!(t);
                }
                let files: Vec<Value> = m["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| json!({"name": f["name"], "type": f["pretty_type"], "url": f["permalink"]}))
                    .collect();
                if !files.is_empty() {
                    row["files"] = json!(files);
                }
                let reactions: Vec<String> = m["reactions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| Some(format!(":{}: {}", r["name"].as_str()?, r["count"])))
                    .collect();
                if !reactions.is_empty() {
                    row["reactions"] = json!(reactions);
                }
                if with_channel && let Some(c) = channel(&m["channel"]) {
                    let shown = c.user.as_deref().and_then(name).unwrap_or(c.name);
                    row["channel"] = json!({"id": c.id, "name": shown, "kind": c.kind});
                    row["url"] = m["permalink"].clone();
                }
                row
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_ids() {
        let p = place_of("https://acme.slack.com/archives/C0000000001/p1700000000123456?thread_ts=1699999999.000100&cid=C0000000001").unwrap();
        assert_eq!(p.channel, "C0000000001");
        assert_eq!(p.ts.as_deref(), Some("1700000000.123456"));
        assert_eq!(p.thread.as_deref(), Some("1699999999.000100"));
        assert_eq!(place_of("D0000000001").unwrap().ts, None);
        for bad in [
            "#general",
            "general",
            "https://evil.example/archives/C0000000001/p1700000000123456",
            "CAMPAIGN",
        ] {
            assert_eq!(place_of(bad), None, "{bad}");
        }
        assert_eq!(person_of("<@U0000000001>"), Some("U0000000001"));
        assert_eq!(person_of("@ada"), None);
    }

    #[test]
    fn channel_kinds_and_group_names() {
        let c = channel(&json!({"id": "C1", "name": "mpdm-ada--bob--jin-1", "is_mpim": true, "is_private": true})).unwrap();
        assert_eq!((c.kind, c.name.as_str()), ("group_dm", "ada, bob, jin"));
        let c = channel(&json!({"id": "C2", "name": "general", "topic": {"value": ""}, "purpose": {"value": "모두"}})).unwrap();
        assert_eq!((c.kind, c.topic.as_deref()), ("public", Some("모두")));
        assert_eq!(
            channel(&json!({"id": "D1", "is_im": true, "user": "U1"}))
                .unwrap()
                .kind,
            "dm"
        );
    }
}
