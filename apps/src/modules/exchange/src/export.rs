//! 내보내기: 묶음 파일 하나로, 또는 응답에 실어 한 쪽씩.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use tting_os_base::time::local;
use tting_os_base::{AppError, AppResult, VERSION as APP_VERSION};
use tting_os_runtime::Ctx;
use tting_os_transfer::{Batch, FORMAT, Kind, Page, VERSION};

use crate::{bundle, memory};

/// 응답 한 쪽의 바이트 수. MCP 클라이언트가 자르지 않고 모델에 넘기는 크기 안쪽이다.
const INLINE_BUDGET: usize = 40_000;
const FILE_BUDGET: usize = 4_000_000;

async fn page(ctx: &Arc<Ctx>, kind: Kind, after: Option<String>, budget: usize) -> AppResult<Page> {
    let c = ctx.clone();
    if matches!(kind, Kind::GraphNode | Kind::GraphEdge) && after.is_none() {
        // 앱이 막 켜졌으면 그래프가 아직 vault 를 따라오지 못했다. 바뀐 것이 없으면 바로 끝난다
        tting_os_knowledge::run_kg_sync(ctx, false, false).await?;
    }
    match kind {
        Kind::Task | Kind::Chat | Kind::Run | Kind::File => {
            ctx.app_sqlite()?
                .read(move |db| {
                    let after = after.as_deref();
                    match kind {
                        Kind::Task => tting_os_app::transfer::page(db, after, budget),
                        Kind::Chat => tting_os_chat::transfer::page(db, after, budget),
                        Kind::Run => tting_os_runs::transfer::page(db, after, budget),
                        _ => tting_os_chat::transfer::files_page(&c, db, after, budget),
                    }
                })
                .await
        }
        Kind::Knowledge | Kind::KnowledgeJudgment | Kind::KnowledgeConflict => {
            ctx.app_sqlite()?
                .read(move |db| {
                    tting_os_knowledge::transfer::page(db, kind, after.as_deref(), budget)
                })
                .await
        }
        Kind::Memory | Kind::MemoryLink | Kind::MemoryActivity => {
            let args = json!({"record": kind, "after": after, "budget": budget});
            let v = memory(ctx).call(None, "memory.export_page", args).await?;
            Ok(serde_json::from_value(v)?)
        }
        Kind::VaultDoc | Kind::GraphNode | Kind::GraphEdge | Kind::Note => {
            tokio::task::spawn_blocking(move || {
                let after = after.as_deref();
                match kind {
                    Kind::VaultDoc => tting_os_vault::transfer::page(&c, after, budget),
                    Kind::Note => tting_os_note::transfer::page(&c, after, budget),
                    _ => tting_os_knowledge::transfer::graph_page(&c, kind, after, budget),
                }
            })
            .await
            .map_err(AppError::internal)?
        }
    }
}

/// 한 쪽. `cursor` 는 `<종류>|<자리>`.
pub(crate) async fn inline(
    ctx: &Arc<Ctx>,
    kinds: &[Kind],
    cursor: Option<&str>,
) -> AppResult<Value> {
    let (start, mut after) = match cursor {
        None => (0, None),
        Some(c) => {
            let (name, at) = c
                .split_once('|')
                .ok_or_else(|| AppError::invalid("invalid cursor"))?;
            let i = kinds
                .iter()
                .position(|k| k.name() == name)
                .ok_or_else(|| AppError::invalid("the cursor belongs to other sections"))?;
            (i, (!at.is_empty()).then(|| at.to_string()))
        }
    };
    let mut records = Vec::new();
    let mut room = INLINE_BUDGET;
    let mut next = None;
    for (i, &k) in kinds.iter().enumerate().skip(start) {
        let p = page(ctx, k, after.take(), room).await?;
        room = room.saturating_sub(p.records.iter().map(|r| r.to_string().len()).sum());
        records.extend(p.records);
        if let Some(at) = p.next {
            next = Some(format!("{}|{at}", k.name()));
            break;
        }
        if room == 0 {
            next = kinds.get(i + 1).map(|k| format!("{}|", k.name()));
            break;
        }
    }
    Ok(json!({"format": FORMAT, "version": VERSION, "records": records, "next_cursor": next}))
}

/// `data/exports/tting-os-<날짜>-<시각>.tar.gz`.
pub(crate) async fn to_file(ctx: &Arc<Ctx>, kinds: &[Kind]) -> AppResult<Value> {
    let scratch = bundle::Scratch::new(&ctx.paths.data_dir())?;
    let mut batch = Batch::open(scratch.path());
    std::fs::create_dir_all(scratch.path().join("records")).map_err(AppError::internal)?;
    let mut counts = Map::new();
    let mut lost = Vec::new();
    for &k in kinds {
        let (mut after, mut n) = (None, 0);
        loop {
            let p = page(ctx, k, after, FILE_BUDGET).await?;
            for mut r in p.records {
                carry(k, &mut r, scratch.path(), &mut lost)?;
                batch.append(k, &r)?;
                n += 1;
            }
            after = p.next;
            if after.is_none() {
                break;
            }
        }
        counts.insert(k.name().into(), json!(n));
    }
    batch.flush()?;
    let now = chrono::Utc::now();
    let manifest = json!({
        "format": FORMAT, "version": VERSION, "app": {"name": "tting-os", "version": APP_VERSION},
        "exported_at": now, "counts": counts,
    });
    let name = format!(
        "tting-os-{}.{}",
        local(now).format("%Y%m%d-%H%M%S"),
        bundle::EXT
    );
    let dest = ctx.paths.data_dir().join("exports").join(name);
    let bytes = tokio::task::spawn_blocking(move || {
        let size = bundle::pack(scratch.path(), &manifest, &dest)?;
        Ok::<_, AppError>((dest, size))
    })
    .await
    .map_err(AppError::internal)??;
    Ok(json!({"path": bytes.0, "bytes": bytes.1, "counts": counts, "missing_files": lost}))
}

/// 첨부 · 그림의 내용을 묶음 `files/` 로 옮기고 `path` 를 묶음 안 경로로 바꾼다.
fn carry(kind: Kind, r: &mut Value, dir: &Path, lost: &mut Vec<String>) -> AppResult<()> {
    let mut copy = |v: &mut Value, rel: String| -> AppResult<()> {
        let from = v["path"].as_str().unwrap_or_default().to_string();
        let to = dir.join(&rel);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d).map_err(AppError::internal)?;
        }
        match std::fs::copy(&from, &to) {
            Ok(_) => v["path"] = json!(rel),
            Err(e) => {
                tracing::warn!(error = %e, "file left out of the export");
                lost.push(from);
            }
        }
        Ok(())
    };
    let file = |v: &Value| {
        let p = v["path"].as_str().unwrap_or_default();
        let name = Path::new(p).file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    match kind {
        Kind::File => {
            let rel = format!("files/{}/{}", r["id"].as_str().unwrap_or_default(), file(r));
            copy(r, rel)
        }
        Kind::Note => {
            let page = r["path"].as_str().unwrap_or_default().to_string();
            let images = r.get_mut("images").and_then(Value::as_array_mut);
            for i in images.into_iter().flatten() {
                let rel = format!("files/note/{page}/{}", file(i));
                copy(i, rel)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
