//! 주고받는 묶음을 풀어 둔 폴더: `records/<종류>.jsonl` 과 `files/`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Component, Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

use crate::dated::Folder;
use crate::{Kind, Tally, schema};

pub const RECORDS: &str = "records";
pub const FILES: &str = "files";

pub struct Batch {
    dir: PathBuf,
    out: HashMap<Kind, BufWriter<File>>,
}

impl Batch {
    pub fn open(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            out: HashMap::new(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, kind: Kind) -> PathBuf {
        self.dir
            .join(RECORDS)
            .join(format!("{}.jsonl", kind.name()))
    }

    pub fn append(&mut self, kind: Kind, v: &Value) -> AppResult<()> {
        if !self.out.contains_key(&kind) {
            let p = self.path(kind);
            std::fs::create_dir_all(self.dir.join(RECORDS)).map_err(AppError::internal)?;
            let f = File::options()
                .create(true)
                .append(true)
                .open(p)
                .map_err(AppError::internal)?;
            self.out.insert(kind, BufWriter::new(f));
        }
        if let Some(w) = self.out.get_mut(&kind) {
            writeln!(w, "{v}").map_err(AppError::internal)?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> AppResult<()> {
        for w in self.out.values_mut() {
            w.flush().map_err(AppError::internal)?;
        }
        Ok(())
    }

    /// JSONL 을 읽어 스키마에 맞는 줄만 종류별 파일로 옮긴다. `name` 은 문제를 적을 때 쓰는 이름.
    pub fn take_lines(&mut self, name: &str, r: impl BufRead, tally: &mut Tally) -> AppResult<()> {
        self.take_lines_in(Folder::Any, name, r, tally)
    }

    /// 날짜 폴더의 파일. 그 날 만든 것이 아닌 레코드는 넣되 경고를 남긴다.
    pub fn take_lines_in(
        &mut self,
        folder: Folder,
        name: &str,
        r: impl BufRead,
        tally: &mut Tally,
    ) -> AppResult<()> {
        for (n, line) in r.lines().enumerate() {
            let line = line.map_err(AppError::internal)?;
            if line.trim().is_empty() {
                continue;
            }
            let at = format!("{name}:{}", n + 1);
            match serde_json::from_str::<Value>(&line) {
                Ok(v) => {
                    let kind = Kind::parse(v["record"].as_str().unwrap_or_default());
                    if let Some(why) = kind.and_then(|k| folder.misfit(k, &v)) {
                        tally.warn(v["record"].as_str().unwrap_or_default(), &at, why);
                    }
                    self.take(&at, v, tally)?
                }
                Err(e) => tally.reject("unknown", &at, format!("not JSON: {e}")),
            }
        }
        Ok(())
    }

    pub fn take(&mut self, at: &str, mut v: Value, tally: &mut Tally) -> AppResult<()> {
        drop_nulls(&mut v);
        let name = v["record"].as_str().unwrap_or_default();
        let Some(kind) = Kind::parse(name) else {
            tally.reject("unknown", at, format!("unknown `record`: {name:?}"));
            return Ok(());
        };
        match schema::check(kind, &v) {
            Ok(()) => self.append(kind, &v),
            Err(why) => {
                tally.reject(kind.name(), at, why);
                Ok(())
            }
        }
    }

    pub fn each(&self, kind: Kind, mut f: impl FnMut(Value) -> AppResult<()>) -> AppResult<()> {
        let file = match File::open(self.path(kind)) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(AppError::internal(e)),
        };
        for line in BufReader::new(file).lines() {
            f(serde_json::from_str(&line.map_err(AppError::internal)?)?)?;
        }
        Ok(())
    }

    pub fn forget(&mut self, kind: Kind) -> AppResult<()> {
        self.out.remove(&kind);
        match std::fs::remove_file(self.path(kind)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::internal(e)),
            _ => Ok(()),
        }
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.path(kind).exists()
    }
}

/// `null` 은 없는 칸과 같다.
fn drop_nulls(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|_, x| !x.is_null());
            m.values_mut().for_each(drop_nulls);
        }
        Value::Array(a) => a.iter_mut().for_each(drop_nulls),
        _ => {}
    }
}

/// `path`(묶음 안 `files/…` 또는 절대 경로)나 `base64` 로 준 파일 내용.
pub fn content(dir: &Path, v: &Value) -> AppResult<Vec<u8>> {
    if let Some(b) = v["base64"].as_str() {
        return STANDARD
            .decode(b.as_bytes())
            .map_err(|e| AppError::invalid(format!("base64: {e}")));
    }
    let Some(p) = v["path"].as_str().map(Path::new) else {
        return Err(AppError::invalid("`path` or `base64` is required"));
    };
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else if p.starts_with(FILES) && p.components().all(|c| matches!(c, Component::Normal(_))) {
        dir.join(p)
    } else {
        return Err(AppError::invalid(format!(
            "`path` must start with files/: {}",
            p.display()
        )));
    };
    std::fs::read(&full).map_err(|e| AppError::invalid(format!("{}: {e}", p.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_good_lines_and_reports_bad_ones() {
        let d = tempfile::tempdir().unwrap();
        let mut b = Batch::open(d.path());
        let mut t = Tally::default();
        let lines = "{\"record\":\"task\",\"id\":\"a\",\"title\":\"A\",\"tags\":null}\n\n{oops\n{\"record\":\"cow\"}\n{\"record\":\"task\",\"id\":\"b\"}\n";
        b.take_lines("in.jsonl", lines.as_bytes(), &mut t).unwrap();
        b.flush().unwrap();
        let mut ids = Vec::new();
        b.each(Kind::Task, |v| {
            ids.push(v["id"].clone());
            assert!(v.get("tags").is_none());
            Ok(())
        })
        .unwrap();
        assert_eq!(ids, [json!("a")]);
        assert_eq!(t.invalid, 3);
        assert_eq!(t.problems[0].id, "in.jsonl:3");
        assert!(t.problems[2].reason.contains("title"), "{:?}", t.problems);
        assert!(!b.has(Kind::Chat));
    }

    #[test]
    fn content_stays_inside_the_bundle() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("files/x")).unwrap();
        std::fs::write(d.path().join("files/x/a.txt"), "hi").unwrap();
        let read = |v: Value| content(d.path(), &v);
        assert_eq!(read(json!({"path": "files/x/a.txt"})).unwrap(), b"hi");
        assert_eq!(read(json!({"base64": "aGk="})).unwrap(), b"hi");
        assert!(read(json!({"path": "files/../../etc/hosts"})).is_err());
        assert!(read(json!({"path": "records/task.jsonl"})).is_err());
        assert!(read(json!({})).is_err());
    }
}
