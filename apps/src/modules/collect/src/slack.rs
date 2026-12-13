//! Slack: 명부 사람 글 + 소식 채널 + 감시 스레드. 1:1·그룹 DM 은 저장 전에 버린다.

use std::sync::LazyLock;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde_json::{Value, json};
use tting_os_base::text::clip;
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::{self, Item, NewItem};
use tting_os_store::ops;

use crate::Collector;
use crate::common::{mention_person, record_link_refs, save};
use crate::env::{Account, CollectEnv, Report};
use crate::oauth::{RefreshStyle, access_token};

const API: &str = "https://slack.com/api/";
pub const TOKEN_URL: &str = "https://slack.com/api/oauth.v2.access";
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

pub fn ts_time(ts: &str) -> Option<DateTime<Utc>> {
    let secs: f64 = ts.parse().ok()?;
    DateTime::from_timestamp_millis((secs * 1000.0) as i64)
}

fn first_line(text: &str, max: usize) -> String {
    let l = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    clip(l, max)
}

struct Api<'a> {
    env: &'a CollectEnv,
    token: String,
}

impl Api<'_> {
    async fn call(&self, method: &str, params: &[(&str, String)]) -> AppResult<Value> {
        let qs: Vec<String> = params
            .iter()
            .map(|(k, v)| format!("{k}={}", urlenc(v)))
            .collect();
        let url = format!("{API}{method}?{}", qs.join("&"));
        let v = self
            .env
            .http
            .request(
                "GET",
                &url,
                &[("Authorization".into(), format!("Bearer {}", self.token))],
                None,
            )
            .await?;
        if v.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = v.get("error").and_then(Value::as_str).unwrap_or("unknown");
            return Err(
                if matches!(
                    err,
                    "invalid_auth" | "not_authed" | "token_revoked" | "missing_scope"
                ) {
                    AppError::forbidden(format!("slack {method}: {err}"))
                } else {
                    AppError::unavailable(format!("slack {method}: {err}"))
                },
            );
        }
        Ok(v)
    }
}

pub fn urlenc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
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
        // 그냥 토큰 문자열, 또는 계정 연결(내 Slack 앱)이 둔 JSON. 토큰 회전을 켠 앱이면 여기서 갱신한다.
        let token = access_token(env, &acc.name, TOKEN_URL, RefreshStyle::Form).await?;
        let api = Api { env, token };
        let me_slack = env.config.me().and_then(|p| p.slack.clone());
        let ctx = Run {
            env,
            acc,
            api: &api,
            me_slack: me_slack.as_deref(),
        };

        // 1) 명부 사람 글
        for p in env.config.people.iter().filter(|p| p.slack.is_some()) {
            let uid = p.slack.clone().unwrap_or_default();
            let sub = ops::ensure_subscription(&env.pool, &acc.name, "slack", "person", &uid, None)
                .await?;
            let cursor = ops::get_cursor(&env.pool, &sub.id).await?;
            let after = cursor
                .as_deref()
                .and_then(ts_time)
                .or(acc.collect_from)
                .map(|t| (t - Duration::days(1)).format("%Y-%m-%d").to_string());
            let mut q = format!("from:<@{uid}>");
            if let Some(a) = after {
                q.push_str(&format!(" after:{a}"));
            }
            let v = api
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
                .cloned()
                .unwrap_or_default()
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
                ctx.save_msg(
                    &Msg {
                        channel_id: cid,
                        channel_name: name,
                        v: &m,
                    },
                    rep,
                )
                .await?;
                last = Some(ts.to_string());
            }
            ops::set_sync(&env.pool, &sub.id, last.as_deref(), "ok", None).await?;
        }

        // 2) 소식 채널
        for ch in &acc.channels {
            let cid = ch.trim_start_matches('#');
            let sub = ops::ensure_subscription(&env.pool, &acc.name, "slack", "channel", cid, None)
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
            let cursor = ops::get_cursor(&env.pool, &sub.id).await?;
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
            ops::set_sync(&env.pool, &sub.id, last.as_deref(), "ok", None).await?;
        }

        // 3) 감시 스레드 (기한 안)
        for w in ops::watched_threads(&env.pool, true, 100).await? {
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
            ops::touch_thread(&env.pool, &w.channel_id, &w.thread_ts).await?;
            rep.bump("threads_checked");
        }

        // 4) 내가 🤖(:robot_face:) 를 단 글 → 맡기기(handoff) 활동. 실패해도 수집은 계속한다.
        if let Some(me) = me_slack.as_deref()
            && let Err(e) = ctx.handoffs(me, rep).await
        {
            tracing::warn!(error = %e, "slack 🤖 반응 읽기 실패");
            rep.bump("handoff_errors");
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
}

impl Run<'_> {
    /// `reactions.list(user=me)` 에서 🤖 단 글을 찾아 `handoff` 활동으로 남긴다.
    /// 처음 읽을 때 이미 달려 있던 반응은 `baseline` (Run 을 띄우지 않는다). DM 은 버린다.
    async fn handoffs(&self, me: &str, rep: &mut Report) -> AppResult<()> {
        let pool = &self.env.pool;
        let sub =
            ops::ensure_subscription(pool, &self.acc.name, "slack", "reactions", me, None).await?;
        let baseline = ops::get_cursor(pool, &sub.id).await?.is_none();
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
        let me_pid = items::person_for(pool, "slack", me).await?;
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
                Some(u) => match items::person_for(pool, "slack", u).await? {
                    Some(pid) => items::get_item(pool, &pid).await.ok().and_then(|p| p.title),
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
            let ev = tting_os_store::items::NewActivity {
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
            if items::insert_activity(pool, ev, None).await? {
                rep.bump(if baseline {
                    "handoffs_baseline"
                } else {
                    "handoffs"
                });
            }
        }
        ops::set_sync(pool, &sub.id, Some("seen"), "ok", None).await?;
        Ok(())
    }

    async fn save_msg(&self, m: &Msg<'_>, rep: &mut Report) -> AppResult<Option<Item>> {
        let pool = &self.env.pool;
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
            Some(u) => items::person_for(pool, "slack", u).await?,
            None => None,
        };
        let thread_key = format!("slack:{}:{thread_ts}", m.channel_id);
        let item = save(
            pool,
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
                items::find_by_source(pool, "slack", &format!("{}:{thread_ts}", m.channel_id))
                    .await?
        {
            items::add_link(pool, &item.id, &parent.id, "part_of", "collect", None).await?;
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
                Err(e) => tracing::debug!(error = %e, "usergroup 전개 실패"),
            }
            rep.bump("group_mentions");
        }
        mentioned.sort();
        mentioned.dedup();
        let mut addressed_me = false;
        for u in &mentioned {
            if let Some(pid) = items::person_for(pool, "slack", u).await? {
                mention_person(pool, &item, &pid, None).await?;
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
                Some(u) => items::person_for(pool, "slack", u).await?,
                None => None,
            };
            ops::watch_thread(
                pool,
                m.channel_id,
                &thread_ts,
                Some(&self.acc.name),
                me_pid.as_deref(),
                at + Duration::days(days),
            )
            .await?;
        }
        record_link_refs(pool, &item, text, rep).await?;
        Ok(Some(item))
    }
}
