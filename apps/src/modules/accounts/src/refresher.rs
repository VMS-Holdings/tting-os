//! 단일 갱신자. 토큰 갱신은 앱 서버의 이것 하나만 한다.
//! refresh token 이 회전하는 서버는 동시에 두 번 갱신하면 둘째가 무효가 되므로 연결마다 한 줄로 세운다.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_secrets::SecretStore;

use crate::client::{REFRESH_FAILED, needs_reauth, not_connected};
use crate::device;
use crate::flow::CIMD_URL;
use crate::oauth::{Grant, TokenBundle, check_resource};
use crate::providers::{Method, TTING, dcr_allowed};
use crate::store::{self, Owner};
use tting_task_manager_mcp::{Body, Http};

/// 만료 이만큼 전에 갱신한다.
const MARGIN: chrono::Duration = chrono::Duration::minutes(5);
/// 앱이 갱신할 수 없는 토큰은 만료 이만큼 전에 새로 만들라고 알린다.
const TELL_BEFORE: chrono::Duration = chrono::Duration::days(7);
const BACKOFF_BASE: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(30 * 60);

pub struct Deps<'a> {
    pub secrets: &'a dyn SecretStore,
    pub http: &'a dyn Http,
    /// 셋업 폴더. tting 에 보내는 기기 식별값이 이 경로를 쓴다.
    pub home: &'a Path,
    /// 다시 인가해야 하는 계정이 생겼을 때 (알림).
    pub on_reauth: &'a (dyn Fn(&Owner) + Send + Sync),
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
    fn lock_for(&self, owner: &Owner) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .expect("locks")
            .entry(owner.base().to_string())
            .or_default()
            .clone()
    }

    fn backing_off(&self, owner: &Owner) -> bool {
        self.failures
            .lock()
            .expect("failures")
            .get(owner.base())
            .is_some_and(|(_, until)| Instant::now() < *until)
    }

    fn record_failure(&self, owner: &Owner) {
        let mut f = self.failures.lock().expect("failures");
        let n = f.get(owner.base()).map_or(0, |(n, _)| *n) + 1;
        let wait = BACKOFF_BASE
            .saturating_mul(2u32.saturating_pow(n - 1))
            .min(BACKOFF_MAX);
        f.insert(owner.base().to_string(), (n, Instant::now() + wait));
    }

    /// 계정 토큰. 만료 5분 전이면 갱신한 뒤 내준다. 같은 연결의 동시 요청은 갱신 한 번을 같이 기다린다.
    pub async fn access_token(
        &self,
        d: &Deps<'_>,
        owner: &Owner,
        resource: Option<&str>,
    ) -> AppResult<Issued> {
        let account = owner.label.as_str();
        let lock = self.lock_for(owner);
        let _g = lock.lock().await;
        let Some(b) = store::load_bundle(d.secrets, owner).await? else {
            return match store::load_token(d.secrets, owner).await? {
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
        self.renew_locked(d, owner, b, expired).await
    }

    /// 서버가 만료 전의 `refused` 토큰을 받지 않았다(401). 다른 요청이 이미 바꾼 것이 아니면 한 번 갱신한다.
    pub async fn renew(&self, d: &Deps<'_>, owner: &Owner, refused: &str) -> AppResult<Issued> {
        let lock = self.lock_for(owner);
        let _g = lock.lock().await;
        match store::load_bundle(d.secrets, owner).await? {
            None => Err(not_connected(&owner.label)),
            Some(b) if b.needs_reauth => Err(needs_reauth(&owner.label)),
            Some(b) if b.access_token != refused => Ok(issued(&b)),
            Some(b) => self.renew_locked(d, owner, b, true).await,
        }
    }

    /// 갱신한 `refused` 토큰도 받지 않았다. 다시 로그인하게 한다.
    pub async fn expire(&self, d: &Deps<'_>, owner: &Owner, refused: &str) -> AppResult<()> {
        let lock = self.lock_for(owner);
        let _g = lock.lock().await;
        if let Some(mut b) = store::load_bundle(d.secrets, owner).await?
            && b.access_token == refused
            && !b.needs_reauth
        {
            self.mark_reauth(d, owner, &mut b).await?;
        }
        Ok(())
    }

    /// `expired` 가 아니면 갱신하지 못해도 지금 토큰을 그대로 내준다. 그 계정의 잠금을 쥐고 부른다.
    async fn renew_locked(
        &self,
        d: &Deps<'_>,
        owner: &Owner,
        mut b: TokenBundle,
        expired: bool,
    ) -> AppResult<Issued> {
        let account = owner.label.as_str();
        if b.method == Method::Dcr.as_str() && !dcr_allowed(&b.provider, &b.token_endpoint) {
            return self.reject(d, owner, &mut b).await;
        }
        if b.refresh_token.is_none() || b.token_endpoint.is_empty() {
            if !expired {
                return Ok(issued(&b));
            }
            return self.reject(d, owner, &mut b).await;
        }
        if self.backing_off(owner) {
            return if expired {
                Err(refresh_failed(account, "backing off"))
            } else {
                Ok(issued(&b))
            };
        }
        match refresh(d, &b).await? {
            Outcome::Renewed(next) => {
                store::save_bundle(d.secrets, owner, &next).await?;
                self.failures.lock().expect("failures").remove(owner.base());
                Ok(issued(&next))
            }
            Outcome::Rejected => self.reject(d, owner, &mut b).await,
            Outcome::Failed(why) => {
                self.record_failure(owner);
                tracing::warn!(account, why = %why, "token refresh failed");
                if expired {
                    Err(refresh_failed(account, &why))
                } else {
                    Ok(issued(&b))
                }
            }
        }
    }

    async fn reject(&self, d: &Deps<'_>, owner: &Owner, b: &mut TokenBundle) -> AppResult<Issued> {
        self.mark_reauth(d, owner, b).await?;
        Err(needs_reauth(&owner.label))
    }

    async fn mark_reauth(&self, d: &Deps<'_>, owner: &Owner, b: &mut TokenBundle) -> AppResult<()> {
        b.needs_reauth = true;
        store::save_bundle(d.secrets, owner, b).await?;
        (d.on_reauth)(owner);
        Ok(())
    }

    /// 주기 루프: 만료가 가까운 계정을 미리 갱신한다. 갱신할 수 없는 개인 토큰이 곧 만료되면
    /// 그 자리와 만료 시각을 한 번 돌려준다.
    pub async fn refresh_due(&self, d: &Deps<'_>, owners: &[Owner]) -> Vec<(Owner, DateTime<Utc>)> {
        let mut ending = Vec::new();
        for a in owners {
            let Ok(Some(b)) = store::load_bundle(d.secrets, a).await else {
                continue;
            };
            let personal = b.method == Method::PersonalToken.as_str();
            let due = match personal {
                true => b.expiring_within(chrono::Duration::zero()),
                false => b.refresh_token.is_some() && b.expiring_within(MARGIN),
            };
            if b.needs_reauth {
                continue;
            }
            if due {
                if let Err(e) = self.access_token(d, a, None).await {
                    tracing::debug!(account = %a.label, error = %e, "scheduled refresh");
                }
            } else if personal && b.expiring_within(TELL_BEFORE) && !b.expiry_told {
                match self.tell_once(d, a).await {
                    Ok(at) => ending.extend(at.map(|t| (a.clone(), t))),
                    Err(e) => tracing::warn!(account = %a.label, error = %e, "expiry not marked"),
                }
            }
        }
        ending
    }

    async fn tell_once(&self, d: &Deps<'_>, owner: &Owner) -> AppResult<Option<DateTime<Utc>>> {
        let lock = self.lock_for(owner);
        let _g = lock.lock().await;
        let Some(mut b) = store::load_bundle(d.secrets, owner).await? else {
            return Ok(None);
        };
        b.expiry_told = true;
        store::save_bundle(d.secrets, owner, &b).await?;
        Ok(b.expires())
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
        && b.provider != crate::slack::PROVIDER
        && let Some(s) = d
            .secrets
            .get(&store::client_secret_key(&b.provider)?)
            .await?
    {
        form.push(("client_secret".into(), s.expose().to_string()));
    }
    if b.provider == TTING {
        form.extend(device::fields(d.home).await);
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
    // Slack 은 RFC 6749 와 다른 이름으로 답한다: https://docs.slack.dev/reference/methods/oauth.v2.access
    let refused = [
        "invalid_grant",
        "invalid_refresh_token",
        "token_revoked",
        "invalid_client_id",
    ];
    let error = v.get("error").and_then(Value::as_str).unwrap_or("?");
    // 지금 쓰는 앱 등록 문서면 인가 서버가 문서를 잠깐 못 읽은 것일 수 있어 다시 시도한다
    let app_gone = error == "invalid_client" && b.client_id != CIMD_URL;
    if app_gone || refused.contains(&error) {
        return Ok(Outcome::Rejected);
    }
    Ok(Outcome::Failed(format!(
        "{}: {}",
        r.status,
        tting_task_manager_scrub::scrubbed_line(error, 80)
    )))
}
