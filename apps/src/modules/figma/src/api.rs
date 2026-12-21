//! Figma REST API 호출. 파일 내용을 읽는 횟수는 좌석마다 적어(보기 좌석은 한 달에 몇 번) 읽은 것을
//! 메모리에 두고, 파일이 그대로면 다시 쓴다.
//! <https://developers.figma.com/docs/rest-api/rate-limits/>

use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use chrono::{Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::client::{self, Tokens};
use tting_task_manager_accounts::figma::{API, auth_header, lacks_scope, scope_error, signed_out};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Exchange, Http};

/// 이보다 오래 기다리라고 하면 기다리지 않고 알린다.
const WAIT_MAX: Duration = Duration::from_secs(20);
const KEPT_MAX: usize = 8;

struct Kept {
    /// 계정 · 주소
    key: String,
    touched: String,
    body: String,
}

static KEPT: LazyLock<Mutex<VecDeque<Kept>>> = LazyLock::new(Default::default);

pub struct Api<'a> {
    pub http: &'a dyn Http,
    pub tokens: &'a dyn Tokens,
    pub account: &'a str,
}

fn busy(r: &Exchange, wait: Duration) -> AppError {
    let at = Utc::now() + chrono::Duration::seconds(wait.as_secs() as i64 + 59);
    let at = at.with_timezone(&Local).format("%Y-%m-%d %H:%M");
    // 한도는 파일이 있는 팀의 좌석마다 따로다. 보기 · 협업 좌석이면 `low`
    let (key, why) = match r.header("x-figma-rate-limit-type") {
        Some("low") => (
            "server.error.figma_busy_view",
            "the user's seat in the team that owns this file has no reads left",
        ),
        _ => ("server.error.figma_busy", "too many requests"),
    };
    AppError::unavailable(format!("Figma: {why}; try again after {at}")).with_key(
        key,
        [("at".to_string(), json!(at.to_string()))]
            .into_iter()
            .collect(),
    )
}

/// 읽는 한도에 걸렸는가.
pub fn is_busy(e: &AppError) -> bool {
    matches!(
        e.key(),
        Some("server.error.figma_busy" | "server.error.figma_busy_view")
    )
}

fn failed(r: &Exchange) -> AppError {
    let v = r.json();
    let why = v["err"].as_str().or(v["message"].as_str());
    let text = format!("Figma {}: {}", r.status, why.unwrap_or("no answer"));
    match r.status {
        403 if lacks_scope(r) => scope_error(),
        403 => AppError::forbidden(text),
        404 => AppError::not_found(format!("{text} (no such file, or the user cannot open it)")),
        400 => AppError::invalid(text),
        _ => AppError::unavailable(text),
    }
}

impl Api<'_> {
    /// `path` 는 `/files/<키>/comments` 처럼 `/v1` 다음부터.
    pub async fn get(&self, path: &str, params: &[(&str, String)]) -> AppResult<Value> {
        Ok(self.ask(path, params).await?.json())
    }

    async fn ask(&self, path: &str, params: &[(&str, String)]) -> AppResult<Exchange> {
        let token = self.tokens.access_token(self.account, None).await?;
        let mut url = url::Url::parse(&format!("{API}{path}")).map_err(AppError::internal)?;
        if !params.is_empty() {
            url.query_pairs_mut().extend_pairs(params);
        }
        let mut waited = false;
        loop {
            let r = self
                .http
                .exchange("GET", url.as_str(), &[auth_header(&token)], None)
                .await?;
            if r.ok() {
                return Ok(r);
            }
            if r.status == 429 {
                let secs = r.header("retry-after").and_then(|s| s.parse().ok());
                let wait = Duration::from_secs(secs.unwrap_or(1));
                if waited || wait > WAIT_MAX {
                    return Err(busy(&r, wait));
                }
                waited = true;
                tokio::time::sleep(wait).await;
                continue;
            }
            if signed_out(&r) && !lacks_scope(&r) {
                self.tokens.expire(self.account, &token).await?;
                return Err(client::needs_reauth(self.account));
            }
            return Err(failed(&r));
        }
    }

    /// 파일 이름 · 마지막으로 고친 때 · 주소.
    pub async fn meta(&self, file: &str) -> AppResult<Value> {
        let mut v = self.get(&format!("/files/{file}/meta"), &[]).await?;
        Ok(v["file"].take())
    }

    /// 노드의 이름. 파일을 읽는 한도에 걸리면 id 로 대신한다.
    pub async fn node_name(&self, file: &str, node: &str) -> AppResult<String> {
        let ask = [("ids", node.to_string()), ("depth", "1".into())];
        let read = self
            .content(file, &format!("/files/{file}/nodes"), &ask)
            .await;
        match read {
            Ok(v) => match v["nodes"][node]["document"]["name"].as_str() {
                Some(n) => Ok(n.into()),
                None => Err(AppError::not_found(format!(
                    "no node {node} in this Figma file"
                ))),
            },
            Err(AppError::Unavailable(_)) => Ok(node.into()),
            Err(e) => Err(e),
        }
    }

    /// 파일 내용. 파일이 그대로면 읽어 둔 것을 준다.
    pub(crate) async fn content(
        &self,
        file: &str,
        path: &str,
        params: &[(&str, String)],
    ) -> AppResult<Value> {
        let key = format!("{} {path} {params:?}", self.account);
        let touched = match self.meta(file).await {
            Ok(m) => touched(&m),
            // 파일 정보의 한도에만 걸렸을 수 있다
            Err(AppError::Unavailable(_)) => None,
            Err(e) => return Err(e),
        };
        let kept = {
            let all = KEPT.lock().expect("figma files");
            let same = |k: &&Kept| k.key == key && Some(&k.touched) == touched.as_ref();
            all.iter().find(same).map(|k| k.body.clone())
        };
        if let Some(body) = kept {
            return serde_json::from_str(&body).map_err(AppError::internal);
        }
        let r = self.ask(path, params).await?;
        let v = r.json();
        if let Some(touched) = touched {
            let mut all = KEPT.lock().expect("figma files");
            all.retain(|k| k.key != key);
            all.push_front(Kept {
                key,
                touched,
                body: r.body,
            });
            all.truncate(KEPT_MAX);
        }
        Ok(v)
    }
}

/// 마지막으로 고친 때. `version` 은 고쳐도 한동안 그대로다(2026-12-21 실측).
pub(crate) fn touched(meta: &Value) -> Option<String> {
    let at = meta["last_touched_at"].as_str()?;
    let at: String = at.chars().filter(char::is_ascii_digit).collect();
    (!at.is_empty()).then_some(at)
}
