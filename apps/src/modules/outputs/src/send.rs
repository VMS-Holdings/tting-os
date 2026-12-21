//! 실제 발송자 — Linear GraphQL · Slack `chat.postMessage`(본인 DM) · Figma 댓글 · tting.ai 의 tting-task-manager 불만 받기.
//! 외부 쓰기 엔드포인트를 부르는 곳은 워크스페이스에서 이 파일 하나뿐이다.

use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use crate::message::Went;

fn linear_url() -> String {
    std::env::var("TTING_TASK_MANAGER_LINEAR_API_URL")
        .unwrap_or_else(|_| "https://api.linear.app/graphql".into())
}
fn slack_url() -> String {
    std::env::var("TTING_TASK_MANAGER_SLACK_API_URL")
        .unwrap_or_else(|_| "https://slack.com/api".into())
}

fn figma_url() -> String {
    std::env::var("TTING_TASK_MANAGER_FIGMA_API_URL")
        .unwrap_or_else(|_| tting_task_manager_figma::API.into())
}

const TIMEOUT: Duration = Duration::from_secs(20);
static CLIENT: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::http_client(TIMEOUT));

/// Linear 키: 개인 API 키(`lin_api_`)는 그대로, OAuth 토큰은 Bearer.
fn linear_auth(token: &str) -> String {
    if token.starts_with("lin_api_") {
        token.to_string()
    } else {
        format!("Bearer {token}")
    }
}

async fn linear_gql(token: &str, query: &str, vars: Value) -> AppResult<Value> {
    let r = CLIENT
        .post(linear_url())
        .header("authorization", linear_auth(token))
        .json(&json!({"query": query, "variables": vars}))
        .send()
        .await
        .map_err(|e| AppError::unavailable(format!("Linear connection failed: {e}")))?;
    let status = r.status();
    let v: Value = r
        .json()
        .await
        .map_err(|e| AppError::unavailable(format!("Linear response error: {e}")))?;
    if let Some(errs) = v
        .get("errors")
        .filter(|e| e.as_array().is_some_and(|a| !a.is_empty()))
    {
        return Err(AppError::unavailable(
            tting_task_manager_scrub::scrubbed_line(
                &format!("Linear error ({status}): {errs}"),
                300,
            ),
        ));
    }
    if !status.is_success() {
        return Err(AppError::unavailable(format!("Linear HTTP {status}")));
    }
    Ok(v["data"].clone())
}

#[derive(Debug, Clone)]
pub(crate) struct IssueInfo {
    pub id: String,
    pub identifier: String,
    pub state_type: String,
    pub state_name: String,
    /// (id, name, type)
    pub states: Vec<(String, String, String)>,
}

impl IssueInfo {
    pub(crate) fn is_closed(&self) -> bool {
        matches!(self.state_type.as_str(), "completed" | "canceled")
    }

    /// `review` · `done` → 팀 상태 id.
    pub(crate) fn state_for(&self, want: &str) -> Option<String> {
        let pick = |pred: &dyn Fn(&(String, String, String)) -> bool| {
            self.states.iter().find(|s| pred(s)).map(|s| s.0.clone())
        };
        match want {
            "done" => pick(&|s| s.2 == "completed"),
            "review" => pick(&|s| s.1.to_lowercase().contains("review"))
                .or_else(|| pick(&|s| s.2 == "started")),
            _ => None,
        }
    }
}

pub(crate) async fn linear_issue(token: &str, issue: &str) -> AppResult<IssueInfo> {
    let q = "query($id:String!){ issue(id:$id){ id identifier state{ name type } team{ states{ nodes{ id name type } } } } }";
    let d = linear_gql(token, q, json!({"id": issue})).await?;
    let i = &d["issue"];
    if i.is_null() {
        return Err(AppError::not_found(format!("Linear issue {issue}")));
    }
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let states = i["team"]["states"]["nodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|n| (s(&n["id"]), s(&n["name"]), s(&n["type"])))
                .collect()
        })
        .unwrap_or_default();
    Ok(IssueInfo {
        id: s(&i["id"]),
        identifier: s(&i["identifier"]),
        state_type: s(&i["state"]["type"]),
        state_name: s(&i["state"]["name"]),
        states,
    })
}

async fn linear_team_id(token: &str, team: &str) -> AppResult<String> {
    // UUID 면 그대로, 아니면 팀 키로 찾는다.
    if team.len() == 36 && team.matches('-').count() == 4 {
        return Ok(team.to_string());
    }
    let q = "query($k:String!){ teams(filter:{ key:{ eq:$k } }){ nodes{ id } } }";
    let d = linear_gql(token, q, json!({"k": team})).await?;
    d["teams"]["nodes"][0]["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::not_found(format!("Linear team {team}")))
}

pub(crate) async fn linear_create(token: &str, team: &str, payload: &Value) -> AppResult<Value> {
    let team_id = linear_team_id(token, team).await?;
    let q = "mutation($input:IssueCreateInput!){ issueCreate(input:$input){ success issue{ id identifier url } } }";
    let input = json!({
        "teamId": team_id,
        "title": payload["title"],
        "description": payload.get("description").cloned().unwrap_or(Value::Null),
    });
    let d = linear_gql(token, q, json!({"input": input})).await?;
    Ok(d["issueCreate"]["issue"].clone())
}

pub(crate) async fn linear_comment(token: &str, issue_id: &str, body: &str) -> AppResult<Value> {
    let q = "mutation($input:CommentCreateInput!){ commentCreate(input:$input){ success comment{ id url } } }";
    let d = linear_gql(
        token,
        q,
        json!({"input": {"issueId": issue_id, "body": body}}),
    )
    .await?;
    Ok(d["commentCreate"]["comment"].clone())
}

pub(crate) async fn linear_set_state(
    token: &str,
    issue_id: &str,
    state_id: &str,
) -> AppResult<Value> {
    let q = "mutation($id:String!,$input:IssueUpdateInput!){ issueUpdate(id:$id, input:$input){ success issue{ id identifier state{ name } } } }";
    let d = linear_gql(
        token,
        q,
        json!({"id": issue_id, "input": {"stateId": state_id}}),
    )
    .await?;
    Ok(d["issueUpdate"]["issue"].clone())
}

/// 본인 DM 하나로만 보낸다 (`channel` = 사용자 id → 봇과의 DM).
pub(crate) async fn slack_self_dm(token: &str, me: &str, text: &str) -> AppResult<Value> {
    let r = CLIENT
        .post(format!("{}/chat.postMessage", slack_url()))
        .bearer_auth(token)
        .json(&json!({"channel": me, "text": text, "unfurl_links": false}))
        .send()
        .await
        .map_err(|e| AppError::unavailable(format!("Slack connection failed: {e}")))?;
    let v: Value = r
        .json()
        .await
        .map_err(|e| AppError::unavailable(format!("Slack response error: {e}")))?;
    if v["ok"] != true {
        return Err(AppError::unavailable(format!(
            "Slack error: {}",
            v["error"].as_str().unwrap_or("unknown")
        )));
    }
    Ok(json!({"channel": v["channel"], "ts": v["ts"]}))
}

/// 사용자가 확인한 글 하나. 답을 못 받았으면 나갔는지 모른다고 답한다.
pub(crate) async fn slack_message(token: &str, p: &Value) -> AppResult<Went> {
    let mut body = json!({"channel": p["channel"], "text": p["text"]});
    if p["thread_ts"].is_string() {
        body["thread_ts"] = p["thread_ts"].clone();
    }
    let sent = CLIENT
        .post(format!("{}/chat.postMessage", slack_url()))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await;
    let v: Value = match sent {
        Err(e) if e.is_connect() => {
            return Err(AppError::unavailable(format!(
                "Slack connection failed: {e}"
            )));
        }
        Err(_) => return Ok(Went::Unknown),
        Ok(r) if r.status().as_u16() == 429 => {
            return Err(AppError::unavailable("Slack is rate limiting messages"));
        }
        Ok(r) => r.json().await.unwrap_or_default(),
    };
    if v["ok"] == true {
        return Ok(Went::Out(json!({"channel": v["channel"], "ts": v["ts"]})));
    }
    match v["error"].as_str() {
        Some(code) => Err(AppError::unavailable(format!("Slack: {code}"))),
        None => Ok(Went::Unknown),
    }
}

/// 사용자가 확인한 Figma 댓글 하나. 토큰을 거절하면 `None`, 답을 못 받았으면 달렸는지 모른다고 답한다.
/// <https://developers.figma.com/docs/rest-api/comments-endpoints/#post-comments-endpoint>
pub(crate) async fn figma_comment(token: &str, p: &Value) -> AppResult<Option<Went>> {
    let mut body = json!({"message": p["text"]});
    if p["comment_id"].is_string() {
        body["comment_id"] = p["comment_id"].clone();
    } else if p["node"].is_string() {
        body["client_meta"] = json!({"node_id": p["node"], "node_offset": {"x": 0, "y": 0}});
    }
    let file = p["file"].as_str().unwrap_or_default();
    let (name, value) = tting_task_manager_accounts::figma::auth_header(token);
    let sent = CLIENT
        .post(format!("{}/files/{file}/comments", figma_url()))
        .header(name, value)
        .json(&body)
        .send()
        .await;
    let (status, v): (u16, Value) = match sent {
        Err(e) if e.is_connect() => {
            return Err(AppError::unavailable(format!(
                "Figma connection failed: {e}"
            )));
        }
        Err(_) => return Ok(Some(Went::Unknown)),
        Ok(r) => (r.status().as_u16(), r.json().await.unwrap_or_default()),
    };
    let why = v["err"].as_str().or(v["message"].as_str());
    let why = why.unwrap_or("comment refused");
    let says = |word: &str| why.to_lowercase().contains(word);
    match status {
        200..=299 if v["id"].is_string() => Ok(Some(Went::Out(json!({"id": v["id"]})))),
        403 if says("scope") => Err(tting_task_manager_accounts::figma::scope_error()),
        403 if says("token") => Ok(None),
        401 => Ok(None),
        429 => Err(AppError::unavailable("Figma is rate limiting comments")),
        400..=499 => Err(AppError::unavailable(format!("Figma {status}: {why}"))),
        _ => Ok(Some(Went::Unknown)),
    }
}

/// tting.ai 의 tting-task-manager 불만 받기(로그인 없음). 팀 Slack 으로 넘어간다. 하루 전체 상한은 서버가 센다.
pub(crate) async fn tting_task_manager_feedback(api: &str, payload: &Value) -> AppResult<Value> {
    let r = CLIENT
        .post(format!(
            "{}/v1/task-manager/feedback",
            api.trim_end_matches('/')
        ))
        .json(payload)
        .send()
        .await
        .map_err(|e| AppError::unavailable(format!("tting.ai connection failed: {e}")))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let why =
        tting_task_manager_scrub::scrubbed_line(v["message"].as_str().unwrap_or_default(), 300);
    match status.as_u16() {
        200..=299 => Ok(json!({"accepted": v["accepted"].as_bool().unwrap_or(true)})),
        429 => Err(AppError::unavailable(
            "the tting-task-manager team is not taking more reports today (daily limit); the report was not sent",
        )),
        400..=499 => Err(AppError::invalid(format!(
            "tting.ai refused the report (HTTP {status}): {why}"
        ))),
        _ => Err(AppError::unavailable(format!(
            "tting.ai could not deliver the report right now (HTTP {status}): {why}"
        ))),
    }
}
