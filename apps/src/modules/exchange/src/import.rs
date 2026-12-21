//! 가져오기: 형식 검사 → app.sqlite → memory.sqlite → vault · 그래프 → 지식 → 노트.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{Batch, Kind, Mode, Tally, import_list, import_rows, trying};

use crate::bundle;

pub(crate) enum Input {
    /// 묶음 · JSONL · 풀어 둔 폴더.
    Path(PathBuf),
    Records(Vec<Value>),
}

pub(crate) struct Req {
    pub input: Input,
    pub kinds: Vec<Kind>,
    pub mode: Mode,
    pub dry_run: bool,
}

pub(crate) async fn run(ctx: &Arc<Ctx>, req: Req) -> AppResult<Tally> {
    let Req {
        input,
        kinds,
        mode,
        dry_run,
    } = req;
    let scratch = Arc::new(bundle::Scratch::new(&ctx.paths.data_dir())?);
    let s = scratch.clone();
    let (mut tally, files) = tokio::task::spawn_blocking(move || {
        let mut all = Batch::open(s.path());
        let mut tally = Tally::default();
        let files = match input {
            Input::Path(p) => bundle::read(&p, &mut all, &mut tally)?,
            Input::Records(list) => {
                for (i, v) in list.into_iter().enumerate() {
                    all.take(&format!("records[{i}]"), v, &mut tally)?;
                }
                s.path().to_path_buf()
            }
        };
        all.flush()?;
        // 고르지 않은 종류는 지워 아래 단계가 보지 않게 한다
        for k in Kind::ALL.into_iter().filter(|k| !kinds.contains(k)) {
            all.forget(k)?;
        }
        Ok::<_, AppError>((tally, files))
    })
    .await
    .map_err(AppError::internal)??;

    let dir = scratch.path().to_path_buf();
    let batch = || Batch::open(&dir);
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let backup = ctx
        .paths
        .backup_dir()
        .join(format!("before-import-{stamp}"));
    let keep = mode == Mode::Overwrite && !dry_run;

    if keep {
        ctx.app_sqlite()?
            .backup_to(backup.join("app.sqlite"))
            .await?;
    }
    tally.merge(work(ctx, &dir, files.clone(), mode, dry_run).await?);

    let has = |list: &[Kind]| list.iter().any(|k| batch().has(*k));
    if has(&[Kind::Memory, Kind::MemoryLink, Kind::MemoryActivity]) {
        let args = json!({
            "dir": dir, "mode": mode, "dry_run": dry_run,
            "backup": keep.then(|| backup.join("memory.sqlite")),
        });
        let v = ctx.call_rpc("memory.import", args).await?;
        tally.merge(serde_json::from_value(v)?);
    }

    let (c, d, b) = (ctx.clone(), dir.clone(), backup.clone());
    let docs = tokio::task::spawn_blocking(move || {
        let batch = Batch::open(&d);
        let mut t = tting_task_manager_vault::transfer::import(&c, &batch, mode, dry_run, &b)?;
        t.merge(tting_task_manager_knowledge::transfer::import_graph(
            &c, &batch, dry_run,
        )?);
        Ok::<_, AppError>(t)
    })
    .await
    .map_err(AppError::internal)??;
    tally.merge(docs);

    if has(&[
        Kind::Knowledge,
        Kind::KnowledgeJudgment,
        Kind::KnowledgeConflict,
    ]) {
        tally.merge(knowledge(ctx, &dir, mode, dry_run).await?);
    }
    if has(&[Kind::Note]) {
        // 그림은 첨부와 같은 폴더에서 찾는다
        let (c, d) = (ctx.clone(), dir.clone());
        let t = tokio::task::spawn_blocking(move || {
            tting_task_manager_note::transfer::import(
                &c,
                &Batch::open(&d),
                &files,
                mode,
                dry_run,
                &backup,
            )
        })
        .await
        .map_err(AppError::internal)??;
        tally.merge(t);
    }
    if !dry_run
        && has(&[
            Kind::VaultDoc,
            Kind::GraphNode,
            Kind::GraphEdge,
            Kind::Knowledge,
        ])
        && let Err(e) = tting_task_manager_knowledge::run_kg_sync(ctx, false, false).await
    {
        // 그래프는 15초마다 도는 적재가 다시 만든다
        tracing::warn!(error = %e, "graph not rebuilt after import");
    }
    Ok(tally)
}

/// 할 일 · 폴더 · 대화 · Run · 결과물 코멘트 · 첨부를 한 트랜잭션에 넣는다.
async fn work(
    ctx: &Arc<Ctx>,
    dir: &std::path::Path,
    files: PathBuf,
    mode: Mode,
    dry_run: bool,
) -> AppResult<Tally> {
    let (c, dir) = (ctx.clone(), dir.to_path_buf());
    let workspace = ctx.config().default_workspace().to_string();
    let (tally, used) = ctx
        .app_sqlite()?
        .write(move |tx| {
            trying(tx, dry_run, || {
                let b = Batch::open(&dir);
                let mut t = Tally::default();
                let mut used = BTreeSet::new();
                b.each(Kind::Task, |v| {
                    tting_task_manager_app::transfer::pair(tx, &v)
                })?;
                import_rows(tx, &b, Kind::Task, &mut t, |v| {
                    used.extend(v["workspace"].as_str().map(str::to_string));
                    tting_task_manager_app::transfer::import(tx, v, mode, &workspace)
                })?;
                let mut folders = Vec::new();
                b.each(Kind::Folder, |v| {
                    folders.push(v);
                    Ok(())
                })?;
                let folders = tting_task_manager_app::folders::transfer::parents_first(folders);
                import_list(tx, &folders, Kind::Folder, &mut t, |v| {
                    used.extend(v["workspace"].as_str().map(str::to_string));
                    tting_task_manager_app::folders::transfer::import(tx, v, mode, &workspace)
                })?;
                import_rows(tx, &b, Kind::Chat, &mut t, |v| {
                    used.extend(v["workspace"].as_str().map(str::to_string));
                    tting_task_manager_chat::transfer::import(tx, v, mode)
                })?;
                import_rows(tx, &b, Kind::Run, &mut t, |v| {
                    tting_task_manager_runs::transfer::import(tx, v, mode)
                })?;
                import_rows(tx, &b, Kind::PreviewComment, &mut t, |v| {
                    tting_task_manager_runs::transfer::import_comment(tx, v, mode)
                })?;
                import_rows(tx, &b, Kind::File, &mut t, |v| {
                    tting_task_manager_chat::transfer::import_file(&c, tx, &files, v, dry_run)
                })?;
                Ok((t, used))
            })
        })
        .await?;
    if dry_run || tally.counts.is_empty() {
        return Ok(tally);
    }
    let used: Vec<String> = used.into_iter().collect();
    tting_task_manager_runs::ensure_workspaces(ctx, &used)?;
    for s in [
        "tasks", "memos", "chat", "runs", "previews", "files", "folders",
    ] {
        ctx.events.changed(s);
    }
    Ok(tally)
}

async fn knowledge(
    ctx: &Arc<Ctx>,
    dir: &std::path::Path,
    mode: Mode,
    dry_run: bool,
) -> AppResult<Tally> {
    use tting_task_manager_knowledge::transfer as k;
    let (c, dir) = (ctx.clone(), dir.to_path_buf());
    let (mut tally, confirmed) = ctx
        .app_sqlite()?
        .write(move |tx| {
            trying(tx, dry_run, || {
                let b = Batch::open(&dir);
                let mut t = Tally::default();
                let vaults = k::vaults(&c, &b)?;
                let mut confirmed = Vec::new();
                import_rows(tx, &b, Kind::Knowledge, &mut t, |v| {
                    k::import(&c, tx, v, mode, &vaults, &mut confirmed)
                })?;
                import_rows(tx, &b, Kind::KnowledgeJudgment, &mut t, |v| {
                    k::import_judgment(tx, v)
                })?;
                import_rows(tx, &b, Kind::KnowledgeConflict, &mut t, |v| {
                    k::import_conflict(tx, v)
                })?;
                Ok((t, confirmed))
            })
        })
        .await?;
    if !dry_run {
        k::confirm(ctx, &confirmed, &mut tally).await?;
        ctx.events.changed("knowledge");
    }
    Ok(tally)
}
