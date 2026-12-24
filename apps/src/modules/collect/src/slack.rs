//! Slack: 나를 부른 글 + 명부 사람 글 + 소식 채널 + 감시 스레드. 1:1·그룹 DM 은 저장 전에 버린다.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use regex::Regex;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip;
use tting_task_manager_slack::{Api, ts_time};
use tting_task_manager_store::items::{self, Item, NewItem};
use tting_task_manager_store::ops;
use tting_task_manager_store::people;

use crate::Collector;
use crate::common::{OLD_SENDERS_PER_RUN, mention_person, record_link_refs, save, seen_person};
use crate::env::{Account, CollectEnv, Report};

static USER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<@([UW][A-Z0-9]+)(?:\|[^>]*)?>").expect("re"));
static GROUP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<!subteam\^([A-Z0-9]+)(?:\|[^>]*)?>").expect("re"));

pub struct Slack;

/// DM(1:1 · 그룹) 인가. 채널 id `D…`, `is_im` · `is_mpim`, `mpdm-` 이름.
pub fn is_dm(channel_id: &str, ch: Option<&Value>) -> bool {
    if channel_id.starts_with('D') {
        return true;
    }
    let Some(c) = ch else { return false };
    c.get("is_im").and_then(Value::as_bool) == Some(true)
        || c.get("is_mpim").and_then(Value::as_bool) == Some(true)
        || c.get("name")
            .and_then(Value::as_str)
            .is_some_and(|n| n.starts_with("mpdm-"))
}

fn first_line(text: &str, max: usize) -> String {
    let l = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    clip(l, max)
}

/// 저장 단위로 정리한 글 하나.
struct Msg<'a> {
    channel_id: &'a str,
    channel_name: Option<&'a str>,
    v: &'a Value,
}

#[async_trait]
impl Collector for Slack {
    fn source(&self) -> &'static str {
        "slack"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        // 연결하지 않은 계정은 읽을 것이 없어도 건너뛴다고 남긴다
        env.tokens.access_token(&acc.name, None).await?;
        let api = Api {
            http: env.http.as_ref(),
            tokens: env.tokens.as_ref(),
            account: &acc.name,
        };
        let me_slack = env.config.me().and_then(|p| p.slack.clone());
        let ctx = Run {
            env,
            acc,
            api: &api,
            me_slack: me_slack.as_deref(),
            unnamed: Mutex::default(),
        };

        // 1) 나를 부른 글
        if let Some(me) = me_slack.as_deref() {
            ctx.found("mentions", me, &format!("<@{me}>"), rep).await?;
        }
        // 2) 명부 사람 글
        for p in &env.config.people {
            if let Some(uid) = p.slack.as_deref() {
                ctx.found("person", uid, &format!("from:<@{uid}>"), rep)
                    .await?;
            }
        }

        // 3) 소식 채널
        for ch in &acc.channels {
            let cid = ch.trim_start_matches('#');
            let sub =
                ops::ensure_subscription(&env.store, &acc.name, "slack", "channel", cid, None)
                    .await?;
            let info = api
                .call("conversations.info", &[("channel", cid.to_string())])
                .await
                .ok();
            let chv = info.as_ref().and_then(|i| i.get("channel"));
            if is_dm(cid, chv) {
                rep.bump("dropped_dm");
                continue;
            }
            let name = chv
                .and_then(|c| c.get("name"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let cursor = ops::get_cursor(&env.store, &sub.id).await?;
            let oldest = cursor
                .clone()
                .or_else(|| {
                    acc.collect_from
                        .map(|t| format!("{}.000000", t.timestamp()))
                })
                .unwrap_or_else(|| "0".into());
            let v = api
                .call(
                    "conversations.history",
                    &[
                        ("channel", cid.to_string()),
                        ("oldest", oldest),
                        ("limit", "200".into()),
                    ],
                )
                .await?;
            let mut msgs = v
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            msgs.sort_by(ts_cmp);
            let mut last = cursor.clone();
            for m in &msgs {
                let ts = m.get("ts").and_then(Value::as_str).unwrap_or("");
                ctx.save_msg(
                    &Msg {
                        channel_id: cid,
                        channel_name: name.as_deref(),
                        v: m,
                    },
                    rep,
                )
                .await?;
                last = Some(ts.to_string());
            }
            ops::set_sync(&env.store, &sub.id, last.as_deref(), "ok", None).await?;
        }

        // 4) 감시 스레드 (기한 안)
        for w in ops::watched_threads(&env.store, true, 100).await? {
            if w.account.as_deref().is_some_and(|a| a != acc.name) || is_dm(&w.channel_id, None) {
                continue;
            }
            let v = api
                .call(
                    "conversations.replies",
                    &[
                        ("channel", w.channel_id.clone()),
                        ("ts", w.thread_ts.clone()),
                        ("limit", "200".into()),
                    ],
                )
                .await?;
            for m in v
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                ctx.save_msg(
                    &Msg {
                        channel_id: &w.channel_id,
                        channel_name: None,
                        v: &m,
                    },
                    rep,
                )
                .await?;
            }
            ops::touch_thread(&env.store, &w.channel_id, &w.thread_ts).await?;
            rep.bump("threads_checked");
        }

        // 5) 내가 🤖(:robot_face:) 를 단 글 → 맡기기(handoff) 활동. 실패해도 수집은 계속한다.
        if let Some(me) = me_slack.as_deref()
            && let Err(e) = ctx.handoffs(me, rep).await
        {
            tracing::warn!(error = %e, "slack robot reactions read failed");
            rep.bump("handoff_errors");
        }
        if let Err(e) = ctx.link_old_senders(rep).await {
            tracing::debug!(error = %e, "linking senders of old slack messages skipped");
        }
        Ok(())
    }
}

/// 맡기기 반응 이름.
pub const HANDOFF_REACTION: &str = "robot_face";

/// 이 글에 `me` 가 🤖 를 달았는가.
pub fn reacted_by(m: &Value, me: &str) -> bool {
    m.get("reactions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|r| {
            r.get("name").and_then(Value::as_str) == Some(HANDOFF_REACTION)
                && r.get("users")
                    .and_then(Value::as_array)
                    .is_some_and(|u| u.iter().any(|x| x.as_str() == Some(me)))
        })
}

fn ts_le(a: &str, b: &str) -> bool {
    a.parse::<f64>().unwrap_or(0.0) <= b.parse::<f64>().unwrap_or(0.0)
}

fn ts_cmp(a: &Value, b: &Value) -> std::cmp::Ordering {
    let f = |v: &Value| {
        v.get("ts")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    f(a).total_cmp(&f(b))
}

struct Run<'a> {
    env: &'a CollectEnv,
    acc: &'a Account,
    api: &'a Api<'a>,
    me_slack: Option<&'a str>,
    unnamed: Mutex<HashSet<String>>,
}

impl Run<'_> {
    /// 글쓴이. 명부에 없으면 프로필에서 이름을 얻어 사람 노드를 둔다(봇은 빼고). 이름을 못 얻은 계정은 이번 회차에 다시 묻지 않는다.
    async fn sender(&self, user: &str, msg: &Value) -> AppResult<Option<String>> {
        let store = &self.env.store;
        if let Some(p) = seen_person(store, self.acc, "slack", user, None, None, None).await? {
            return Ok(Some(p));
        }
        if self.unnamed.lock().expect("unnamed lock").contains(user) {
            return Ok(None);
        }
        let profile = match msg.get("user_profile").filter(|p| p.is_object()) {
            Some(p) => json!({"profile": p, "name": p.get("name"), "is_bot": p.get("is_bot")}),
            None => match self.profile(user).await {
                Ok(v) => v,
                Err(e) => {
                    tracing::debug!(error = %e, "slack sender profile");
                    Value::Null
                }
            },
        };
        self.named(user, &profile).await
    }

    async fn profile(&self, user: &str) -> AppResult<Value> {
        let v = self
            .api
            .call("users.info", &[("user", user.to_string())])
            .await?;
        Ok(v["user"].clone())
    }

    /// 프로필의 이름으로 사람 노드를 둔다. 봇이거나 이름이 없으면 두지 않는다.
    async fn named(&self, user: &str, profile: &Value) -> AppResult<Option<String>> {
        let text = |p: &str| {
            profile
                .pointer(p)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        };
        let name = text("/profile/display_name")
            .or_else(|| text("/profile/real_name"))
            .or_else(|| text("/real_name"));
        let (handle, email) = (text("/name"), text("/profile/email"));
        let person = if profile["is_bot"] == true {
            None
        } else {
            seen_person(
                &self.env.store,
                self.acc,
                "slack",
                user,
                handle,
                name,
                email,
            )
            .await?
        };
        if person.is_none() {
            self.unnamed
                .lock()
                .expect("unnamed lock")
                .insert(user.to_string());
        }
        Ok(person)
    }

    /// 예전에 모은 글 가운데 글쓴이가 이어지지 않은 것을 잇는다 (그때는 명부 사람만 이었다).
    /// 프로필을 못 읽으면 멈추고 다음 회차에 이어서 한다.
    async fn link_old_senders(&self, rep: &mut Report) -> AppResult<()> {
        let store = &self.env.store;
        for it in
            people::without_sender(store, "message", Some("slack"), OLD_SENDERS_PER_RUN).await?
        {
            let person = match it.meta["user"].as_str() {
                Some(u) => {
                    match seen_person(store, self.acc, "slack", u, None, None, None).await? {
                        Some(p) => Some(p),
                        None if self.unnamed.lock().expect("unnamed lock").contains(u) => None,
                        None => self.named(u, &self.profile(u).await?).await?,
                    }
                }
                None => None,
            };
            people::set_sender(store, &it.id, person.as_deref()).await?;
            if person.is_some() {
                rep.bump("old_senders");
            }
        }
        Ok(())
    }

    /// 지난번 뒤에 찾은 글을 쌓는다.
    async fn found(&self, kind: &str, scope: &str, q: &str, rep: &mut Report) -> AppResult<()> {
        let store = &self.env.store;
        let sub =
            ops::ensure_subscription(store, &self.acc.name, "slack", kind, scope, None).await?;
        let cursor = ops::get_cursor(store, &sub.id).await?;
        let after = cursor
            .as_deref()
            .and_then(ts_time)
            .or(self.acc.collect_from);
        // `after:` 는 그 날짜를 빼고 찾는다
        let q = match after {
            Some(t) => format!("{q} after:{}", (t - Duration::days(1)).format("%Y-%m-%d")),
            None => q.to_string(),
        };
        let v = self
            .api
            .call(
                "search.messages",
                &[
                    ("query", q),
                    ("sort", "timestamp".into()),
                    ("sort_dir", "asc".into()),
                    ("count", "100".into()),
                ],
            )
            .await?;
        let mut last = cursor.clone();
        for m in v
            .pointer("/messages/matches")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let ch = m.get("channel");
            let cid = ch
                .and_then(|c| c.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let ts = m.get("ts").and_then(Value::as_str).unwrap_or("");
            if cursor.as_deref().is_some_and(|c| ts_le(ts, c)) {
                continue;
            }
            if is_dm(cid, ch) {
                rep.bump("dropped_dm");
                continue;
            }
            let name = ch.and_then(|c| c.get("name")).and_then(Value::as_str);
            self.save_msg(
                &Msg {
                    channel_id: cid,
                    channel_name: name,
                    v: m,
                },
                rep,
            )
            .await?;
            last = Some(ts.to_string());
        }
        ops::set_sync(store, &sub.id, last.as_deref(), "ok", None).await
    }

    /// `reactions.list(user=me)` 에서 🤖 단 글을 찾아 `handoff` 활동으로 남긴다.
    /// 처음 읽을 때 이미 달려 있던 반응은 `baseline` (Run 을 띄우지 않는다). DM 은 버린다.
    async fn handoffs(&self, me: &str, rep: &mut Report) -> AppResult<()> {
        let store = &self.env.store;
        let sub =
            ops::ensure_subscription(store, &self.acc.name, "slack", "reactions", me, None).await?;
        let baseline = ops::get_cursor(store, &sub.id).await?.is_none();
        let v = self
            .api
            .call(
                "reactions.list",
                &[
                    ("user", me.to_string()),
                    ("full", "true".into()),
                    ("count", "100".into()),
                ],
            )
            .await?;
        let me_pid = items::person_for(store, "slack", me).await?;
        for it in v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if it.get("type").and_then(Value::as_str) != Some("message") {
                continue;
            }
            let cid = it.get("channel").and_then(Value::as_str).unwrap_or("");
            let Some(m) = it.get("message") else { continue };
            if cid.is_empty() || !reacted_by(m, me) {
                continue;
            }
            if is_dm(cid, None) {
                rep.bump("dropped_dm");
                continue;
            }
            let ts = m.get("ts").and_then(Value::as_str).unwrap_or("");
            if ts.is_empty() {
                continue;
            }
            let saved = self
                .save_msg(
                    &Msg {
                        channel_id: cid,
                        channel_name: None,
                        v: m,
                    },
                    rep,
                )
                .await?;
            let text = m.get("text").and_then(Value::as_str).unwrap_or("");
            let user = m.get("user").and_then(Value::as_str);
            let author = match user {
                Some(u) => match items::person_for(store, "slack", u).await? {
                    Some(pid) => items::get_item(store, &pid)
                        .await
                        .ok()
                        .and_then(|p| p.title),
                    None => None,
                }
                .or_else(|| Some(u.to_string())),
                None => None,
            };
            let url = m
                .get("permalink")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!("https://slack.com/archives/{cid}/p{}", ts.replace('.', ""))
                });
            let ev = tting_task_manager_store::items::NewActivity {
                source: "slack".into(),
                source_event_id: format!("handoff:{cid}:{ts}"),
                verb: "handoff".into(),
                actor_id: me_pid.clone(),
                object_id: saved.map(|i| i.id),
                occurred_at: Utc::now(),
                payload: Some(
                    json!({"channel": cid, "ts": ts, "url": url, "text": text, "author": author, "baseline": baseline}),
                ),
                ..Default::default()
            };
            if items::insert_activity(store, ev, None).await? {
                rep.bump(if baseline {
                    "handoffs_baseline"
                } else {
                    "handoffs"
                });
            }
        }
        ops::set_sync(store, &sub.id, Some("seen"), "ok", None).await?;
        Ok(())
    }

    async fn save_msg(&self, m: &Msg<'_>, rep: &mut Report) -> AppResult<Option<Item>> {
        let store = &self.env.store;
        let v = m.v;
        let ts = v.get("ts").and_then(Value::as_str).unwrap_or_default();
        let Some(at) = ts_time(ts) else {
            return Ok(None);
        };
        if !self.acc.allows(at) {
            rep.bump("before_collect_from");
            return Ok(None);
        }
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        let user = v.get("user").and_then(Value::as_str);
        let thread_ts = v
            .get("thread_ts")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                v.get("permalink")
                    .and_then(Value::as_str)
                    .and_then(|p| p.split("thread_ts=").nth(1))
                    .map(|s| s.split('&').next().unwrap_or(s).to_string())
            })
            .unwrap_or_else(|| ts.to_string());
        let url = v
            .get("permalink")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "https://slack.com/archives/{}/p{}",
                    m.channel_id,
                    ts.replace('.', "")
                )
            });
        let actor = match user {
            Some(u) => self.sender(u, v).await?,
            None => None,
        };
        let thread_key = format!("slack:{}:{thread_ts}", m.channel_id);
        let item = save(
            store,
            self.acc,
            rep,
            NewItem {
                kind: "message".into(),
                title: Some(first_line(text, 80)),
                body: Some(text.to_string()),
                source: "slack".into(),
                source_id: format!("{}:{ts}", m.channel_id),
                account: Some(self.acc.name.clone()),
                url: Some(url),
                meta: json!({"channel_id": m.channel_id, "channel_name": m.channel_name, "ts": ts, "thread_ts": thread_ts, "thread_key": thread_key, "user": user, "reply_count": v.get("reply_count")}),
                created_at: Some(at),
                ..Default::default()
            },
            actor.as_deref(),
            "post",
            at,
        )
        .await?;
        // 답글 → 부모 글
        if thread_ts != ts
            && let Some(parent) =
                items::find_by_source(store, "slack", &format!("{}:{thread_ts}", m.channel_id))
                    .await?
        {
            items::add_link(store, &item.id, &parent.id, "part_of", "collect", None).await?;
        }
        // 멘션 (그룹 멘션은 구성원 전개)
        let mut mentioned: Vec<String> = USER_RE
            .captures_iter(text)
            .map(|c| c[1].to_string())
            .collect();
        for g in GROUP_RE.captures_iter(text) {
            match self
                .api
                .call("usergroups.users.list", &[("usergroup", g[1].to_string())])
                .await
            {
                Ok(r) => mentioned.extend(
                    r.get("users")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|u| u.as_str().map(str::to_string)),
                ),
                Err(e) => tracing::debug!(error = %e, "usergroup expansion failed"),
            }
            rep.bump("group_mentions");
        }
        mentioned.sort();
        mentioned.dedup();
        let mut addressed_me = false;
        for u in &mentioned {
            if let Some(pid) = items::person_for(store, "slack", u).await? {
                mention_person(store, &item, &pid, None).await?;
            }
            addressed_me |= Some(u.as_str()) == self.me_slack;
        }
        let by_me = user.is_some() && user == self.me_slack;
        if addressed_me || by_me {
            let days = self
                .acc
                .extra_str("watch_days")
                .and_then(|d| d.parse().ok())
                .unwrap_or(3);
            let me_pid = match self.me_slack {
                Some(u) => items::person_for(store, "slack", u).await?,
                None => None,
            };
            ops::watch_thread(
                store,
                m.channel_id,
                &thread_ts,
                Some(&self.acc.name),
                me_pid.as_deref(),
                at + Duration::days(days),
            )
            .await?;
        }
        record_link_refs(store, &item, text, rep).await?;
        Ok(Some(item))
    }
}
