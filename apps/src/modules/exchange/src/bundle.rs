//! 데이터 폴더(`manifest.json` · `records/<날짜>/<종류>.jsonl` · `files/`)와 그것을 묶은 `.tar.gz`. 버전 1 의 `records/<종류>.jsonl` 도 읽는다.

use std::fs::File;
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, legacy};
use tting_task_manager_transfer::dated::{Folder, MANIFEST_FILE};
use tting_task_manager_transfer::{Batch, FORMAT, Tally, VERSION};

const MANIFEST: &str = MANIFEST_FILE;
const RECORDS: &str = "records";
const STALE: Duration = Duration::from_secs(24 * 60 * 60);

/// 임시 폴더. 값이 사라질 때 지운다.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    /// 쓰다가 꺼져 남은 지난 폴더도 함께 치운다.
    pub(crate) fn new(data_dir: &Path) -> AppResult<Self> {
        let root = data_dir.join("transfer");
        for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let age = e.metadata().and_then(|m| m.modified()).map(|t| t.elapsed());
            if matches!(age, Ok(Ok(d)) if d > STALE) {
                drop(Self(e.path()));
            }
        }
        let dir = root.join(tting_task_manager_base::ids::new_id());
        std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
        Ok(Self(dir))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            tracing::debug!(error = %e, "transfer folder not removed");
        }
    }
}

/// 파일 · 폴더를 읽어 `out` 에 담는다. 첨부 파일을 찾을 폴더를 돌려준다.
pub(crate) fn read(path: &Path, out: &mut Batch, tally: &mut Tally) -> AppResult<PathBuf> {
    let gone = |e: std::io::Error| AppError::invalid(format!("{}: {e}", path.display()));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if std::fs::metadata(path).map_err(gone)?.is_dir() {
        read_dir(path, out, tally)?;
        return Ok(path.to_path_buf());
    }
    let file = File::open(path).map_err(gone)?;
    if name.ends_with(".jsonl") || name.ends_with(".ndjson") {
        out.take_lines(&name, BufReader::new(file), tally)?;
        return Ok(path.parent().unwrap_or(path).to_path_buf());
    }
    if !name.ends_with(".tar.gz") && !name.ends_with(".tgz") {
        return Err(AppError::invalid(
            "`path` must be a data folder, a .jsonl file or a .tar.gz of a data folder",
        ));
    }
    let dir = out.dir().join("in");
    let mut tar = tar::Archive::new(GzDecoder::new(BufReader::new(file)));
    for entry in tar.entries().map_err(gone)? {
        let mut entry = entry.map_err(gone)?;
        // 링크 · 장치 파일은 폴더 밖을 가리킬 수 있어 풀지 않는다
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let rel = entry.path().map_err(gone)?.into_owned();
        let safe = rel
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !safe {
            return Err(AppError::invalid(format!(
                "unsafe path in the bundle: {}",
                rel.display()
            )));
        }
        let to = dir.join(&rel);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d).map_err(AppError::internal)?;
        }
        entry.unpack(&to).map_err(AppError::internal)?;
    }
    read_dir(&dir, out, tally)?;
    Ok(dir)
}

fn read_dir(dir: &Path, out: &mut Batch, tally: &mut Tally) -> AppResult<()> {
    let text = std::fs::read_to_string(dir.join(MANIFEST))
        .map_err(|e| AppError::invalid(format!("{MANIFEST}: {e}")))?;
    let m: Value =
        serde_json::from_str(&text).map_err(|e| AppError::invalid(format!("{MANIFEST}: {e}")))?;
    if m["format"] != FORMAT && m["format"] != legacy::DATA_FORMAT {
        return Err(AppError::invalid(format!(
            "{MANIFEST}: not a {FORMAT} bundle"
        )));
    }
    let version = m["version"].as_u64().unwrap_or_default();
    if version == 0 || version > VERSION {
        return Err(AppError::invalid(format!(
            "bundle version {version} is not supported; this tting-task-manager reads up to {VERSION}. Update the app."
        )));
    }
    let records = dir.join(RECORDS);
    if !records.is_dir() {
        return Err(AppError::invalid(format!("{RECORDS}/ is missing")));
    }
    for (folder, p) in record_files(&records)? {
        let name = p
            .strip_prefix(dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let f = File::open(&p).map_err(AppError::internal)?;
        out.take_lines_in(folder, &name, BufReader::new(f), tally)?;
    }
    Ok(())
}

/// `records/` 바로 아래 파일과 그 아래 폴더 한 층의 `.jsonl`. 날짜도 `undated` 도 아닌 폴더 이름은 날짜를 따지지 않는다.
fn record_files(records: &Path) -> AppResult<Vec<(Folder, PathBuf)>> {
    let list = |d: &Path| -> AppResult<Vec<PathBuf>> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d)
            .map_err(|e| AppError::invalid(format!("{}: {e}", d.display())))?
            .flatten()
            .map(|e| e.path())
            .collect();
        v.sort();
        Ok(v)
    };
    let jsonl = |p: &Path| p.is_file() && p.extension().is_some_and(|e| e == "jsonl");
    let mut out = Vec::new();
    for p in list(records)? {
        if jsonl(&p) {
            out.push((Folder::Any, p));
        } else if p.is_dir() {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let folder = Folder::parse(&name).unwrap_or(Folder::Any);
            out.extend(
                list(&p)?
                    .into_iter()
                    .filter(|f| jsonl(f))
                    .map(|f| (folder, f)),
            );
        }
    }
    Ok(out)
}
