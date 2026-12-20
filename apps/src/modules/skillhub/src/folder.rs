//! 스킬 폴더 하나 읽기: `SKILL.md` 머리말 · 본문, 내용 파일 목록, 내용 해시.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use tting_task_manager_base::{AppError, AppResult};

use crate::lint::{self, Check};

pub(crate) const SKILL_FILE: &str = "SKILL.md";
pub(crate) const MAX_FILES: usize = 2_000;
pub(crate) const MAX_BYTES: u64 = 20 * 1024 * 1024;
const CHARS_PER_TOKEN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FileEntry {
    pub rel: String,
    pub bytes: u64,
    modified: Option<DateTime<Utc>>,
}

/// 내용 파일: 보통 파일만. 이름이 `.` 으로 시작하는 것과 폴더 안의 링크는 뺀다.
/// 복사와 해시가 이 목록 하나를 써야 사본의 해시가 원본과 같다.
#[derive(Debug, Clone, Default)]
pub(crate) struct Listing {
    pub files: Vec<FileEntry>,
    /// 파일 수나 크기가 상한을 넘어 목록이 끊겼다.
    pub over: bool,
}

pub(crate) fn list(dir: &Path) -> Listing {
    let mut out = Listing::default();
    let Ok(root) = std::fs::canonicalize(dir) else {
        return out;
    };
    let mut total = 0;
    let walk = walkdir::WalkDir::new(&root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('.'));
    for e in walk.flatten().filter(|e| e.file_type().is_file()) {
        let Ok(meta) = e.metadata() else { continue };
        total += meta.len();
        if out.files.len() >= MAX_FILES || total > MAX_BYTES {
            out.over = true;
            break;
        }
        let rel = e.path().strip_prefix(&root).unwrap_or(e.path());
        out.files.push(FileEntry {
            rel: rel.to_string_lossy().replace('\\', "/"),
            bytes: meta.len(),
            modified: meta.modified().ok().map(DateTime::<Utc>::from),
        });
    }
    out.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

fn too_large() -> AppError {
    AppError::invalid(format!(
        "skill folder is too large to save (more than {MAX_FILES} files or {} MB)",
        MAX_BYTES / 1024 / 1024
    ))
}

/// 경로순으로 `경로 · 길이 · 내용` 을 이은 SHA-256.
pub(crate) fn hash(dir: &Path, listing: &Listing) -> AppResult<String> {
    if listing.over {
        return Err(too_large());
    }
    let mut h = Sha256::new();
    for f in &listing.files {
        h.update(f.rel.as_bytes());
        h.update([0]);
        let mut file = std::fs::File::open(dir.join(&f.rel)).map_err(AppError::internal)?;
        let n = std::io::copy(&mut file, &mut h).map_err(AppError::internal)?;
        h.update(n.to_le_bytes());
    }
    Ok(hex::encode(h.finalize()))
}

/// 내용 파일만 `to` 안으로 복사한다. `to` 는 부르는 쪽이 새로 만든 빈 폴더다.
pub(crate) fn copy_into(from: &Path, to: &Path) -> AppResult<()> {
    let listing = list(from);
    if listing.over {
        return Err(too_large());
    }
    for f in &listing.files {
        let dest = to.join(&f.rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(AppError::internal)?;
        }
        std::fs::copy(from.join(&f.rel), dest).map_err(AppError::internal)?;
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Doc {
    pub name: Option<String>,
    pub description: Option<String>,
    pub body: String,
}

/// 머리말은 YAML 로 읽고, 따옴표 없는 `:` 처럼 YAML 이 아닌 글이면 줄 단위로 `name:` · `description:` 만 찾는다.
pub(crate) fn parse(text: &str) -> Doc {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return Doc {
            body: text.to_string(),
            ..Doc::default()
        };
    }
    let mut front = String::new();
    let mut closed = false;
    let mut used = text.len();
    let mut at = text.find('\n').map_or(text.len(), |i| i + 1);
    for line in lines {
        at += line.len();
        if line.trim_end() == "---" {
            closed = true;
            used = at;
            break;
        }
        front.push_str(line);
    }
    if !closed {
        return Doc {
            body: text.to_string(),
            ..Doc::default()
        };
    }
    let yaml = serde_yaml::from_str::<serde_yaml::Value>(&front).ok();
    let field = |key: &str| {
        let value = match yaml.as_ref().and_then(|v| v.get(key)) {
            Some(serde_yaml::Value::String(s)) => Some(s.clone()),
            Some(serde_yaml::Value::Null) | None => front.lines().find_map(|l| {
                let rest = l.strip_prefix(key)?.strip_prefix(':')?;
                Some(rest.trim().trim_matches(['"', '\'']).to_string())
            }),
            Some(other) => serde_yaml::to_string(other).ok(),
        };
        value
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    Doc {
        name: field("name"),
        description: field("description"),
        body: text[used..].to_string(),
    }
}

/// `SKILL.md` 의 본문만 바꾼다. 링크면 가리키는 파일을 바꾼다.
pub(crate) fn rewrite(dir: &Path, was: &str, text: &str) -> AppResult<()> {
    let file = std::fs::canonicalize(dir.join(SKILL_FILE)).map_err(AppError::internal)?;
    let old = std::fs::read_to_string(&file).map_err(AppError::internal)?;
    let body = parse(&old).body;
    if body.trim() != was {
        return Err(AppError::conflict(format!(
            "{} changed in the meantime; open it again",
            file.display()
        )));
    }
    let head = &old[..old.len() - body.len()];
    let gap = if head.is_empty() { "" } else { "\n" };
    let tmp = file.with_extension("md.tmp");
    std::fs::write(&tmp, format!("{head}{gap}{text}\n")).map_err(AppError::internal)?;
    std::fs::rename(&tmp, &file).map_err(AppError::internal)
}

fn tokens(text: &str) -> u64 {
    text.chars().count().div_ceil(CHARS_PER_TOKEN) as u64
}

#[derive(Debug)]
pub(crate) struct Info {
    dir: PathBuf,
    pub name: String,
    pub description: String,
    pub lines: usize,
    pub listing: Listing,
    pub description_tokens: u64,
    pub body_tokens: u64,
    pub checks: Vec<Check>,
    hash: OnceLock<Option<String>>,
}

impl Info {
    fn read(dir: &Path, folder: &str, listing: Listing) -> Self {
        let text = std::fs::read_to_string(dir.join(SKILL_FILE)).unwrap_or_default();
        let doc = parse(&text);
        let checks = lint::check(folder, &doc, |rel| lint::inside(dir, rel));
        let description = doc.description.clone().unwrap_or_default();
        Self {
            dir: dir.to_path_buf(),
            name: doc.name.clone().unwrap_or_else(|| folder.to_string()),
            lines: doc.body.lines().count(),
            description_tokens: tokens(&description),
            body_tokens: tokens(&doc.body),
            description,
            listing,
            checks,
            hash: OnceLock::new(),
        }
    }

    pub(crate) fn score(&self) -> u8 {
        lint::score(&self.checks)
    }

    /// 내용 해시. 폴더가 상한을 넘거나 읽지 못하면 `None`.
    pub(crate) fn hash(&self) -> Option<&str> {
        self.hash
            .get_or_init(|| match hash(&self.dir, &self.listing) {
                Ok(h) => Some(h),
                Err(e) => {
                    tracing::debug!(dir = %self.dir.display(), error = %e, "skill folder not hashed");
                    None
                }
            })
            .as_deref()
    }

    pub(crate) fn text(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join(SKILL_FILE)).ok()
    }
}

/// 폴더를 읽은 결과. 파일 목록(이름 · 크기 · 바뀐 시각)이 같으면 다시 읽지 않는다.
#[derive(Default)]
pub(crate) struct Cache(Mutex<HashMap<PathBuf, (u64, Arc<Info>)>>);

impl Cache {
    pub(crate) fn info(&self, dir: &Path) -> Arc<Info> {
        let listing = list(dir);
        let mut sig = std::collections::hash_map::DefaultHasher::new();
        listing.files.hash(&mut sig);
        let sig = sig.finish();
        let mut all = self.0.lock().expect("skill folder cache lock");
        if let Some((seen, info)) = all.get(dir)
            && *seen == sig
        {
            return info.clone();
        }
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let info = Arc::new(Info::read(dir, &folder, listing));
        all.insert(dir.to_path_buf(), (sig, info.clone()));
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn frontmatter_is_tolerant() {
        let d = parse(
            "---\nname: pdf\ndescription: >\n  Reads PDFs.\n  Use when asked.\n---\n# Body\nline\n",
        );
        assert_eq!(d.name.as_deref(), Some("pdf"));
        assert_eq!(
            d.description.as_deref(),
            Some("Reads PDFs. Use when asked.")
        );
        assert_eq!(d.body, "# Body\nline\n");

        let loose = parse(
            "\u{feff}---\r\nname: \"x\"\r\ndescription: Use when: the user asks: now\r\n---\r\nbody",
        );
        assert_eq!(loose.name.as_deref(), Some("x"));
        assert_eq!(
            loose.description.as_deref(),
            Some("Use when: the user asks: now")
        );
        assert_eq!(loose.body, "body");

        for text in ["# no frontmatter\n", "---\nname: x\nnever closed\n", ""] {
            let d = parse(text);
            assert_eq!((d.name, d.description, d.body.as_str()), (None, None, text));
        }
        let empty = parse("---\nname:\ndescription: ''\n---\n");
        assert_eq!((empty.name, empty.description), (None, None));
    }

    #[test]
    fn hash_covers_content_files_only_and_survives_a_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("skill");
        write(&src, "SKILL.md", "---\nname: skill\n---\nbody");
        write(&src, "scripts/run.py", "print(1)");
        write(&src, ".DS_Store", "junk");
        write(&src, ".tting-skill.json", "{}");
        write(&src, ".git/config", "x");
        let listing = list(&src);
        let rels: Vec<&str> = listing.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, ["SKILL.md", "scripts/run.py"]);
        let before = hash(&src, &listing).unwrap();

        let dest = tmp.path().join("copy");
        std::fs::create_dir(&dest).unwrap();
        copy_into(&src, &dest).unwrap();
        assert!(!dest.join(".git").exists() && !dest.join(".DS_Store").exists());
        assert_eq!(hash(&dest, &list(&dest)).unwrap(), before);

        write(&src, ".DS_Store", "changed");
        assert_eq!(hash(&src, &list(&src)).unwrap(), before);
        write(&src, "scripts/run.py", "print(2)");
        assert_ne!(hash(&src, &list(&src)).unwrap(), before);
        std::fs::rename(src.join("scripts/run.py"), src.join("scripts/go.py")).unwrap();
        write(&src, "scripts/go.py", "print(1)");
        assert_ne!(
            hash(&src, &list(&src)).unwrap(),
            before,
            "names are part of the hash"
        );
    }

    #[test]
    fn oversized_folders_cannot_be_hashed_or_copied() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("big");
        write(&src, "SKILL.md", "x");
        for i in 0..MAX_FILES {
            write(&src, &format!("data/{i}.txt"), "");
        }
        let listing = list(&src);
        assert!(listing.over);
        assert_eq!(hash(&src, &listing).unwrap_err().code(), "invalid");
        assert!(copy_into(&src, tmp.path()).is_err());
        assert!(!tmp.path().join("SKILL.md").exists());
    }

    #[test]
    fn cache_rereads_only_when_files_change() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("notes");
        write(
            &dir,
            "SKILL.md",
            "---\nname: notes\ndescription: d\n---\none\ntwo\n",
        );
        let cache = Cache::default();
        let a = cache.info(&dir);
        assert_eq!(
            (a.name.as_str(), a.lines, a.listing.files.len()),
            ("notes", 2, 1)
        );
        assert_eq!((a.description_tokens, a.body_tokens), (1, 2));
        assert!(Arc::ptr_eq(&a, &cache.info(&dir)));
        write(&dir, "extra.md", "more");
        let b = cache.info(&dir);
        assert!(!Arc::ptr_eq(&a, &b));
        assert_ne!(a.hash(), b.hash());
    }
}
