//! vault 문서 내보내기와 가져오기.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{Batch, Kind, Mode, Outcome, Page, PageBuilder, Tally};

use crate::{fm, okf};

const INDEX: &str = "index.md";

/// `(vault, 경로)` 를 이름순으로. 목차는 앱이 다시 만들므로 뺀다.
fn docs(ctx: &Ctx) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ctx
        .config()
        .vaults
        .keys()
        .flat_map(|v| {
            okf::bundle_md_files(&ctx.paths.vault_dir(v), "")
                .into_iter()
                .filter(|rel| okf::file_name(rel) != INDEX)
                .map(|rel| (v.clone(), rel))
        })
        .collect();
    out.sort();
    out
}

pub fn page(ctx: &Ctx, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let after = after.and_then(|a| a.split_once('/'));
    let mut out = PageBuilder::new(Kind::VaultDoc, budget);
    for (vault, path) in docs(ctx) {
        if after.is_some_and(|a| (vault.as_str(), path.as_str()) <= a) {
            continue;
        }
        let file = ctx.paths.vault_dir(&vault).join(&path);
        let text = std::fs::read_to_string(&file).map_err(AppError::internal)?;
        let (created, updated) = times(&file, &text);
        let next = format!("{vault}/{path}");
        let doc = json!({"vault": vault, "path": path, "text": text, "created_at": created, "updated_at": updated});
        if !out.push(doc) {
            return Ok(out.finish(Some(next)));
        }
    }
    Ok(out.finish(None))
}

/// 머리말에 적힌 만든 때, 없으면 파일이 생긴 때. 가져온 문서도 머리말의 날짜를 지닌다.
const MADE_KEYS: [&str; 5] = ["created", "created_at", "time", "generated_at", "date"];

fn times(file: &Path, text: &str) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
    let meta = std::fs::metadata(file).ok();
    let at = |t: std::io::Result<std::time::SystemTime>| t.ok().map(DateTime::<Utc>::from);
    let updated = meta.as_ref().and_then(|m| at(m.modified()));
    let (front, _) = fm::split(text);
    let written = front.map().and_then(|m| {
        MADE_KEYS.iter().find_map(|k| {
            let v = fm::get_str(m, k)?;
            let from_day = |d: NaiveDate| tting_task_manager_base::time::day_range(d).0;
            DateTime::parse_from_rfc3339(&v)
                .map(|t| t.to_utc())
                .ok()
                .or_else(|| v.parse().ok().map(from_day))
        })
    });
    let made = written.or_else(|| meta.as_ref().and_then(|m| at(m.created())));
    (made.or(updated), updated)
}

/// 묶음의 문서를 쓰고, 바뀐 vault 의 목차를 다시 만든다. 덮어쓰는 문서의 앞 내용은 `backup` 폴더에 남긴다.
pub fn import(
    ctx: &Ctx,
    batch: &Batch,
    mode: Mode,
    dry_run: bool,
    backup: &Path,
) -> AppResult<Tally> {
    let mut tally = Tally::default();
    let mut touched = BTreeSet::new();
    batch.each(Kind::VaultDoc, |v| {
        let s = |k: &str| v[k].as_str().unwrap_or_default();
        let (vault, path) = (s("vault"), s("path"));
        let r = put(ctx, vault, path, s("text"), mode, dry_run, backup);
        if matches!(r, Ok(Outcome::Created | Outcome::Updated)) {
            touched.insert(vault.to_string());
        }
        tally.add(Kind::VaultDoc, &format!("{vault}/{path}"), r);
        Ok(())
    })?;
    if !dry_run {
        refresh(ctx, &touched)?;
    }
    Ok(tally)
}

/// 문서를 여럿 쓴 뒤 목차를 다시 만들고, 새로 생긴 vault 를 설정에 반영한다.
pub fn refresh(ctx: &Ctx, vaults: &BTreeSet<String>) -> AppResult<()> {
    if vaults.is_empty() {
        return Ok(());
    }
    for v in vaults {
        crate::reindex(&ctx.paths.vault_root(), v, None)?;
    }
    ctx.reload_config()?;
    ctx.events.changed("vaults");
    Ok(())
}

/// vault 안 `.md` 의 자리. 폴더 밖 · 숨긴 폴더 · 목차는 받지 않는다.
pub fn place(ctx: &Ctx, vault: &str, path: &str) -> AppResult<PathBuf> {
    crate::valid_name(vault)?;
    let hidden = okf::parent_dir(path).split('/').any(|p| p.starts_with('_'));
    let bad = hidden
        || path
            .split('/')
            .any(|p| p.is_empty() || p.starts_with('.') || p.contains(['\\', ':', '\0']));
    if bad || !path.ends_with(".md") {
        return Err(AppError::invalid(format!("invalid path: {path}")));
    }
    Ok(ctx.paths.vault_dir(vault).join(path))
}

fn put(
    ctx: &Ctx,
    vault: &str,
    path: &str,
    text: &str,
    mode: Mode,
    dry_run: bool,
    backup: &Path,
) -> AppResult<Outcome> {
    let full = place(ctx, vault, path)?;
    if okf::file_name(path) == INDEX {
        return Ok(Outcome::Unchanged);
    }
    let text = tting_task_manager_scrub::scrub(text);
    let ours = match std::fs::read_to_string(&full) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(AppError::internal(e)),
    };
    let outcome = match &ours {
        None => Outcome::Created,
        Some(o) if covers(&tting_task_manager_scrub::scrub(o), &text) => {
            return Ok(Outcome::Unchanged);
        }
        Some(_) => match mode {
            Mode::AddOnly => return Ok(Outcome::Unchanged),
            Mode::Merge => {
                return Ok(Outcome::Conflict(
                    "differs from the file here; kept the one here".into(),
                ));
            }
            Mode::Overwrite => Outcome::Updated,
        },
    };
    if dry_run {
        return Ok(outcome);
    }
    if let Some(old) = ours {
        write(&backup.join("vault").join(vault).join(path), &old)?;
    }
    write(&full, &text)?;
    Ok(outcome)
}

/// 여기 문서에 들어온 것이 다 있는가. 그래프 관계를 넣으면 머리말에 `urn_id` · `relations` 가 더 붙는다.
/// 내보낼 때 비밀값이 가려졌을 수 있어 `ours` 는 가린 글을 받는다.
fn covers(ours: &str, theirs: &str) -> bool {
    if ours == theirs {
        return true;
    }
    let ((a, body), (b, their_body)) = (fm::split(ours), fm::split(theirs));
    let (Some(a), Some(b)) = (a.map(), b.map()) else {
        return false;
    };
    body.trim() == their_body.trim() && b.iter().all(|(k, v)| a.get(k) == Some(v))
}

fn write(path: &Path, text: &str) -> AppResult<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    let tmp = path.with_extension("md.part");
    std::fs::write(&tmp, text).map_err(AppError::internal)?;
    std::fs::rename(&tmp, path).map_err(AppError::internal)
}

#[cfg(test)]
mod tests {
    use super::covers;

    #[test]
    fn extra_front_matter_here_is_not_a_difference() {
        let theirs = "---\ntype: guide\ntitle: A\n---\n\nbody\n";
        let ours = "---\ntype: guide\ntitle: A\nurn_id: unv:guide:1\n---\n\nbody\n";
        assert!(covers(ours, theirs) && !covers(theirs, ours));
        assert!(!covers(ours, &theirs.replace("body", "other")));
        assert!(!covers("plain", "other"));
    }
}
