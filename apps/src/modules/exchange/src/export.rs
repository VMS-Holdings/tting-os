//! 내보내기: 날짜별 데이터 폴더로, 또는 응답에 실어 한 쪽씩.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::{Map, Value, json};
use tting_task_manager_base::time::{TZ_NAME, local};
use tting_task_manager_base::{AppError, AppResult, VERSION as APP_VERSION};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::dated::{
    GUIDE, GUIDE_FILE, MANIFEST_FILE, SCHEMA_FILE, SCHEMA_TEXT, UNDATED, day_of,
};
use tting_task_manager_transfer::{FORMAT, Kind, Page, RECORDS, VERSION};

/// 응답 한 쪽의 바이트 수. MCP 클라이언트가 자르지 않고 모델에 넘기는 크기 안쪽이다.
const INLINE_BUDGET: usize = 40_000;
const FILE_BUDGET: usize = 4_000_000;

async fn page(ctx: &Arc<Ctx>, kind: Kind, after: Option<String>, budget: usize) -> AppResult<Page> {
    let c = ctx.clone();
    if matches!(kind, Kind::GraphNode | Kind::GraphEdge) && after.is_none() {
        // 앱이 막 켜졌으면 그래프가 아직 vault 를 따라오지 못했다. 바뀐 것이 없으면 바로 끝난다
        tting_task_manager_knowledge::run_kg_sync(ctx, false, false).await?;
    }
    match kind {
        Kind::Task | Kind::Folder | Kind::Chat | Kind::Run | Kind::PreviewComment | Kind::File => {
            ctx.app_sqlite()?
                .read(move |db| {
                    let after = after.as_deref();
                    match kind {
                        Kind::Task => tting_task_manager_app::transfer::page(db, after, budget),
                        Kind::Folder => {
                            tting_task_manager_app::folders::transfer::page(db, after, budget)
                        }
                        Kind::Chat => tting_task_manager_chat::transfer::page(db, after, budget),
                        Kind::Run => tting_task_manager_runs::transfer::page(db, after, budget),
                        Kind::PreviewComment => {
                            tting_task_manager_runs::transfer::comments_page(db, after, budget)
                        }
                        _ => tting_task_manager_chat::transfer::files_page(&c, db, after, budget),
                    }
                })
                .await
        }
        Kind::Knowledge | Kind::KnowledgeJudgment | Kind::KnowledgeConflict => {
            ctx.app_sqlite()?
                .read(move |db| {
                    tting_task_manager_knowledge::transfer::page(db, kind, after.as_deref(), budget)
                })
                .await
        }
        Kind::Memory | Kind::MemoryLink | Kind::MemoryActivity => {
            let args = json!({"record": kind, "after": after, "budget": budget});
            let v = ctx.call_rpc("memory.export_page", args).await?;
            Ok(serde_json::from_value(v)?)
        }
        Kind::VaultDoc | Kind::GraphNode | Kind::GraphEdge | Kind::Note => {
            tokio::task::spawn_blocking(move || {
                let after = after.as_deref();
                match kind {
                    Kind::VaultDoc => tting_task_manager_vault::transfer::page(&c, after, budget),
                    Kind::Note => tting_task_manager_note::transfer::page(&c, after, budget),
                    _ => {
                        tting_task_manager_knowledge::transfer::graph_page(&c, kind, after, budget)
                    }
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

/// 내보낼 날짜. 둘 다 그 날을 넣는다. 하나라도 있으면 날짜 없는 레코드는 빠진다.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Range {
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

impl Range {
    fn whole(&self) -> bool {
        self.from.is_none() && self.until.is_none()
    }

    fn keeps(&self, day: Option<NaiveDate>) -> bool {
        match day {
            None => self.whole(),
            Some(d) => self.from.is_none_or(|f| d >= f) && self.until.is_none_or(|u| d <= u),
        }
    }
}

/// 날짜 폴더마다 종류별 파일. 열린 파일이 많아지면 닫았다가 이어 쓴다.
struct Days {
    root: PathBuf,
    open: HashMap<(String, Kind), BufWriter<File>>,
}

const OPEN_MAX: usize = 128;

impl Days {
    fn write(&mut self, day: &str, kind: Kind, r: &Value) -> AppResult<()> {
        let key = (day.to_string(), kind);
        if !self.open.contains_key(&key) {
            if self.open.len() >= OPEN_MAX {
                self.close()?;
            }
            let dir = self.root.join(RECORDS).join(day);
            std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
            let f = File::options()
                .create(true)
                .append(true)
                .open(dir.join(format!("{}.jsonl", kind.name())))
                .map_err(AppError::internal)?;
            self.open.insert(key.clone(), BufWriter::new(f));
        }
        let w = self
            .open
            .get_mut(&key)
            .ok_or_else(|| AppError::internal("day file"))?;
        writeln!(w, "{r}").map_err(AppError::internal)
    }

    fn close(&mut self) -> AppResult<()> {
        for (_, mut w) in self.open.drain() {
            w.flush().map_err(AppError::internal)?;
        }
        Ok(())
    }
}

/// `<parent>/tting-task-manager-<날짜>-<시각>/`: 설명서 · 스키마 · `manifest.json` · `records/<날짜>/` · `files/`.
/// 다 쓰기 전에는 `.part` 이름이라 반쯤 쓴 폴더를 가져오는 일이 없다.
pub(crate) async fn to_folder(
    ctx: &Arc<Ctx>,
    kinds: &[Kind],
    range: Range,
    parent: Option<PathBuf>,
) -> AppResult<Value> {
    let now = chrono::Utc::now();
    let parent = parent.unwrap_or_else(|| ctx.paths.data_dir().join("exports"));
    let name = format!("tting-task-manager-{}", local(now).format("%Y%m%d-%H%M%S"));
    let dest = parent.join(&name);
    if dest.exists() {
        return Err(AppError::conflict(format!(
            "{} already exists",
            dest.display()
        )));
    }
    let part = parent.join(format!("{name}.part"));
    std::fs::create_dir_all(part.join(RECORDS)).map_err(AppError::internal)?;
    let written = fill(ctx, kinds, range, &part).await;
    let (counts, days, lost) = match written {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&part);
            return Err(e);
        }
    };
    let total: usize = days.values().sum();
    let manifest = json!({
        "format": FORMAT, "version": VERSION, "timezone": TZ_NAME,
        "app": {"name": "tting-task-manager", "version": APP_VERSION},
        "exported_at": now,
        "range": {"from": range.from, "until": range.until},
        "sections": kinds.iter().map(|k| k.section()).collect::<BTreeSet<_>>(),
        "counts": counts, "days": days,
    });
    write_guide(&part)?;
    std::fs::write(part.join(MANIFEST_FILE), format!("{manifest:#}\n"))
        .map_err(AppError::internal)?;
    std::fs::rename(&part, &dest).map_err(AppError::internal)?;
    Ok(json!({
        "path": dest, "exported_at": now, "records": total, "days": days.len(),
        "counts": counts, "missing_files": lost,
    }))
}

type Filled = (Map<String, Value>, BTreeMap<String, usize>, Vec<String>);

async fn fill(ctx: &Arc<Ctx>, kinds: &[Kind], range: Range, dir: &Path) -> AppResult<Filled> {
    let mut out = Days {
        root: dir.to_path_buf(),
        open: HashMap::new(),
    };
    let mut counts = Map::new();
    let mut days: BTreeMap<String, usize> = BTreeMap::new();
    let mut lost = Vec::new();
    for &k in kinds {
        let (mut after, mut n) = (None, 0);
        loop {
            let p = page(ctx, k, after, FILE_BUDGET).await?;
            for mut r in p.records {
                let day = day_of(k, &r);
                if !range.keeps(day) {
                    continue;
                }
                carry(k, &mut r, dir, &mut lost)?;
                let folder = day.map_or_else(|| UNDATED.to_string(), |d| d.to_string());
                out.write(&folder, k, &r)?;
                *days.entry(folder).or_default() += 1;
                n += 1;
            }
            after = p.next;
            if after.is_none() {
                break;
            }
        }
        if n > 0 {
            counts.insert(k.name().into(), json!(n));
        }
    }
    out.close()?;
    Ok((counts, days, lost))
}

/// 설명서와 스키마. 가져올 폴더를 만들 때도 쓴다.
pub(crate) fn write_guide(dir: &Path) -> AppResult<()> {
    std::fs::write(dir.join(GUIDE_FILE), GUIDE).map_err(AppError::internal)?;
    std::fs::write(dir.join(SCHEMA_FILE), SCHEMA_TEXT).map_err(AppError::internal)
}

/// AI 가 다른 자료를 바꿔 넣을 폴더. 이미 있는 `manifest.json` 과 `records/` 는 건드리지 않는다.
pub(crate) fn prepare(dir: &Path) -> AppResult<Value> {
    if !dir.is_absolute() {
        return Err(AppError::invalid("`dir` must be an absolute path"));
    }
    std::fs::create_dir_all(dir.join(RECORDS)).map_err(AppError::internal)?;
    write_guide(dir)?;
    let manifest = dir.join(MANIFEST_FILE);
    if !manifest.exists() {
        let m = json!({"format": FORMAT, "version": VERSION, "timezone": TZ_NAME, "made_by": ""});
        std::fs::write(&manifest, format!("{m:#}\n")).map_err(AppError::internal)?;
    }
    Ok(json!({
        "path": dir,
        "files": [GUIDE_FILE, SCHEMA_FILE, MANIFEST_FILE, format!("{RECORDS}/")],
        "next": "Read README.md. Write a conversion script in this folder that fills records/<YYYY-MM-DD>/<record>.jsonl, run it, then call import_data with this path and dry_run: true.",
    }))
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
