//! `/mcp/slack` 의 읽는 도구. 보내기는 outputs 가 낸다.

use std::sync::Arc;

use chrono::{DateTime, Duration, Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::{CtxTokens, client, names};
use tting_task_manager_base::time::since;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_mcp::{
    Http, ToolOutput, ToolRegistry, arg, boolean, enumeration, integer, limit_arg, list_limit, req,
    require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::api::{Api, SOURCE};
use crate::read::{KINDS, Slack, place_of};
use crate::text::ts_time;

/// AI CLI 설정에 적히는 서버 이름.
pub const MCP_NAME: &str = "tting-task-manager-slack";
/// 읽기만 하는 도구
pub const READ_TOOLS: [&str; 5] = [
    "list_slack_channels",
    "get_slack_messages",
    "get_slack_thread",
    "search_slack_messages",
    "search_slack_people",
];
pub const MCP_PATH: &str = "/mcp/slack";

/// Slack 을 연결했는가. 대화 세션은 연결했을 때만 이 서버를 싣는다.
pub fn connected(cfg: &Config) -> bool {
    cfg.accounts.values().any(|a| a.source == SOURCE)
}

/// 연결 이름으로 고른 계정. 하나뿐이면 이름을 비워도 된다.
pub fn account(cfg: &Config, name: Option<&str>) -> AppResult<String> {
    if let Some(n) = name {
        return Ok(names::pick(cfg, n, |_, a| a.source == SOURCE)?.0.clone());
    }
    let mut mine = cfg.accounts.iter().filter(|(_, a)| a.source == SOURCE);
    let first = mine.next().ok_or_else(|| client::not_connected(SOURCE))?;
    if mine.next().is_some() {
        // 다른 워크스페이스를 읽거나 거기로 보내지 않게 고르게 한다
        names::pick(cfg, "", |_, a| a.source == SOURCE)?;
    }
    Ok(first.0.clone())
}

fn secs(t: DateTime<Utc>) -> String {
    format!("{}.000000", t.timestamp())
}

/// `after:` 는 그 날짜를 빼고 찾는다.
fn after(t: DateTime<Utc>) -> String {
    let day = t.with_timezone(&Local).date_naive() - Duration::days(1);
    format!("after:{day}")
}

/// 도구 호출 한 번이 쓰는 연결.
struct Opened {
    http: Arc<dyn Http>,
    tokens: CtxTokens,
    account: String,
}

fn open(ctx: Arc<Ctx>, args: &Value) -> AppResult<Opened> {
    Ok(Opened {
        account: account(&ctx.config(), str_arg(args, "account"))?,
        http: tting_task_manager_accounts::http(),
        tokens: CtxTokens(ctx),
    })
}

impl Opened {
    fn slack(&self) -> Slack<'_> {
        Slack {
            api: Api {
                http: self.http.as_ref(),
                tokens: &self.tokens,
                account: &self.account,
            },
        }
    }
}

pub(crate) async fn list_channels(s: &Slack<'_>, a: &Value) -> AppResult<ToolOutput> {
    let (kind, q) = (str_arg(a, "kind"), str_arg(a, "q").map(str::to_lowercase));
    let mut all = s.channels().await?;
    all.retain(|c| {
        kind.is_none_or(|k| k == c.kind)
            && q.as_ref().is_none_or(|q| {
                let topic = c.topic.as_deref().unwrap_or_default();
                [&c.name, topic]
                    .iter()
                    .any(|t| t.to_lowercase().contains(q.as_str()))
            })
    });
    let total = all.len();
    let items: Vec<Value> = all
        .into_iter()
        .take(list_limit(a) as usize)
        .map(|c| json!({"id": c.id, "name": c.name, "kind": c.kind, "topic": c.topic}))
        .collect();
    Ok(ToolOutput::new(
        format!("{} of {total} Slack conversations", items.len()),
        json!({"items": items, "total": total}),
    ))
}

pub(crate) async fn get_messages(s: &Slack<'_>, a: &Value) -> AppResult<ToolOutput> {
    let c = s.find_channel(require_str(a, "channel")?).await?;
    let mut p = vec![
        ("channel", c.id.clone()),
        ("limit", list_limit(a).to_string()),
    ];
    if let Some(t) = since(str_arg(a, "since"))? {
        p.push(("oldest", secs(t)));
    }
    if let Some(t) = since(str_arg(a, "until"))? {
        p.push(("latest", secs(t)));
    }
    if let Some(next) = str_arg(a, "cursor") {
        p.push(("cursor", next.into()));
    }
    let v = s.api.call("conversations.history", &p).await?;
    let mut found = v["messages"].as_array().cloned().unwrap_or_default();
    found.reverse();
    let items = s.rows(&found, false).await;
    let next = v["response_metadata"]["next_cursor"]
        .as_str()
        .filter(|n| !n.is_empty());
    Ok(ToolOutput::new(
        format!("{} messages in {}", items.len(), c.name),
        json!({"channel": {"id": c.id, "name": c.name, "kind": c.kind}, "items": items, "older": next}),
    ))
}

pub(crate) async fn get_thread(s: &Slack<'_>, a: &Value) -> AppResult<ToolOutput> {
    let asked = require_str(a, "channel")?;
    let link = place_of(asked).unwrap_or_default();
    let ts = str_arg(a, "ts")
        .map(str::to_string)
        .or(link.thread)
        .or(link.ts)
        .ok_or_else(|| AppError::invalid("ts is required unless channel is a message link"))?;
    let c = s.find_channel(asked).await?;
    let p = [
        ("channel", c.id.clone()),
        ("ts", ts.clone()),
        ("limit", list_limit(a).to_string()),
    ];
    let v = s.api.call("conversations.replies", &p).await?;
    let found = v["messages"].as_array().cloned().unwrap_or_default();
    let items = s.rows(&found, false).await;
    Ok(ToolOutput::new(
        format!("{} messages in the thread", items.len()),
        json!({"channel": {"id": c.id, "name": c.name, "kind": c.kind}, "thread_ts": ts, "items": items, "more": v["has_more"] == true}),
    ))
}

pub(crate) async fn search(s: &Slack<'_>, a: &Value) -> AppResult<ToolOutput> {
    let mut q: Vec<String> = str_arg(a, "q").map(str::to_string).into_iter().collect();
    if let Some(f) = str_arg(a, "from") {
        q.push(format!("from:<@{}>", s.find_person(f).await?.id));
    }
    if let Some(c) = str_arg(a, "channel") {
        let c = s.find_channel(c).await?;
        q.push(match &c.user {
            Some(u) => format!("in:<@{u}>"),
            None => format!("in:<#{}>", c.id),
        });
    }
    if a["to_me"] == true {
        q.push("to:me".into());
    }
    let from = since(str_arg(a, "since"))?;
    q.extend(from.map(after));
    if q.is_empty() {
        return Err(AppError::invalid("give q, from, channel, to_me or since"));
    }
    let page = a["page"].as_i64().unwrap_or(1).max(1);
    let p = [
        ("query", q.join(" ")),
        ("sort", "timestamp".into()),
        ("count", list_limit(a).to_string()),
        ("page", page.to_string()),
    ];
    let v = s.api.call("search.messages", &p).await?;
    let mut found = v["messages"]["matches"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    found.retain(|m| {
        from.is_none_or(|f| ts_time(m["ts"].as_str().unwrap_or_default()).is_none_or(|t| t >= f))
    });
    let items = s.rows(&found, true).await;
    let pages = v["messages"]["paging"]["pages"].as_i64().unwrap_or(1);
    Ok(ToolOutput::new(
        format!("{} messages", items.len()),
        json!({"items": items, "page": page, "more": page < pages}),
    ))
}

pub(crate) async fn search_people(s: &Slack<'_>, a: &Value) -> AppResult<ToolOutput> {
    let q = require_str(a, "q")?.trim_start_matches('@').to_lowercase();
    let mut all = s.people().await?;
    all.retain(|p| {
        let of = [
            Some(&p.name),
            Some(&p.handle),
            p.email.as_ref(),
            p.title.as_ref(),
        ];
        p.id.to_lowercase() == q
            || of
                .into_iter()
                .flatten()
                .any(|t| t.to_lowercase().contains(&q))
    });
    all.truncate(list_limit(a) as usize);
    Ok(ToolOutput::new(
        format!("{} people", all.len()),
        json!({"items": all}),
    ))
}

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let account = || arg("account", string());
    reg.define_with(
        ctx,
        &skills,
        "list_slack_channels",
        vec![
            arg("q", string()),
            arg("kind", enumeration(&KINDS)),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move { list_channels(&open(c, &a)?.slack(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "get_slack_messages",
        vec![
            req("channel", string()),
            arg("since", string()),
            arg("until", string()),
            arg("cursor", string()),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move { get_messages(&open(c, &a)?.slack(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "get_slack_thread",
        vec![
            req("channel", string()),
            arg("ts", string()),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move { get_thread(&open(c, &a)?.slack(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "search_slack_messages",
        vec![
            arg("q", string()),
            arg("from", string()),
            arg("channel", string()),
            arg("to_me", boolean()),
            arg("since", string()),
            arg("page", integer()),
            limit_arg(),
            account(),
        ],
        |c, a, _| async move { search(&open(c, &a)?.slack(), &a).await },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "search_slack_people",
        vec![req("q", string()), limit_arg(), account()],
        |c, a, _| async move { search_people(&open(c, &a)?.slack(), &a).await },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use tting_task_manager_accounts::client::Tokens;
    use tting_task_manager_mcp::fake::FakeHttp;

    use super::*;

    /// 갱신할 때마다 새 토큰을 준다. 부른 것은 `asked` 에 남는다.
    #[derive(Default)]
    struct Keys {
        asked: Mutex<Vec<&'static str>>,
    }

    #[async_trait]
    impl Tokens for Keys {
        async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
            Ok("old".into())
        }
        async fn renew(&self, _: &str, _: &str) -> AppResult<String> {
            self.asked.lock().unwrap().push("renew");
            Ok("new".into())
        }
        async fn expire(&self, _: &str, _: &str) -> AppResult<()> {
            self.asked.lock().unwrap().push("expire");
            Ok(())
        }
    }

    fn acme() -> FakeHttp {
        FakeHttp::default()
            .route("GET", "users.conversations", json!({"ok": true, "channels": [
                {"id": "C0000000001", "name": "release"},
                {"id": "D0000000001", "is_im": true, "user": "U0000000001"},
            ]}))
            .route("GET", "conversations.list", json!({"ok": true, "channels": [{"id": "C0000000002", "name": "random"}]}))
            .route("GET", "users.list", json!({"ok": true, "members": [
                {"id": "U0000000001", "name": "ada", "profile": {"display_name": "Ada", "email": "ada@acme.test"}},
                {"id": "U0000000002", "name": "bob", "profile": {"real_name": "Bob"}},
                {"id": "U0000000003", "name": "bob2", "profile": {"real_name": "Bob"}},
                {"id": "U0000000004", "name": "gone", "deleted": true, "profile": {"real_name": "Gone"}},
            ]}))
            .route("GET", "users.info?user=U0000000001", json!({"ok": true, "user": {"id": "U0000000001", "name": "ada", "profile": {"display_name": "Ada"}}}))
            .route("GET", "users.info?user=U0000000002", json!({"ok": true, "user": {"id": "U0000000002", "name": "bob", "profile": {"real_name": "Bob"}}}))
    }

    fn slack<'a>(http: &'a FakeHttp, tokens: &'a Keys, account: &'a str) -> Slack<'a> {
        Slack {
            api: Api {
                http,
                tokens,
                account,
            },
        }
    }

    fn last_call(http: &FakeHttp, method: &str) -> String {
        let calls = http.calls.lock().unwrap();
        let found = calls.iter().rfind(|c| c.contains(method)).unwrap();
        let url = found.split(' ').nth(1).unwrap();
        let url = url::Url::parse(url).unwrap();
        let pairs = url.query_pairs().map(|(k, v)| format!("{k}={v}"));
        pairs.collect::<Vec<_>>().join("&")
    }

    #[tokio::test]
    async fn messages_read_from_old_to_new_with_names() {
        let http = acme().route("GET", "conversations.history", json!({"ok": true, "messages": [
            {"ts": "1700000060.000200", "user": "U0000000002", "text": "<@U0000000001> 나갔어요", "thread_ts": "1700000000.000100"},
            {"ts": "1700000000.000100", "user": "U0000000001", "text": "배포했나요?", "reply_count": 1, "reactions": [{"name": "eyes", "count": 2}]},
        ], "response_metadata": {"next_cursor": "more"}}));
        let keys = Keys::default();
        let s = slack(&http, &keys, "messages");
        let out = get_messages(&s, &json!({"channel": "#Release", "since": "2023-11-14"}))
            .await
            .unwrap();
        let v = out.result;
        assert_eq!(
            (&v["channel"]["id"], &v["older"]),
            (&json!("C0000000001"), &json!("more"))
        );
        let rows = v["items"].as_array().unwrap();
        let read = |i: usize, k: &str| rows[i][k].clone();
        assert_eq!(
            (read(0, "from"), read(0, "text")),
            (json!("Ada"), json!("배포했나요?"))
        );
        assert_eq!(
            (read(0, "replies"), read(0, "reactions")),
            (json!(1), json!([":eyes: 2"]))
        );
        assert_eq!(
            (read(1, "from"), read(1, "text")),
            (json!("Bob"), json!("@Ada 나갔어요"))
        );
        assert_eq!(read(1, "thread_ts"), "1700000000.000100");
        assert!(last_call(&http, "conversations.history").contains("oldest="));
    }

    #[tokio::test]
    async fn a_message_link_opens_its_thread() {
        let http = acme().route("GET", "conversations.replies", json!({"ok": true, "has_more": true, "messages": [{"ts": "1700000000.000100", "user": "U0000000001", "text": "처음"}]}));
        let keys = Keys::default();
        let s = slack(&http, &keys, "thread");
        let link = "https://acme.slack.com/archives/C0000000001/p1700000060000200?thread_ts=1700000000.000100";
        let v = get_thread(&s, &json!({"channel": link}))
            .await
            .unwrap()
            .result;
        assert_eq!(
            (&v["thread_ts"], &v["more"]),
            (&json!("1700000000.000100"), &json!(true))
        );
        assert!(last_call(&http, "conversations.replies").contains("ts=1700000000.000100"));
        let e = get_thread(&s, &json!({"channel": "#release"}))
            .await
            .err()
            .unwrap();
        assert_eq!(e.code(), "invalid");
    }

    #[tokio::test]
    async fn search_names_people_and_channels_by_id() {
        let http = acme().route("GET", "search.messages", json!({"ok": true, "messages": {"paging": {"pages": 2}, "matches": [
            {"ts": "1700000000.000100", "user": "U0000000001", "text": "새 글", "channel": {"id": "C0000000001", "name": "release"}, "permalink": "https://acme.slack.com/archives/C0000000001/p1700000000000100"},
            {"ts": "1600000000.000100", "user": "U0000000001", "text": "옛 글", "channel": {"id": "C0000000001", "name": "release"}},
        ]}}));
        let keys = Keys::default();
        let s = slack(&http, &keys, "search");
        let asked = json!({"q": "배포", "from": "@ada", "channel": "release", "to_me": true, "since": "2023-11-01"});
        let v = search(&s, &asked).await.unwrap().result;
        let q = last_call(&http, "search.messages");
        assert!(
            q.contains("query=배포 from:<@U0000000001> in:<#C0000000001> to:me after:2023-10-31"),
            "{q}"
        );
        assert_eq!(
            (v["items"].as_array().unwrap().len(), &v["more"]),
            (1, &json!(true))
        );
        assert_eq!(v["items"][0]["channel"]["name"], "release");
        assert_eq!(
            search(&s, &json!({})).await.err().unwrap().code(),
            "invalid"
        );
        // DM 은 상대로 찾는다
        search(&s, &json!({"channel": "@ada"})).await.unwrap();
        assert!(last_call(&http, "search.messages").contains("in:<@U0000000001>"));
    }

    #[tokio::test]
    async fn a_name_two_people_share_is_not_guessed() {
        let (http, keys) = (acme(), Keys::default());
        let s = slack(&http, &keys, "people");
        let e = s.find_person("@Bob").await.unwrap_err();
        assert_eq!(e.code(), "invalid");
        assert!(e.text().contains("U0000000002") && e.text().contains("U0000000003"));
        assert_eq!(s.find_person("gone").await.unwrap_err().code(), "not_found");
        assert_eq!(
            s.find_person("ada@acme.test").await.unwrap().id,
            "U0000000001"
        );
        let v = search_people(&s, &json!({"q": "bob"}))
            .await
            .unwrap()
            .result;
        assert_eq!(v["items"].as_array().unwrap().len(), 2);
        // 내가 들어 있지 않은 공개 채널도 이름으로 찾는다
        assert_eq!(s.find_channel("#random").await.unwrap().id, "C0000000002");
        let v = list_channels(&s, &json!({"kind": "dm"}))
            .await
            .unwrap()
            .result;
        assert_eq!(
            (v["items"][0]["name"].as_str(), v["total"].as_i64()),
            (Some("Ada"), Some(1))
        );
    }

    #[tokio::test]
    async fn refusals_say_what_to_do() {
        let ask = |answer: Value| async move {
            let http = FakeHttp::default().route("GET", "auth.test", answer);
            let keys = Keys::default();
            let e = slack(&http, &keys, "refused")
                .api
                .call("auth.test", &[])
                .await
                .unwrap_err();
            let asked = keys.asked.lock().unwrap().clone();
            (e.key().unwrap_or_default().to_string(), asked)
        };
        let error = |code: &str| json!({"ok": false, "error": code});
        let (key, asked) = ask(error("token_expired")).await;
        assert_eq!(
            (key.as_str(), asked),
            ("server.error.account_needs_reauth", vec!["renew", "expire"])
        );
        assert_eq!(
            ask(error("missing_scope")).await.0,
            "server.error.slack_scope"
        );
        let busy = json!({"__status": 429, "__headers": {"Retry-After": "60"}, "__body": ""});
        assert_eq!(ask(busy).await.0, "server.error.slack_busy");
    }
}
