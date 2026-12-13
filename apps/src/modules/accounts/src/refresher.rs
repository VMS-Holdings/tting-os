//! 단일 갱신자 (05 §4 · 경계 ⑥). 토큰 갱신은 앱 서버의 이것 하나만 한다.
//! refresh token 이 회전하는 서버는 동시에 두 번 갱신하면 둘째가 무효가 되므로 계정마다 한 줄로 세운다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tting_os_base::{AppError, AppResult};
use tting_os_secrets::SecretStore;

use crate::client::{REFRESH_FAILED, needs_reauth, not_connected};
use crate::http::{Body, Http};
use crate::oauth::{Grant, TokenBundle, check_resource};
use crate::providers::Method;
use crate::store;

/// 만료 이만큼 전에 갱신한다.
pub const MARGIN: chrono::Duration = chrono::Duration::minutes(5);
const BACKOFF_BASE: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(30 * 60);

pub struct Deps<'a> {
    pub secrets: &'a dyn SecretStore,
    pub http: &'a dyn Http,
    /// 다시 인가해야 하는 계정이 생겼을 때 (알림).
    pub on_reauth: &'a (dyn Fn(&str) + Send + Sync),
}

#[derive(Default)]
pub struct Refresher {
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

pub struct Issued {
    pub access_token: String,
    pub expires_at: Option<String>,
}

enum Outcome {
    Renewed(Box<TokenBundle>),
    Rejected,
    Failed(String),
}

impl Refresher {
    fn lock_for(&self, account: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .expect("locks")
            .entry(account.to_string())
            .or_default()
            .clone()
    }

    fn backing_off(&self, account: &str) -> bool {
        self.failures
            .lock()
            .expect("failures")
            .get(account)
            .is_some_and(|(_, until)| Instant::now() < *until)
    }

    fn record_failure(&self, account: &str) {
        let mut f = self.failures.lock().expect("failures");
        let n = f.get(account).map_or(0, |(n, _)| *n) + 1;
        let wait = BACKOFF_BASE
            .saturating_mul(2u32.saturating_pow(n - 1))
            .min(BACKOFF_MAX);
        f.insert(account.to_string(), (n, Instant::now() + wait));
    }

    /// 계정 토큰. 만료 5분 전이면 갱신한 뒤 내준다. 같은 계정의 동시 요청은 갱신 한 번을 같이 기다린다.
    pub async fn access_token(
        &self,
        d: &Deps<'_>,
        account: &str,
        resource: Option<&str>,
    ) -> AppResult<Issued> {
        let lock = self.lock_for(account);
        let _g = lock.lock().await;
        let Some(mut b) = store::load_bundle(d.secrets, account).await? else {
            return match store::load_plain(d.secrets, account).await? {
                Some(t) => Ok(Issued {
                    access_token: t.expose().to_string(),
                    expires_at: None,
                }),
                None => Err(not_connected(account)),
            };
        };
        check_resource(&b, resource)?;
        if b.needs_reauth {
            return Err(needs_reauth(account));
        }
        if !b.expiring_within(MARGIN) {
            return Ok(issued(&b));
        }
        let expired = b.expiring_within(chrono::Duration::zero());
        if b.refresh_token.is_none() || b.token_endpoint.is_empty() {
            if !expired {
                return Ok(issued(&b));
            }
            return self.reject(d, account, &mut b).await;
        }
        if self.backing_off(account) {
            return if expired {
                Err(refresh_failed(account, "backing off"))
            } else {
                Ok(issued(&b))
            };
        }
        match refresh(d, &b).await? {
            Outcome::Renewed(next) => {
                store::save_bundle(d.secrets, account, &next).await?;
                self.failures.lock().expect("failures").remove(account);
                Ok(issued(&next))
            }
            Outcome::Rejected => self.reject(d, account, &mut b).await,
            Outcome::Failed(why) => {
                self.record_failure(account);
                tracing::warn!(account, why = %why, "token refresh failed");
                if expired {
                    Err(refresh_failed(account, &why))
                } else {
                    Ok(issued(&b))
                }
            }
        }
    }

    async fn reject(&self, d: &Deps<'_>, account: &str, b: &mut TokenBundle) -> AppResult<Issued> {
        b.needs_reauth = true;
        store::save_bundle(d.secrets, account, b).await?;
        (d.on_reauth)(account);
        Err(needs_reauth(account))
    }

    /// 주기 루프: 만료가 가까운 계정을 미리 갱신한다.
    pub async fn refresh_due(&self, d: &Deps<'_>, accounts: &[String]) {
        for a in accounts {
            let due = matches!(
                store::load_bundle(d.secrets, a).await,
                Ok(Some(b)) if !b.needs_reauth && b.refresh_token.is_some() && b.expiring_within(MARGIN)
            );
            if due && let Err(e) = self.access_token(d, a, None).await {
                tracing::debug!(account = %a, error = %e, "scheduled refresh");
            }
        }
    }
}

fn issued(b: &TokenBundle) -> Issued {
    Issued {
        access_token: b.access_token.clone(),
        expires_at: b.expires_at.clone(),
    }
}

fn refresh_failed(account: &str, why: &str) -> AppError {
    AppError::unavailable(format!("{account}: token refresh failed: {why}")).keyed(
        REFRESH_FAILED,
        "account",
        account,
    )
}

async fn refresh(d: &Deps<'_>, b: &TokenBundle) -> AppResult<Outcome> {
    let mut form = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        (
            "refresh_token".into(),
            b.refresh_token.clone().unwrap_or_default(),
        ),
        ("client_id".into(), b.client_id.clone()),
    ];
    if !b.resource.is_empty() {
        form.push(("resource".into(), b.resource.clone()));
    }
    if b.method == Method::MyApp.as_str()
        && let Some(s) = d
            .secrets
            .get(&store::client_secret_key(&b.provider)?)
            .await?
    {
        form.push(("client_secret".into(), s.expose().to_string()));
    }
    let r = match d
        .http
        .exchange(
            "POST",
            &b.token_endpoint,
            &[("Accept".into(), "application/json".into())],
            Some(Body::Form(form)),
        )
        .await
    {
        Ok(r) => r,
        Err(e) => return Ok(Outcome::Failed(e.to_string())),
    };
    let v = r.json();
    if r.ok()
        && let Some(g) = Grant::from_response(&v)
    {
        let mut next = b.clone();
        next.apply(g);
        return Ok(Outcome::Renewed(Box::new(next)));
    }
    if v.get("error").and_then(Value::as_str) == Some("invalid_grant") {
        return Ok(Outcome::Rejected);
    }
    Ok(Outcome::Failed(format!(
        "{}: {}",
        r.status,
        tting_os_scrub::scrubbed_line(v.get("error").and_then(Value::as_str).unwrap_or("?"), 80)
    )))
}
