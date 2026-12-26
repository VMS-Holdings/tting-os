//! 로그인한 계정의 국가. 사람을 알아볼 수 있는 값은 받지도 내지도 않는다.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tokio::sync::Mutex;
use tting_task_manager_runtime::Ctx;

use crate::live::LiveTting;
use crate::{ACCOUNT, adapter, identity, paths, signed_in};

const TIMEOUT: Duration = Duration::from_secs(10);
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
/// 서버가 아직 모르거나 답하지 못한 것. 곧 다시 묻는다.
const KEEP_UNKNOWN: Duration = Duration::from_secs(60 * 60);

struct Known {
    /// 물어본 서버와 사람. 다른 것으로 로그인하면 맞지 않는다.
    whose: (String, String),
    country: Option<String>,
    at: SystemTime,
}

/// 마지막 답을 메모리에만 둔다. 벽시계로 재므로 잠자던 시간도 센다.
#[derive(Default)]
pub struct CountryCache(Mutex<Option<Known>>);

impl CountryCache {
    /// ISO 3166-1 alpha-2. 로그인하지 않았거나 알 수 없으면 `None` 이고 오류를 내지 않는다.
    pub async fn get(&self, ctx: &Arc<Ctx>) -> Option<String> {
        self.get_at(ctx, SystemTime::now()).await
    }

    pub(crate) async fn get_at(&self, ctx: &Arc<Ctx>, now: SystemTime) -> Option<String> {
        if !signed_in(ctx).await {
            return None;
        }
        let live = adapter(ctx);
        let who = identity(&ctx.config()).0.unwrap_or_default();
        let whose = (live.api_url.clone(), who);
        let mut known = self.0.lock().await;
        if let Some(k) = known.as_ref().filter(|k| k.whose == whose) {
            let keep = if k.country.is_some() {
                KEEP
            } else {
                KEEP_UNKNOWN
            };
            if now.duration_since(k.at).is_ok_and(|age| age < keep) {
                return k.country.clone();
            }
        }
        let country = match tokio::time::timeout(TIMEOUT, ask(&live)).await {
            Ok(Ok(c)) => c,
            Ok(Err(why)) => {
                tracing::debug!("tting country: {why}");
                None
            }
            Err(_) => None,
        };
        *known = Some(Known {
            whose,
            country: country.clone(),
            at: now,
        });
        country
    }
}

/// [`LiveTting::call`] 은 401 이면 로그인을 끊는다. 이 경로가 없는 서버도 401 을 줄 수 있어 한 번만 묻고 그대로 둔다.
async fn ask(live: &LiveTting) -> Result<Option<String>, String> {
    let url = live
        .url(paths::TASK_MANAGER_ACCOUNT, &[])
        .map_err(|e| e.to_string())?;
    let tokens = live.tokens.access_token(ACCOUNT, Some(&live.mcp_url));
    let token = tokens.await.map_err(|e| e.to_string())?;
    let headers = [
        ("Accept".to_string(), "application/json".to_string()),
        ("Authorization".to_string(), format!("Bearer {token}")),
    ];
    let answer = live.http.exchange("GET", url.as_str(), &headers, None);
    let r = answer.await.map_err(|e| e.to_string())?;
    if !r.ok() {
        return Err(format!("status {}", r.status));
    }
    Ok(iso_country(&r.json()["country"]))
}

fn iso_country(v: &Value) -> Option<String> {
    let c = v.as_str()?;
    (c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())).then(|| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_country_code_gets_through() {
        assert_eq!(iso_country(&json!("KR")).as_deref(), Some("KR"));
        for bad in [
            json!(null),
            json!(""),
            json!("kr"),
            json!("KOR"),
            json!("김"),
            json!(82),
        ] {
            assert_eq!(iso_country(&bad), None, "{bad}");
        }
    }
}
