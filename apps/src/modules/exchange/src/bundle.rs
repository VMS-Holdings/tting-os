//! 묶음 파일 `.tar.gz`: `manifest.json` · `records/<종류>.jsonl` · `files/`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::Value;
use tting_os_base::{AppError, AppResult};
use tting_os_transfer::{Batch, FORMAT, Tally, VERSION};

pub(crate) const EXT: &str = "tar.gz";
const MANIFEST: &str = "manifest.json";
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
        let dir = root.join(tting_os_base::ids::new_id());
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

pub(crate) fn pack(dir: &Path, manifest: &Value, dest: &Path) -> AppResult<u64> {
    std::fs::write(dir.join(MANIFEST), format!("{manifest:#}\n")).map_err(AppError::internal)?;
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    let part = dest.with_extension("part");
    let gz = GzEncoder::new(
        File::create(&part).map_err(AppError::internal)?,
        Compression::default(),
    );
    let mut tar = tar::Builder::new(gz);
    tar.append_dir_all(".", dir).map_err(AppError::internal)?;
    tar.into_inner()
        .and_then(GzEncoder::finish)
        .and_then(|f| f.sync_all())
        .map_err(AppError::internal)?;
    std::fs::rename(&part, dest).map_err(AppError::internal)?;
    Ok(std::fs::metadata(dest).map_err(AppError::internal)?.len())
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
            "`path` must be a .tar.gz bundle, a .jsonl file or an unpacked bundle folder",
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
    if m["format"] != FORMAT {
        return Err(AppError::invalid(format!(
            "{MANIFEST}: not a {FORMAT} bundle"
        )));
    }
    let version = m["version"].as_u64().unwrap_or_default();
    if version == 0 || version > VERSION {
        return Err(AppError::invalid(format!(
            "bundle version {version} is not supported; this tting-os reads up to {VERSION}. Update the app."
        )));
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(RECORDS))
        .map_err(|e| AppError::invalid(format!("{RECORDS}/: {e}")))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    for p in files {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let f = File::open(&p).map_err(AppError::internal)?;
        out.take_lines(&name, BufReader::new(f), tally)?;
    }
    Ok(())
}
