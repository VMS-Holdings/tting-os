//! memory.sqlite 저장소 · 관계 계약 · 읽기 전용 Memory MCP.
//!
//! memory DB 의 표는 이 크레이트만 SQL 을 쓴다 (collect · enrich 는 여기 `pub` 함수를 부른다).
//! 원문·활동 삭제 메서드는 두지 않는다 (append-only, 시험이 소스를 훑어 막는다).

pub mod items;
pub mod notices;
pub mod ops;
mod origin;
pub mod people;
pub mod query;
mod rel;
mod tools;
mod transfer;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use tting_task_manager_base::time::parse_day;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use rel::check_rel;
pub use tools::memory_tools;

const SUBS_LIMIT_DEFAULT: i64 = 100;
const SUBS_LIMIT_MAX: i64 = 500;
const MAILS_DEFAULT: i64 = 50;
const MAILS_MAX: i64 = 200;
/// 한 번에 읽는 사람 링크 행 수 (Slack 이 많은 날도 화면이 버티게).
const CONNECTIONS_LIMIT: i64 = 5000;
const EVENTS_LIMIT: i64 = 500;

/// 루프가 새 회차를 시작하기 전에 부른다.
pub async fn boot(ctx: &Ctx) {
    let closed = async { ops::close_cut_off_runs(ctx.memory_sqlite()?).await };
    match closed.await {
        Ok(0) => {}
        Ok(runs) => tracing::info!(
            runs,
            "collect and enrich runs cut off by a restart are closed"
        ),
        Err(e) => tracing::warn!(error = %e, "runs cut off by a restart not closed"),
    }
}

#[derive(Deserialize)]
struct SubsArgs {
    source: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct RangeArgs {
    from: String,
    to: String,
}

/// RFC3339 시각 `[from, to)`.
#[derive(Deserialize)]
struct EventsArgs {
    from: DateTime<Utc>,
    to: DateTime<Utc>,
}

#[derive(Deserialize)]
struct MailsArgs {
    q: Option<String>,
    /// 제목 · 보낸 사람에서만 찾는다.
    #[serde(default)]
    heads: bool,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct MailArgs {
    id: String,
}

/// memory 쪽 RPC. `memory.collect_now` 는 collect, `memory.enrich_now` 는 enrich 가 낸다.
pub fn memory_rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "memory.status", |c, _: NoArgs| async move {
        ops::status_snapshot(c.memory_sqlite()?).await
    });
    r.handle(&ctx, "memory.collecting", |c, _: NoArgs| async move {
        Ok(json!({"items": ops::collecting(c.memory_sqlite()?).await?}))
    });
    r.handle(&ctx, "memory.subscriptions", |c, a: SubsArgs| async move {
        let limit = a
            .limit
            .unwrap_or(SUBS_LIMIT_DEFAULT)
            .clamp(1, SUBS_LIMIT_MAX);
        let rows = ops::list_subscriptions(c.memory_sqlite()?, a.source.as_deref(), limit).await?;
        Ok(json!({"items": rows}))
    });
    r.handle(&ctx, "memory.connections", |c, a: RangeArgs| async move {
        let (from, to) = (parse_day(&a.from)?, parse_day(&a.to)?);
        let items = query::connections(c.memory_sqlite()?, from, to, CONNECTIONS_LIMIT).await?;
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "memory.events", |c, a: EventsArgs| async move {
        let items = query::events_between(c.memory_sqlite()?, a.from, a.to, EVENTS_LIMIT).await?;
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "memory.mails", |c, a: MailsArgs| async move {
        let limit = a.limit.unwrap_or(MAILS_DEFAULT).clamp(1, MAILS_MAX);
        let items =
            query::received_mails(c.memory_sqlite()?, a.q.as_deref(), a.heads, limit).await?;
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "memory.mail", |c, a: MailArgs| async move {
        let item = items::get_item(c.memory_sqlite()?, &a.id).await?;
        if item.kind != "mail" {
            return Err(tting_task_manager_base::AppError::not_found(format!(
                "mail {}",
                a.id
            )));
        }
        Ok(item)
    });
    r.handle(
        &ctx,
        "memory.export_page",
        |c, a: transfer::PageArgs| async move { transfer::page(&c, a).await },
    );
    r.handle(
        &ctx,
        "memory.import",
        |c, a: transfer::ImportArgs| async move { transfer::import(&c, a).await },
    );
    r
}

/// `collect_from` 설정값(`YYYY-MM-DD` 또는 RFC3339) → 시각.
pub fn parse_collect_from(s: Option<&str>) -> Option<DateTime<Utc>> {
    let s = s?.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.with_timezone(&Utc));
    }
    tting_task_manager_base::time::parse_day(s)
        .ok()
        .map(|d| tting_task_manager_base::time::day_range(d).0)
}
