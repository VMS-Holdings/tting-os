//! 메일 한 통을 실제로 내보낸다: SMTP · Gmail(공식 MCP) · Microsoft Graph.
//! 답을 못 받았을 때 나갔는지 그 자리에서 확인하고, 확인할 수 없으면 [`SendError::Unknown`] 으로 남긴다.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tting_task_manager_accounts::providers::GRAPH_URL;
use tting_task_manager_accounts::{client, store};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::{Json, Store, exec, rusqlite::params};
use tting_task_manager_mail::Server;
use tting_task_manager_mail::compose::Outgoing;
use tting_task_manager_mail::smtp::{SendError, Smtp};
use tting_task_manager_mcp::{Body, Http, Session};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::SecretString;

use crate::mail::too_big;

/// 보낸 편지함에 나타날 때까지 기다리는 시간.
const SENT_WAIT: Duration = Duration::from_secs(3);
/// Graph 요청 하나의 상한(4MB).
const GRAPH_MAX: usize = 4 * 1024 * 1024;
const DRAFT_ID: &str = "draft_id";
const DRAFT_SENDING: &str = "draft_sending";

pub enum Route {
    Smtp {
        server: Server,
        user: String,
        password: SecretString,
    },
    Gmail {
        url: String,
        token: String,
    },
    Graph {
        token: String,
    },
}

/// 이 계정으로 보내는 길과 비밀.
pub(crate) async fn route(ctx: &Ctx, account: &str) -> AppResult<Route> {
    let cfg = ctx.config();
    let a = store::require_account(&cfg, account)?;
    match a.source.as_str() {
        tting_task_manager_accounts::providers::SMTP => {
            let (server, user, password) =
                tting_task_manager_accounts::smtp_login(ctx, account).await?;
            Ok(Route::Smtp {
                server,
                user,
                password,
            })
        }
        "gmail" => {
            let url = store::extra(a, "mcp_url").ok_or_else(|| client::not_connected(account))?;
            let token = tting_task_manager_accounts::access_token(ctx, account, Some(&url)).await?;
            Ok(Route::Gmail { url, token })
        }
        _ => Ok(Route::Graph {
            token: tting_task_manager_accounts::access_token(ctx, account, None).await?,
        }),
    }
}

/// 보낼 것 하나와 앞선 시도가 남긴 것.
pub struct Job<'a> {
    pub db: &'a Store,
    pub id: &'a str,
    pub mail: &'a Outgoing,
    /// Gmail 에서 답장할 메일의 ID
    pub reply_ref: Option<&'a str>,
    /// `outputs.result`
    pub prior: Value,
}

impl Job<'_> {
    /// 다음 시도가 이어받을 값을 먼저 적는다.
    async fn keep(&self, v: Value) -> AppResult<()> {
        let id = self.id.to_string();
        self.db
            .write(move |tx| {
                exec(
                    tx,
                    "UPDATE outputs SET result = ?2 WHERE id = ?1",
                    params![id, Json(v)],
                )
            })
            .await?;
        Ok(())
    }
}

pub async fn deliver(
    http: &dyn Http,
    smtp: &dyn Smtp,
    route: &Route,
    job: &Job<'_>,
) -> Result<Value, SendError> {
    match route {
        Route::Smtp {
            server,
            user,
            password,
        } => {
            let m = job.mail;
            let raw = m.mime()?;
            let to = m.recipients();
            smtp.send(server, user, password.expose(), &m.from.email, &to, &raw)
                .await?;
            Ok(json!({"id": m.message_id}))
        }
        Route::Gmail { url, token } => gmail(http, url, token, job).await,
        Route::Graph { token } => graph(http, token, job).await,
    }
}

fn emails(list: &[tting_task_manager_mail::Addr]) -> Vec<&str> {
    list.iter().map(|a| a.email.as_str()).collect()
}

fn gone(e: &AppError) -> bool {
    let t = e.text().to_lowercase();
    ["not found", "not_found", "notfound", "404"]
        .iter()
        .any(|w| t.contains(w))
}

/// 초안을 만들고 그 초안을 보낸다. 보낸 초안은 사라지므로, 초안이 남았는지로 나갔는지 안다.
async fn gmail(http: &dyn Http, url: &str, token: &str, job: &Job<'_>) -> Result<Value, SendError> {
    let m = job.mail;
    let mut s = Session::open(http, url, token).await?;
    let prior = job.prior.get(DRAFT_ID).and_then(Value::as_str);
    let mut draft = None;
    if let Some(id) = prior {
        match s.call("get_draft", json!({"draftId": id})).await {
            Ok(_) => draft = Some(id.to_string()),
            Err(e) if gone(&e) && job.prior.get(DRAFT_SENDING).is_some() => {
                return Ok(json!({"id": m.message_id}));
            }
            Err(e) if gone(&e) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let draft = match draft {
        Some(d) => d,
        None => {
            let files: Vec<Value> = m
                .attachments
                .iter()
                .map(|a| json!({"filename": a.name, "mimeType": a.mime, "content": STANDARD.encode(&a.data)}))
                .collect();
            let mut args = json!({
                "to": emails(&m.to), "cc": emails(&m.cc), "bcc": emails(&m.bcc),
                "subject": m.subject, "body": m.text, "attachments": files,
            });
            if let Some(r) = job.reply_ref {
                args["replyToMessageId"] = json!(r);
            }
            let v = s.call("create_draft", args).await?;
            let id = v.get("id").and_then(Value::as_str);
            id.map(str::to_string)
                .ok_or_else(|| AppError::unavailable("gmail: create_draft returned no id"))?
        }
    };
    job.keep(json!({DRAFT_ID: draft, DRAFT_SENDING: true}))
        .await?;
    match s.call("send_message", json!({"draftId": draft})).await {
        Ok(v) => {
            let id = v.get("id").and_then(Value::as_str);
            Ok(json!({"id": id.unwrap_or(&m.message_id)}))
        }
        Err(e) => match s.call("get_draft", json!({"draftId": draft})).await {
            Ok(_) => Err(e.into()),
            Err(x) if gone(&x) => Ok(json!({"id": m.message_id})),
            Err(_) => Err(SendError::unknown(e)),
        },
    }
}

fn bearer(token: &str) -> (String, String) {
    ("Authorization".into(), format!("Bearer {token}"))
}

/// 보낸 편지함에 이 메시지 ID 가 있으면 그 Graph ID.
async fn graph_sent(http: &dyn Http, token: &str, message_id: &str) -> AppResult<Option<String>> {
    let id = message_id.replace('\'', "''");
    let filter = format!("internetMessageId eq '<{id}>'");
    let url = reqwest::Url::parse_with_params(
        &format!("{GRAPH_URL}/me/mailFolders/sentitems/messages"),
        [("$filter", filter.as_str()), ("$select", "id")],
    )
    .map_err(AppError::internal)?;
    let v = http
        .request("GET", url.as_str(), &[bearer(token)], None)
        .await?;
    Ok(v.pointer("/value/0/id")
        .and_then(Value::as_str)
        .map(str::to_string))
}

/// MIME 원문을 base64 로 보낸다. <https://learn.microsoft.com/graph/api/user-sendmail>
async fn graph(http: &dyn Http, token: &str, job: &Job<'_>) -> Result<Value, SendError> {
    let m = job.mail;
    let text = STANDARD.encode(graph_mime(m)?);
    if text.len() > GRAPH_MAX {
        return Err(too_big(3).into());
    }
    // 연결이 끊겨 있으면 여기서 걸려 보내지 않은 것이 확실하다.
    if let Some(id) = graph_sent(http, token, &m.message_id).await? {
        return Ok(json!({"id": id}));
    }
    let body = Body::Text {
        content_type: "text/plain",
        text,
    };
    let sent = http
        .exchange(
            "POST",
            &format!("{GRAPH_URL}/me/sendMail"),
            &[bearer(token)],
            Some(body),
        )
        .await;
    let e = match sent {
        Ok(r) if r.ok() => return Ok(json!({"id": m.message_id})),
        Ok(r) => {
            let why = r.json().pointer("/error/message").map(Value::to_string);
            let e = AppError::unavailable(format!(
                "Microsoft Graph {}: {}",
                r.status,
                why.unwrap_or_default()
            ));
            if r.status < 500 {
                return Err(e.into());
            }
            e
        }
        Err(e) => e,
    };
    tokio::time::sleep(SENT_WAIT).await;
    match graph_sent(http, token, &m.message_id).await {
        Ok(Some(id)) => Ok(json!({"id": id})),
        _ => Err(SendError::unknown(e)),
    }
}

/// Graph 는 받는 사람을 원문에서만 읽어 숨은 참조도 머리말에 적는다. 보낼 때 Exchange 가 지운다.
fn graph_mime(m: &Outgoing) -> AppResult<Vec<u8>> {
    let mut raw = Vec::new();
    if !m.bcc.is_empty() {
        raw.extend_from_slice(format!("Bcc: {}\r\n", emails(&m.bcc).join(", ")).as_bytes());
    }
    raw.extend(m.mime()?);
    Ok(raw)
}
