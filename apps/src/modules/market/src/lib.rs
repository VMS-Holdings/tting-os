//! Marketplace (03): 상품 캐시 · 검색 · 클라우드 실행. 원격은 `tting` 모듈로만 부른다.

pub mod db;
pub mod runs;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};
use tting_os_tting::port::{SearchQuery, SkuDetail};
use tting_os_tting::{TtingMarket, paths};

const LIST_TTL: chrono::Duration = chrono::Duration::minutes(10);
const DETAIL_TTL: chrono::Duration = chrono::Duration::hours(1);
const POLL_EVERY: Duration = Duration::from_secs(15);

type Source = Arc<dyn Fn(&Arc<Ctx>) -> Arc<dyn TtingMarket> + Send + Sync>;

#[derive(Clone)]
pub struct Market {
    pub ctx: Arc<Ctx>,
    source: Source,
}

impl Market {
    pub fn live(ctx: Arc<Ctx>) -> Self {
        Self {
            ctx,
            source: Arc::new(tting_os_tting::live),
        }
    }

    pub fn with(ctx: Arc<Ctx>, tting: Arc<dyn TtingMarket>) -> Self {
        Self {
            ctx,
            source: Arc::new(move |_| tting.clone()),
        }
    }

    pub fn tting(&self) -> Arc<dyn TtingMarket> {
        (self.source)(&self.ctx)
    }

    pub fn lang(&self) -> String {
        self.ctx.lang()
    }

    /// 신선하면 캐시, 아니면 받아서 캐시. tting 에 닿지 못하면 지난 결과에 `offline` 을 붙인다 (03 §3-3).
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
        let lang = self.lang();
        let db = self.ctx.app_db.as_ref();
        let hit = match db {
            Some(db) => db::cache_get(db, key, &lang).await.ok().flatten(),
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
        let lang = self.lang();
        let (body, offline) = self
            .cached(&format!("sku:{sku_id}"), DETAIL_TTL, || async move {
                t.sku(sku_id, &lang).await
            })
            .await?;
        let d: SkuDetail = serde_json::from_value(body.clone())?;
        Ok((d, body, offline))
    }

    pub fn notice(&self, key: &str, vars: Value, level: &str) {
        let v: tting_os_i18n::Vars = vars
            .as_object()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        self.ctx.events.emit(
            "notice",
            json!({"key": key, "vars": vars, "text": self.ctx.t(key, &v), "level": level, "route": {"screen": "market", "tab": "mine"}}),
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

/// 1회 사용(횟수 판매) · 바로 사용(무제한). tting 판매 형태 `RUN_PACK` · `UNLIMITED` (03 §2).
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

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    rpc_for(Market::live(ctx))
}

/// `market.home` · `search` · `detail` · `run` · `runs`.
pub fn rpc_for(m: Market) -> Rpc {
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
        let items = db::runs(m.ctx.app()?, false, a.limit.unwrap_or(50).clamp(1, 200)).await?;
        Ok(json!({ "items": items }))
    });
    r
}

async fn home(m: &Market) -> AppResult<Value> {
    let t = m.tting();
    let lang = m.lang();
    let (body, offline) = m
        .cached("home", LIST_TTL, || async move { t.home(&lang).await })
        .await?;
    Ok(json!({
        "sections": body["sections"],
        "categories": body["categories"],
        "offline": offline,
        "signed_in": tting_os_tting::signed_in(&m.ctx).await,
    }))
}

async fn search(m: &Market, q: SearchQuery) -> AppResult<Value> {
    let key = format!(
        "search:{}",
        tting_os_base::hash::sha256_hex(serde_json::to_string(&q)?)
    );
    let t = m.tting();
    let lang = m.lang();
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
    let requirements: Vec<Value> = d
        .requirements
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut v = serde_json::to_value(r).unwrap_or_default();
            v["key"] = r.key(i).into();
            v
        })
        .collect();
    Ok(json!({
        "sku": body,
        "requirements": requirements,
        "cloud_runnable": d.cloud_runnable(),
        "run_kind": run_kind(&d),
        "web_url": paths::web_listing(&d.sku_id),
        "offline": offline,
        "signed_in": tting_os_tting::signed_in(&m.ctx).await,
        "cloud_runs": m.ctx.config().tting.cloud_runs,
    }))
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    if std::env::var("TTING_OS_NO_LOOPS").is_ok() {
        return;
    }
    let m = Market::live(ctx);
    tting_os_runtime::every("market-runs", POLL_EVERY, move || {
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
