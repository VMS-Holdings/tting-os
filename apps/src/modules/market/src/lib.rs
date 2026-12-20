//! Marketplace: 상품 캐시 · 검색 · 클라우드 실행. 원격은 `tting` 모듈로만 부른다.

mod db;
mod runs;

/// 통합 시험이 클라우드 실행 확인 한 회차를 바로 부르는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub use crate::runs::poll_once;
}

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, NoticeLevel, Rpc};
use tting_task_manager_tting::port::{SearchQuery, SkuDetail};
use tting_task_manager_tting::{TtingMarket, paths};

const LIST_TTL: chrono::Duration = chrono::Duration::minutes(10);
const DETAIL_TTL: chrono::Duration = chrono::Duration::hours(1);
const POLL_EVERY: Duration = Duration::from_secs(15);

const RUNNING_LIMIT: i64 = 20;

#[derive(Clone)]
pub struct Market {
    pub ctx: Arc<Ctx>,
}

impl Market {
    pub fn tting(&self) -> Arc<dyn TtingMarket> {
        tting_task_manager_tting::live(&self.ctx)
    }

    /// 신선하면 캐시, 아니면 받아서 캐시. tting 에 닿지 못하면 지난 결과에 `offline` 을 붙인다.
    async fn cached<T, Fut>(
        &self,
        key: &str,
        ttl: chrono::Duration,
        fetch: impl FnOnce() -> Fut,
    ) -> AppResult<(Value, bool)>
    where
        T: Serialize,
        Fut: Future<Output = AppResult<T>>,
    {
        let lang = self.ctx.lang();
        let db = self.ctx.app_sqlite().ok();
        let hit = match db {
            Some(db) => db::cache_get(db, key, &lang).await.unwrap_or_else(|e| {
                tracing::debug!(error = %e, "market cache read failed");
                None
            }),
            None => None,
        };
        if let Some(c) = &hit
            && c.fresh
        {
            return Ok((c.body.clone(), false));
        }
        match fetch().await {
            Ok(v) => {
                let body = serde_json::to_value(v)?;
                if let Some(db) = db
                    && let Err(e) = db::cache_put(db, key, &lang, &body, ttl).await
                {
                    tracing::warn!(error = %e, "market cache write failed");
                }
                Ok((body, false))
            }
            Err(e @ AppError::Unavailable(_)) => match hit {
                Some(c) => Ok((c.body, true)),
                None => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    pub async fn detail(&self, sku_id: &str) -> AppResult<(SkuDetail, Value, bool)> {
        check_sku_id(sku_id)?;
        let t = self.tting();
        let lang = self.ctx.lang();
        let (body, offline) = self
            .cached(&format!("sku:{sku_id}"), DETAIL_TTL, || async move {
                t.sku(sku_id, &lang).await
            })
            .await?;
        let d: SkuDetail = serde_json::from_value(body.clone())?;
        Ok((d, body, offline))
    }

    pub fn notice(&self, level: NoticeLevel, key: &str, vars: Value) {
        self.ctx.events.notice(
            level,
            key,
            vars,
            Some(json!({"screen": "market", "tab": "mine"})),
        );
    }
}

fn check_sku_id(id: &str) -> AppResult<()> {
    let ok = id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid(format!("bad sku id: {id}"))
            .with_key("server.error.market_sku_not_found", Default::default()))
    }
}

/// 1회 사용(횟수 판매) · 바로 사용(무제한). tting 판매 형태 `RUN_PACK` · `UNLIMITED`.
pub fn run_kind(d: &SkuDetail) -> &'static str {
    if d.sale_mode.as_deref() == Some("RUN_PACK") {
        "once"
    } else {
        "direct"
    }
}

#[derive(Debug, Deserialize)]
struct SkuArgs {
    sku_id: String,
}

#[derive(Debug, Deserialize)]
struct RunArgs {
    sku_id: String,
    workflow_id: Option<String>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Debug, Deserialize)]
struct RunsArgs {
    limit: Option<i64>,
}

/// 지금 도는 Marketplace 실행 (heading 「진행 중인 작업」): `{ id, sku_id, name, at }`.
pub async fn running(ctx: &Arc<Ctx>) -> AppResult<Vec<Value>> {
    let runs = db::runs(ctx.app_sqlite()?, true, RUNNING_LIMIT).await?;
    Ok(runs
        .iter()
        .map(|r| json!({"id": r.id, "sku_id": r.sku_id, "name": r.name, "at": r.started_at.unwrap_or(r.created_at)}))
        .collect())
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let m = Market { ctx };
    let mut r = Rpc::new();
    r.handle(
        &m,
        "market.home",
        |m, _: NoArgs| async move { home(&m).await },
    );
    r.handle(&m, "market.search", |m, q: SearchQuery| async move {
        search(&m, q).await
    });
    r.handle(&m, "market.detail", |m, a: SkuArgs| async move {
        detail(&m, &a.sku_id).await
    });
    r.handle(&m, "market.run", |m, a: RunArgs| async move {
        runs::start(&m, &a.sku_id, a.workflow_id, a.confirm).await
    });
    r.handle(&m, "market.runs", |m, a: RunsArgs| async move {
        let items = db::runs(
            m.ctx.app_sqlite()?,
            false,
            a.limit.unwrap_or(50).clamp(1, 200),
        )
        .await?;
        Ok(json!({ "items": items }))
    });
    r
}

async fn home(m: &Market) -> AppResult<Value> {
    let t = m.tting();
    let lang = m.ctx.lang();
    let (body, offline) = m
        .cached("home", LIST_TTL, || async move { t.home(&lang).await })
        .await?;
    Ok(json!({
        "sections": body["sections"],
        "categories": body["categories"],
        "offline": offline,
        "signed_in": tting_task_manager_tting::signed_in(&m.ctx).await,
    }))
}

async fn search(m: &Market, q: SearchQuery) -> AppResult<Value> {
    let key = format!(
        "search:{}",
        tting_task_manager_base::hash::sha256_hex(serde_json::to_string(&q)?)
    );
    let t = m.tting();
    let lang = m.ctx.lang();
    let (body, offline) = m
        .cached(&key, LIST_TTL, || async move { t.search(&q, &lang).await })
        .await?;
    Ok(json!({
        "items": body["items"],
        "next_cursor": body["nextCursor"],
        "categories": body["categories"],
        "offline": offline,
    }))
}

async fn detail(m: &Market, sku_id: &str) -> AppResult<Value> {
    let (d, body, offline) = m.detail(sku_id).await?;
    Ok(json!({
        "sku": body,
        "requirements": d.requirements,
        "cloud_runnable": d.cloud_runnable(),
        "run_kind": run_kind(&d),
        "web_url": paths::web_listing(&d.sku_id),
        "offline": offline,
        "signed_in": tting_task_manager_tting::signed_in(&m.ctx).await,
        "cloud_runs": m.ctx.config().tting.cloud_runs,
    }))
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    let m = Market { ctx };
    tting_task_manager_runtime::every("market.runs", POLL_EVERY, move || {
        let m = m.clone();
        async move { runs::poll_once(&m).await.map(|_| ()) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sku_ids() {
        assert!(check_sku_id("01a1ebf9-35c0-765c-bdfa-d4c7bf2e0f02").is_ok());
        assert!(check_sku_id("../../v1/auth/me").is_err());
    }
}
