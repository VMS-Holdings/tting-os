//! 보관함(`~/.tting/skill-library`)과 에이전트 스킬 폴더 사이의 복사 · 옮기기.
//! 남의 도구 폴더에 쓰므로, 만드는 경로는 모두 정해진 폴더의 바로 아래 한 칸이어야 한다.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};

use crate::folder;
use crate::providers::{Provider, UserRoot};

pub(crate) const EXISTS_KEY: &str = "server.error.skillhub_exists";
const META_FILE: &str = ".tting-skill.json";
const REMOVED_DIR: &str = ".removed";
const LIBRARY_BACKUPS: &str = "library";
const COPY_DEPTH: usize = 32;

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub provider: Provider,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Meta {
    origin: Option<Origin>,
    saved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallState {
    Installed,
    Differs,
    Absent,
    Unavailable,
}

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: String,
    pub dir: PathBuf,
    pub origin: Option<Origin>,
    pub saved_at: DateTime<Utc>,
}

pub(crate) fn check_name(name: &str) -> AppResult<()> {
    if NAME.is_match(name) {
        return Ok(());
    }
    Err(AppError::invalid(format!("bad skill name: {name}")))
}

/// `root` 바로 아래의 `name`. 이름을 다시 확인하고, 합친 경로의 부모가 `root` 인지 본다.
fn child(root: &Path, name: &str) -> AppResult<PathBuf> {
    check_name(name)?;
    std::fs::create_dir_all(root).map_err(AppError::internal)?;
    let root = std::fs::canonicalize(root).map_err(AppError::internal)?;
    let path = root.join(name);
    if path.parent() != Some(root.as_path()) || path.file_name().is_none_or(|n| n != name) {
        return Err(AppError::invalid(format!("bad skill name: {name}")));
    }
    Ok(path)
}

fn present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn content_hash(dir: &Path) -> AppResult<String> {
    folder::hash(dir, &folder::list(dir))
}

fn exists_error(name: &str, at: &Path) -> AppError {
    AppError::conflict(format!(
        "a different skill named {name} is already at {}",
        at.display()
    ))
    .keyed(EXISTS_KEY, "name", name)
}

fn copy_all(from: &Path, to: &Path, depth: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dest) = (e.path(), to.join(e.file_name()));
        if std::fs::metadata(&src)?.is_dir() {
            if depth > 0 {
                copy_all(&src, &dest, depth - 1)?;
            }
        } else {
            std::fs::copy(&src, &dest)?;
        }
    }
    Ok(())
}

/// 지우지 않고 `.removed/<bucket>/<name>-<UTC 시각>` 으로 옮긴다. 링크는 링크째 옮긴다.
pub(crate) fn retire(library: &Path, bucket: &str, name: &str, path: &Path) -> AppResult<PathBuf> {
    let backups = library.join(REMOVED_DIR).join(bucket);
    std::fs::create_dir_all(&backups).map_err(AppError::internal)?;
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    let mut dest = backups.join(format!("{name}-{stamp}"));
    let mut n = 1;
    while present(&dest) {
        n += 1;
        dest = backups.join(format!("{name}-{stamp}-{n}"));
    }
    if std::fs::rename(path, &dest).is_ok() {
        return Ok(dest);
    }
    let meta = std::fs::symlink_metadata(path).map_err(AppError::internal)?;
    if meta.file_type().is_symlink() {
        return Err(AppError::unavailable(format!(
            "cannot move the linked folder {} to another volume",
            path.display()
        )));
    }
    // 다른 볼륨이면 이름 바꾸기가 안 된다. 통째로 복사한 뒤에만 지운다.
    copy_all(path, &dest, COPY_DEPTH).map_err(AppError::internal)?;
    std::fs::remove_dir_all(path).map_err(AppError::internal)?;
    Ok(dest)
}

/// 새 폴더를 만들어 복사하고 해시가 같은지 확인한다. 어긋나면 만든 폴더를 치운다.
/// 이미 무언가 있으면 만들기에서 실패하고, 있던 것은 건드리지 않는다.
fn place(from: &Path, to: &Path, expect: &str) -> AppResult<()> {
    std::fs::create_dir(to).map_err(AppError::internal)?;
    let copied = folder::copy_into(from, to).and_then(|()| content_hash(to));
    match copied {
        Ok(h) if h == expect => Ok(()),
        other => {
            if let Err(e) = std::fs::remove_dir_all(to) {
                tracing::debug!(path = %to.display(), error = %e, "partial skill copy not removed");
            }
            other.and(Err(AppError::internal(format!(
                "copy of {} does not match its source",
                from.display()
            ))))
        }
    }
}

fn read_meta(dir: &Path) -> Option<Meta> {
    let text = std::fs::read_to_string(dir.join(META_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub(crate) fn list(library: &Path) -> Vec<Entry> {
    crate::providers::skill_dirs(library)
        .into_iter()
        .filter(|(name, _)| NAME.is_match(name))
        .map(|(name, dir)| {
            let meta = read_meta(&dir);
            let modified = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
            Entry {
                name,
                origin: meta.as_ref().and_then(|m| m.origin.clone()),
                saved_at: meta
                    .map(|m| m.saved_at)
                    .or(modified.map(DateTime::<Utc>::from))
                    .unwrap_or_else(Utc::now),
                dir,
            }
        })
        .collect()
}

/// 프로젝트 폴더를 골라도 그 안의 스킬 폴더를 찾는다. 파일 고르기 창에는 `.` 으로 시작하는 폴더가 안 보인다.
const NESTED_ROOTS: [&[&str]; 3] = [&["skills"], &[".claude", "skills"], &[".agents", "skills"]];

/// 사용자가 정한 폴더의 스킬들. 바로 아래에 없으면 안쪽의 스킬 폴더를 본다.
pub(crate) fn list_dir(dir: &Path) -> Vec<Entry> {
    let own = list(dir);
    if !own.is_empty() {
        return own;
    }
    NESTED_ROOTS
        .iter()
        .flat_map(|r| list(&r.iter().fold(dir.to_path_buf(), |p, c| p.join(c))))
        .collect()
}

fn same_place(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

pub(crate) fn get(library: &Path, name: &str) -> AppResult<Entry> {
    check_name(name)?;
    list(library)
        .into_iter()
        .find(|e| e.name == name)
        .ok_or_else(|| AppError::not_found(format!("library skill {name}")))
}

/// 에이전트의 스킬 폴더를 보관함에 복사한다. 같은 내용이 이미 있으면 그대로 둔다.
pub(crate) fn save(
    library: &Path,
    name: &str,
    source: &Path,
    origin: Origin,
    replace: bool,
) -> AppResult<()> {
    let dest = child(library, name)?;
    let hash = content_hash(source)?;
    if present(&dest) {
        if content_hash(&dest).ok().as_deref() == Some(hash.as_str()) {
            return Ok(());
        }
        if !replace {
            return Err(exists_error(name, &dest));
        }
        retire(library, LIBRARY_BACKUPS, name, &dest)?;
    }
    place(source, &dest, &hash)?;
    let meta = Meta {
        origin: Some(origin),
        saved_at: Utc::now(),
    };
    let text = serde_json::to_string_pretty(&meta)?;
    std::fs::write(dest.join(META_FILE), text).map_err(AppError::internal)
}

/// 사용자 스킬 폴더를 앞에서부터 보고 처음 나온 `name`.
fn installed_at(roots: &[UserRoot], name: &str) -> AppResult<Option<PathBuf>> {
    check_name(name)?;
    Ok(roots.iter().map(|r| r.dir.join(name)).find(|p| present(p)))
}

pub(crate) fn state(
    entry_hash: Option<&str>,
    roots: &[UserRoot],
    name: &str,
    hash_of: impl Fn(&Path) -> Option<String>,
) -> InstallState {
    match installed_at(roots, name) {
        Ok(Some(path)) => match (hash_of(&path), entry_hash) {
            (Some(a), Some(b)) if a == b => InstallState::Installed,
            _ => InstallState::Differs,
        },
        Ok(None) => InstallState::Absent,
        Err(_) => InstallState::Unavailable,
    }
}

/// `source` 를 에이전트의 사용자 스킬 폴더(첫째)에 `name` 으로 복사한다. 밀려난 것은 보관함의 `.removed` 로 간다.
pub(crate) fn put(
    library: &Path,
    source: &Path,
    name: &str,
    provider: Provider,
    roots: &[UserRoot],
    replace: bool,
) -> AppResult<()> {
    let hash = content_hash(source)?;
    let write_root = roots
        .first()
        .ok_or_else(|| AppError::unavailable(format!("{} has no skills folder", provider.id())))?;
    if let Some(existing) = installed_at(roots, name)? {
        if content_hash(&existing).ok().as_deref() == Some(hash.as_str()) {
            return Ok(());
        }
        if !replace {
            return Err(exists_error(name, &existing));
        }
        retire(library, provider.id(), name, &existing)?;
    }
    let dest = child(&write_root.dir, name)?;
    place(source, &dest, &hash)
}

/// 에이전트 폴더의 `name` 을 `.removed` 로 옮긴다. 그 폴더가 `source` 자신이면(에이전트의 폴더를 사용자 폴더로 골랐을 때) 옮기지 않는다.
pub(crate) fn uninstall(
    library: &Path,
    source: &Path,
    name: &str,
    provider: Provider,
    roots: &[UserRoot],
) -> AppResult<()> {
    if installed_at(roots, name)?.is_some_and(|at| same_place(&at, source)) {
        return Err(
            AppError::invalid(format!("{} is where {name} is kept", source.display())).keyed(
                "server.error.skillhub_source",
                "name",
                name,
            ),
        );
    }
    take_out(library, name, provider, roots)
}

pub(crate) fn take_out(
    library: &Path,
    name: &str,
    provider: Provider,
    roots: &[UserRoot],
) -> AppResult<()> {
    let root = roots
        .iter()
        .find(|r| present(&r.dir.join(name)))
        .ok_or_else(|| AppError::not_found(format!("{name} in {} skills", provider.id())))?;
    let target = child(&root.dir, name)?;
    retire(library, provider.id(), name, &target).map(drop)
}

pub(crate) fn delete(library: &Path, name: &str) -> AppResult<()> {
    let entry = get(library, name)?;
    let target = child(library, &entry.name)?;
    retire(library, LIBRARY_BACKUPS, name, &target).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(root: &Path, name: &str, body: &str) -> PathBuf {
        let dir = root.join(name);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\n---\n{body}"),
        )
        .unwrap();
        std::fs::write(dir.join("scripts/run.sh"), "echo hi").unwrap();
        dir
    }

    fn roots(dirs: &[&Path]) -> Vec<UserRoot> {
        dirs.iter()
            .map(|d| UserRoot {
                dir: d.to_path_buf(),
                origin: None,
            })
            .collect()
    }

    fn state_of(hash: Option<&str>, roots: &[UserRoot], name: &str) -> InstallState {
        state(hash, roots, name, |p| content_hash(p).ok())
    }

    fn origin() -> Origin {
        Origin {
            provider: Provider::Claude,
            id: "notes".into(),
        }
    }

    fn backups(library: &Path, bucket: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(library.join(REMOVED_DIR).join(bucket))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn names_that_could_leave_the_folder_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        let outside = skill(tmp.path(), "victim", "keep me");
        let src = skill(&tmp.path().join("agent"), "notes", "body");
        let agent = tmp.path().join("agent-skills");
        for bad in [
            "..",
            "../victim",
            "a/b",
            "a\\b",
            "/etc",
            ".hidden",
            "",
            "x y",
            "C:evil",
            &"n".repeat(65),
        ] {
            assert_eq!(check_name(bad).unwrap_err().code(), "invalid", "{bad:?}");
            assert!(child(&lib, bad).is_err(), "{bad:?}");
            assert!(save(&lib, bad, &src, origin(), true).is_err(), "{bad:?}");
            assert!(put(&lib, &src, bad, Provider::Codex, &roots(&[&agent]), true).is_err());
            assert!(uninstall(&lib, &src, bad, Provider::Codex, &roots(&[tmp.path()])).is_err());
            assert!(delete(&lib, bad).is_err(), "{bad:?}");
            assert_eq!(
                state_of(None, &roots(&[tmp.path()]), bad),
                InstallState::Unavailable
            );
        }
        assert!(outside.join("SKILL.md").is_file());
        assert!(!lib.join(REMOVED_DIR).exists());
        assert_eq!(
            child(&lib, "ok-name_1.2").unwrap().file_name().unwrap(),
            "ok-name_1.2"
        );
    }

    #[test]
    fn save_install_uninstall_delete_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        let src = skill(&tmp.path().join("claude"), "notes", "v1");
        std::fs::write(src.join(".DS_Store"), "junk").unwrap();
        save(&lib, "notes", &src, origin(), false).unwrap();
        let entry = get(&lib, "notes").unwrap();
        assert_eq!(entry.origin, Some(origin()));
        assert!(!entry.dir.join(".DS_Store").exists());
        let hash = content_hash(&entry.dir).unwrap();
        assert_eq!(
            hash,
            content_hash(&src).unwrap(),
            "the meta file is not content"
        );
        save(&lib, "notes", &src, origin(), false).unwrap();
        assert!(
            backups(&lib, LIBRARY_BACKUPS).is_empty(),
            "same content is left alone"
        );

        let shared = tmp.path().join("agents");
        let own = tmp.path().join("codex");
        let r = roots(&[&shared, &own]);
        assert_eq!(state_of(Some(&hash), &r, "notes"), InstallState::Absent);
        put(
            &lib,
            &lib.join("notes"),
            "notes",
            Provider::Codex,
            &r,
            false,
        )
        .unwrap();
        assert!(shared.join("notes/scripts/run.sh").is_file());
        assert!(!shared.join("notes").join(META_FILE).exists());
        assert_eq!(state_of(Some(&hash), &r, "notes"), InstallState::Installed);
        put(
            &lib,
            &lib.join("notes"),
            "notes",
            Provider::Codex,
            &r,
            false,
        )
        .unwrap();

        uninstall(&lib, &lib.join("notes"), "notes", Provider::Codex, &r).unwrap();
        assert!(!shared.join("notes").exists());
        assert_eq!(backups(&lib, "codex").len(), 1);
        assert_eq!(
            uninstall(&lib, &lib.join("notes"), "notes", Provider::Codex, &r)
                .unwrap_err()
                .code(),
            "not_found"
        );

        delete(&lib, "notes").unwrap();
        assert!(list(&lib).is_empty());
        assert_eq!(backups(&lib, LIBRARY_BACKUPS).len(), 1);
        assert_eq!(get(&lib, "notes").unwrap_err().code(), "not_found");
    }

    #[test]
    fn different_content_is_a_conflict_until_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        let src = skill(&tmp.path().join("claude"), "notes", "v1");
        save(&lib, "notes", &src, origin(), false).unwrap();
        std::fs::write(src.join("SKILL.md"), "---\nname: notes\n---\nv2").unwrap();
        let e = save(&lib, "notes", &src, origin(), false).unwrap_err();
        assert_eq!((e.code(), e.key()), ("conflict", Some(EXISTS_KEY)));
        save(&lib, "notes", &src, origin(), true).unwrap();
        assert_eq!(backups(&lib, LIBRARY_BACKUPS).len(), 1);
        let hash = content_hash(&lib.join("notes")).unwrap();

        // 쓰는 폴더가 아닌 뒤쪽 폴더에 다른 내용이 있어도 그것이 먼저 물러난다.
        let first = tmp.path().join("agents");
        let second = tmp.path().join("codex");
        let theirs = skill(&second, "notes", "theirs");
        let r = roots(&[&first, &second]);
        assert_eq!(state_of(Some(&hash), &r, "notes"), InstallState::Differs);
        let e = put(
            &lib,
            &lib.join("notes"),
            "notes",
            Provider::Codex,
            &r,
            false,
        )
        .unwrap_err();
        assert_eq!((e.code(), e.key()), ("conflict", Some(EXISTS_KEY)));
        assert!(theirs.is_dir());
        put(&lib, &lib.join("notes"), "notes", Provider::Codex, &r, true).unwrap();
        assert!(!theirs.exists() && first.join("notes/SKILL.md").is_file());
        assert_eq!(state_of(Some(&hash), &r, "notes"), InstallState::Installed);
        let kept = backups(&lib, "codex");
        assert_eq!(kept.len(), 1);
        let text = std::fs::read_to_string(
            lib.join(REMOVED_DIR)
                .join("codex")
                .join(&kept[0])
                .join("SKILL.md"),
        )
        .unwrap();
        assert!(text.ends_with("theirs"));
    }

    #[test]
    fn the_folder_a_skill_is_kept_in_is_not_taken_out() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        let agent = tmp.path().join("claude");
        let src = skill(&agent, "notes", "v1");
        let e = uninstall(&lib, &src, "notes", Provider::Claude, &roots(&[&agent])).unwrap_err();
        assert_eq!(
            (e.code(), e.key()),
            ("invalid", Some("server.error.skillhub_source"))
        );
        assert!(src.is_dir());
    }

    #[test]
    fn a_project_folder_gives_the_skills_inside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let names = |dir: &Path| -> Vec<String> {
            let found = list_dir(dir).into_iter();
            found.map(|e| e.name).collect()
        };
        skill(&tmp.path().join("app/.claude/skills"), "deploy", "x");
        skill(&tmp.path().join("app/skills"), "review", "x");
        assert_eq!(names(&tmp.path().join("app")), ["review", "deploy"]);
        skill(&tmp.path().join("app"), "top", "x");
        assert_eq!(
            names(&tmp.path().join("app")),
            ["top"],
            "바로 아래에 있으면 그것만"
        );
        assert!(names(&tmp.path().join("gone")).is_empty());
    }

    #[cfg(unix)] // cfg-allow: 링크는 unix 에서만 만들어 시험한다
    #[test]
    fn a_linked_skill_is_saved_by_content_and_removed_as_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        let agent = tmp.path().join("claude");
        std::fs::create_dir_all(&agent).unwrap();
        let real = skill(&tmp.path().join("elsewhere"), "notes", "v1");
        std::os::unix::fs::symlink(&real, agent.join("notes")).unwrap();
        std::os::unix::fs::symlink(real.join("SKILL.md"), real.join("alias.md")).unwrap();
        let r = roots(&[&agent]);

        save(&lib, "notes", &agent.join("notes"), origin(), false).unwrap();
        assert!(lib.join("notes/scripts/run.sh").is_file());
        assert!(
            !lib.join("notes/alias.md").exists(),
            "links inside are not copied"
        );
        let hash = content_hash(&lib.join("notes")).unwrap();
        assert_eq!(state_of(Some(&hash), &r, "notes"), InstallState::Installed);

        uninstall(&lib, &lib.join("notes"), "notes", Provider::Claude, &r).unwrap();
        assert!(!present(&agent.join("notes")));
        assert!(
            real.join("SKILL.md").is_file(),
            "the folder behind the link stays"
        );
        let kept = lib.join(REMOVED_DIR).join("claude");
        let moved = std::fs::read_dir(kept)
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path();
        assert!(
            std::fs::symlink_metadata(moved)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}
