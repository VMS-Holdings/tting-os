//! 노트 페이지 내보내기와 가져오기.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{Batch, Kind, Mode, Outcome, Page, PageBuilder, Tally, newer};
use tting_task_manager_vault::{fm, now_kst, okf};

use crate::pages::{self, set};

/// 그림 `path` 는 이 컴퓨터의 절대 경로다 (묶음을 만들 때 안쪽 경로로 바꾼다).
pub fn page(ctx: &Ctx, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let note = crate::root(ctx);
    let mut paths: Vec<String> = pages::note_stamps(&note)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    paths.sort();
    let mut out = PageBuilder::new(Kind::Note, budget);
    for path in paths {
        if after.is_some_and(|a| path.as_str() <= a) {
            continue;
        }
        let dir = note.join(&path);
        // 하위 페이지만 있는 폴더는 낼 내용이 없다
        if !dir.join(pages::PAGE_FILE).is_file() {
            continue;
        }
        let f = pages::read_page(&dir)?;
        let s = |k: &str| fm::get_str(&f.front, k);
        let images: Vec<Value> = pages::images(&dir)?
            .into_iter()
            .map(|p| json!({"name": p.file_name().map(|n| n.to_string_lossy()), "path": p}))
            .collect();
        let go_on = out.push(json!({
            "path": path, "title": s("title").unwrap_or_else(|| okf::file_name(&path).to_string()),
            "icon": s("icon"), "order": fm::get(&f.front, "order").and_then(|o| o.as_i64()), "body": f.body.trim_start_matches('\n'),
            "images": images, "created": time(s("created")), "updated": time(s("updated")),
        }));
        if !go_on {
            return Ok(out.finish(Some(path)));
        }
    }
    Ok(out.finish(None))
}

fn time(s: Option<String>) -> Option<DateTime<Utc>> {
    s.as_deref().and_then(okf::parse_time)
}

#[derive(Deserialize)]
struct In {
    path: String,
    title: String,
    icon: Option<String>,
    order: Option<i64>,
    body: Option<String>,
    #[serde(default)]
    images: Vec<Value>,
    created: Option<DateTime<Utc>>,
    updated: Option<DateTime<Utc>>,
}

/// `files` 는 그림의 상대 경로를 찾을 폴더.
pub fn import(
    ctx: &Ctx,
    batch: &Batch,
    files: &Path,
    mode: Mode,
    dry_run: bool,
    backup: &Path,
) -> AppResult<Tally> {
    let mut tally = Tally::default();
    batch.each(Kind::Note, |v| {
        let r = put(ctx, files, &v, mode, dry_run, backup);
        tally.add(Kind::Note, v["path"].as_str().unwrap_or_default(), r);
        Ok(())
    })?;
    if !dry_run {
        ctx.events.changed("note");
    }
    Ok(tally)
}

fn put(
    ctx: &Ctx,
    from: &Path,
    v: &Value,
    mode: Mode,
    dry_run: bool,
    backup: &Path,
) -> AppResult<Outcome> {
    let p: In = serde_json::from_value(v.clone())?;
    if p.path.is_empty() || !p.path.split('/').all(pages::valid_segment) {
        return Err(AppError::invalid(format!("invalid note path: {}", p.path)));
    }
    let dir = crate::root(ctx).join(&p.path);
    let (title, body) = (
        tting_task_manager_scrub::scrub(p.title.trim()),
        tting_task_manager_scrub::scrub(p.body.as_deref().unwrap_or_default()),
    );
    // 하위 페이지가 먼저 오면 폴더만 있다
    let ours = match dir.join(pages::PAGE_FILE).is_file() {
        true => Some(pages::read_page(&dir)?),
        false => None,
    };
    let outcome = match &ours {
        None => Outcome::Created,
        Some(o)
            if tting_task_manager_scrub::scrub(o.body.trim()) == body.trim()
                && fm::get_str(&o.front, "title")
                    .is_some_and(|t| tting_task_manager_scrub::scrub(&t) == title) =>
        {
            Outcome::Unchanged
        }
        Some(o) => newer(mode, p.updated, time(fm::get_str(&o.front, "updated")))
            .unwrap_or(Outcome::Updated),
    };
    if dry_run || !matches!(outcome, Outcome::Created | Outcome::Updated) {
        return Ok(outcome);
    }
    let images = p
        .images
        .iter()
        .map(|i| {
            let name = i["name"].as_str().unwrap_or_default();
            if !pages::is_image(name) {
                return Err(AppError::invalid(format!("not an image name: {name}")));
            }
            Ok((name, tting_task_manager_transfer::content(from, i)?))
        })
        .collect::<AppResult<Vec<_>>>()?;
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    if let Some(o) = &ours {
        let keep = backup.join("note").join(&p.path);
        std::fs::create_dir_all(&keep).map_err(AppError::internal)?;
        pages::write_page(&keep, &o.front, &o.body)?;
    }
    let mut front = ours.map(|o| o.front).unwrap_or_default();
    let at = |t: Option<DateTime<Utc>>| t.map_or_else(now_kst, tting_task_manager_vault::kst_iso);
    set(&mut front, "title", title.as_str());
    if let Some(i) = p.icon.as_deref().filter(|i| !i.trim().is_empty()) {
        set(&mut front, "icon", i);
    }
    if fm::get_str(&front, "created").is_none() {
        set(&mut front, "created", at(p.created.or(p.updated)).as_str());
    }
    set(&mut front, "updated", at(p.updated).as_str());
    let order = match p.order {
        Some(n) => n,
        None => pages::next_order(dir.parent().unwrap_or(&dir))?,
    };
    set(&mut front, "order", order);
    pages::write_page(&dir, &front, &body)?;
    for (name, bytes) in images {
        std::fs::write(dir.join(name), bytes).map_err(AppError::internal)?;
    }
    Ok(outcome)
}
