//! 로컬 vault(`~/.tting/vault/{name}`) · OKF v0.2 검사 · 목차 (b03). 원격 저장 · 보관 기간 정리는 없다.

pub mod export;
pub mod fm;
pub mod index_json;
pub mod okf;
mod rpc;
pub mod write;

use std::path::Path;
use std::sync::Arc;

use chrono::{FixedOffset, NaiveDate, Utc};

use tting_os_base::{AppError, AppResult};

use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

pub use export::{Export, ExportBundle, ExportEdge, ExportNode, export_vaults};

fn kst() -> FixedOffset {
    FixedOffset::east_opt(9 * 3600).expect("상수 오프셋")
}

/// 지금 (KST, ISO 8601+TZ).
pub fn now_kst() -> String {
    kst_iso(Utc::now())
}

/// 시각 → KST ISO 8601+TZ.
pub fn kst_iso(t: chrono::DateTime<Utc>) -> String {
    t.with_timezone(&kst())
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// 생성 문서 머리말 `generated.by` (`tting-os/<sha10>`).
pub fn generated_by() -> String {
    let h = tting_os_base::hash::sha256_hex(format!("tting-os/{}", env!("CARGO_PKG_VERSION")));
    format!("tting-os/{}", &h[..10])
}

pub fn today() -> NaiveDate {
    tting_os_base::time::today_kst()
}

/// 모든 설정 vault 내보내기 (kg sync 입력).
pub fn export_all(ctx: &Ctx) -> Export {
    let names: Vec<String> = ctx.config().vaults.keys().cloned().collect();
    export_vaults(&ctx.paths.vault_root(), &names)
}

/// vault 하나의 목차·index.json 재생성. (번들 index.md 수, index.json 갱신 여부)
pub fn reindex(vault_root: &Path, name: &str, title: Option<&str>) -> AppResult<(usize, bool)> {
    let vdir = vault_root.join(name);
    std::fs::create_dir_all(&vdir).map_err(AppError::internal)?;
    let mut n = 0;
    for b in okf::vault_bundles(&vdir) {
        n += okf::write_indexes(&vdir, &b).map_err(AppError::internal)?;
    }
    let changed = index_json::write_json(
        &vdir.join("index.json"),
        &index_json::build_vault_index(&vdir, name, title),
    )
    .map_err(AppError::internal)?;
    Ok((n, changed))
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    rpc::build(ctx)
}

/// 앱 MCP(`/mcp`) 도구 — vault 는 도구를 내놓지 않는다.
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

/// vault 는 모두 로컬이라 주기 작업이 없다 (b03 §1-1).
pub fn spawn_loops(_ctx: Arc<Ctx>) {}
