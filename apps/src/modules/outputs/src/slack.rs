//! Slack 으로 보낼 글. 쌓기 · 확인 · 보낸 결과는 [`crate::message`] 를 따른다. 내 이름으로 나간다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_accounts::{self as accounts, CtxTokens};
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::{
    Http, ToolOutput, ToolRegistry, arg, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_slack::{Api, SOURCE, Slack, person_of, place_of, plain};

use crate::message::{self, Draft, Service};
use crate::{get, send};

pub(crate) const KIND: &str = "slack_send";
pub(crate) static SERVICE: Service = Service {
    target: SOURCE,
    kind: KIND,
    write_off: "server.error.slack_write_off",
    waiting: "server.notice.slack_waiting",
    not_sent: "server.notice.slack_not_sent",
    uncertain: "server.notice.slack_uncertain",
    // https://docs.slack.dev/reference/methods/chat.postMessage 의 권장 길이
    text_max: 4_000,
};

#[derive(Debug, Default)]
pub struct Message<'a> {
    pub account: Option<&'a str>,
    /// `#대화` · `@사람` · id · 메시지 링크(그 글의 답글로)
    pub to: &'a str,
    pub text: &'a str,
    pub thread_ts: Option<&'a str>,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
}

pub async fn queue(ctx: &Arc<Ctx>, http: &dyn Http, m: Message<'_>) -> AppResult<(String, String)> {
    let account = tting_task_manager_slack::account(&ctx.config(), m.account)?;
    message::can_send(ctx, &SERVICE, &account)?;
    let tokens = CtxTokens(ctx.clone());
    let slack = Slack {
        api: Api {
            http,
            tokens: &tokens,
            account: &account,
        },
    };
    let (channel, room) = if m.to.trim().starts_with('@') || person_of(m.to).is_some() {
        let p = slack.find_person(m.to).await?;
        (p.id, format!("@{}", p.name))
    } else {
        let c = slack.find_channel(m.to).await?;
        let mark = match c.kind {
            "dm" => "@",
            "group_dm" => "",
            _ => "#",
        };
        (c.id, format!("{mark}{}", c.name))
    };
    let link = place_of(m.to).unwrap_or_default();
    let thread = m.thread_ts.map(str::to_string).or(link.thread).or(link.ts);
    let text = m.text.trim();
    let names = slack.names(tting_task_manager_slack::mentioned(text)).await;
    let shown = plain(text, |id| names.get(id).cloned());
    let d = Draft {
        account: &account,
        payload: json!({"room": room, "text": text, "shown": shown, "channel": channel, "thread_ts": thread}),
        task_id: m.task_id,
        run_id: m.run_id,
    };
    Ok((message::hold(ctx, &SERVICE, d).await?, room))
}

pub async fn release(ctx: &Arc<Ctx>, id: &str, plugin: bool) -> AppResult<()> {
    message::by_the_user(plugin)?;
    let row = get(ctx.app_sqlite()?, id).await?;
    let account = row.account.clone().unwrap_or_default();
    message::can_send(ctx, &SERVICE, &account)?;
    let token = accounts::access_token(ctx, &account, None).await?;
    let p: Value = row.payload.clone();
    let send = async move { send::slack_message(&token, &p).await };
    message::start(ctx, &SERVICE, row, send).await
}

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        ctx,
        &skills,
        "send_slack_message",
        vec![
            req("channel", string()),
            req("text", string()),
            arg("thread_ts", string()),
            arg("task", string()),
            arg("account", string()),
        ],
        |c, a, tc| async move {
            let m = Message {
                account: str_arg(&a, "account"),
                to: require_str(&a, "channel")?,
                text: require_str(&a, "text")?,
                thread_ts: str_arg(&a, "thread_ts"),
                task_id: str_arg(&a, "task")
                    .map(tting_task_manager_base::refs::parse_ref)
                    .transpose()?,
                run_id: tc.headers.get("x-tting-task-manager-run").cloned(),
            };
            let (id, room) = queue(&c, accounts::http().as_ref(), m).await?;
            Ok(ToolOutput::new(
                format!("waiting for the user to confirm in tting-task-manager → Today: message to {room}"),
                json!({"id": id, "to": room, "state": "held"}),
            ))
        },
    )
}
