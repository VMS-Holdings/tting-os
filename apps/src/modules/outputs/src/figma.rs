//! Figma 에 달 댓글. 쌓기 · 확인 · 올린 결과는 [`crate::message`] 를 따른다. 내 이름으로 달린다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_accounts::{self as accounts, CtxTokens};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_figma::{Api, SOURCE, comments, place};
use tting_task_manager_mcp::{
    Http, ToolOutput, ToolRegistry, arg, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::message::{self, Draft, Service};
use crate::{get, send};

pub(crate) const KIND: &str = "figma_comment";
pub(crate) static SERVICE: Service = Service {
    target: SOURCE,
    kind: KIND,
    write_off: "server.error.figma_write_off",
    waiting: "server.notice.figma_waiting",
    not_sent: "server.notice.figma_not_sent",
    uncertain: "server.notice.figma_uncertain",
    text_max: 4_000,
};

#[derive(Debug, Default)]
pub struct Note<'a> {
    pub account: Option<&'a str>,
    /// 파일 · 노드 · 댓글 링크, 또는 파일 키
    pub file: &'a str,
    pub text: &'a str,
    pub node: Option<&'a str>,
    /// 답할 댓글의 id
    pub reply_to: Option<&'a str>,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
}

pub async fn queue(ctx: &Arc<Ctx>, http: &dyn Http, n: Note<'_>) -> AppResult<(String, String)> {
    let account = tting_task_manager_figma::account(&ctx.config(), n.account)?;
    message::can_send(ctx, &SERVICE, &account)?;
    let tokens = CtxTokens(ctx.clone());
    let api = Api {
        http,
        tokens: &tokens,
        account: &account,
    };
    let to = place(n.file)?;
    let name = api.meta(&to.file).await?["name"]
        .as_str()
        .map(str::to_string);
    let name = name.unwrap_or_else(|| to.file.clone());
    let reply = n.reply_to.map(str::to_string).or(to.comment);
    let (room, node, root) = if let Some(id) = reply {
        let all = comments(&api, &to.file).await?;
        let hit = all
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| AppError::not_found(format!("no comment {id} in this Figma file")))?;
        // 답글에는 답글을 달 수 없어 첫 댓글에 단다
        let root = hit.parent.clone().unwrap_or(id);
        (format!("{name} · @{}", hit.by), None, Some(root))
    } else if let Some(node) = n.node.map(tting_task_manager_figma::node_id).or(to.node) {
        let layer = api.node_name(&to.file, &node).await?;
        (format!("{name} · {layer}"), Some(node), None)
    } else {
        (name, None, None)
    };
    let d = Draft {
        account: &account,
        payload: json!({"room": room, "text": n.text.trim(), "file": to.file, "node": node, "comment_id": root}),
        task_id: n.task_id,
        run_id: n.run_id,
    };
    Ok((message::hold(ctx, &SERVICE, d).await?, room))
}

pub async fn release(ctx: &Arc<Ctx>, id: &str, plugin: bool) -> AppResult<()> {
    message::by_the_user(plugin)?;
    let row = get(ctx.app_sqlite()?, id).await?;
    let account = row.account.clone().unwrap_or_default();
    message::can_send(ctx, &SERVICE, &account)?;
    let token = accounts::access_token(ctx, &account, None).await?;
    let (p, tokens) = (row.payload.clone(), CtxTokens(ctx.clone()));
    let send = async move {
        let went = send::figma_comment(&token, &p).await?;
        match went {
            Some(went) => Ok(went),
            None => {
                tokens.expire(&account, &token).await?;
                Err(accounts::client::needs_reauth(&account))
            }
        }
    };
    message::start(ctx, &SERVICE, row, send).await
}

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        ctx,
        &skills,
        "send_figma_comment",
        vec![
            req("file", string()),
            req("text", string()),
            arg("node", string()),
            arg("reply_to", string()),
            arg("task", string()),
            arg("account", string()),
        ],
        |c, a, tc| async move {
            let n = Note {
                account: str_arg(&a, "account"),
                file: require_str(&a, "file")?,
                text: require_str(&a, "text")?,
                node: str_arg(&a, "node"),
                reply_to: str_arg(&a, "reply_to"),
                task_id: str_arg(&a, "task")
                    .map(tting_task_manager_base::refs::parse_ref)
                    .transpose()?,
                run_id: tc.headers.get("x-tting-task-manager-run").cloned(),
            };
            let (id, room) = queue(&c, accounts::http().as_ref(), n).await?;
            Ok(ToolOutput::new(
                format!("waiting for the user to confirm in tting-task-manager → Today: comment on {room}"),
                json!({"id": id, "to": room, "state": "held"}),
            ))
        },
    )
}
