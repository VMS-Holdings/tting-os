//! 역할 스킬의 사본과 앱에 든 폴더. 앱이 바뀌면 사본에서 손대지 않은 파일만 새 것으로 맞춘다:
//! 사본을 만들 때의 앱 파일 해시(`.base.json`)와 견준다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex};

use crate::copy::copy_dir;
use crate::roles::{clashes, files_in, io, stays_inside};
use crate::{SKILL_FILE, SharedSkills, is_role_skill};

const BASE_FILE: &str = ".base.json";
const FINDER_FILE: &str = ".DS_Store";

type Hashes = BTreeMap<String, String>;

fn hashes(dir: &Path) -> AppResult<Hashes> {
    let hash = |(path, _): (String, u64)| {
        let bytes = std::fs::read(dir.join(&path)).map_err(io)?;
        Ok((path, sha256_hex(bytes)))
    };
    files_in(dir).into_iter().map(hash).collect()
}

fn write_base(copy: &Path, base: &Hashes) -> AppResult<()> {
    let text = serde_json::to_string_pretty(base).map_err(AppError::internal)?;
    replace(&copy.join(BASE_FILE), |tmp| std::fs::write(tmp, text))
}

/// 다 쓴 뒤에 바꿔 넣는다: 쓰다 끊겨도 있던 글이 남는다.
pub(crate) fn replace(
    file: &Path,
    fill: impl FnOnce(&Path) -> std::io::Result<()>,
) -> AppResult<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let tmp = file.with_file_name(format!(".{name}.tmp"));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let done = fill(&tmp).and_then(|()| std::fs::rename(&tmp, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map_err(io)
}

/// 사본 옆에 잠깐 두는 폴더. `.` 으로 시작해 스킬로 읽히지 않는다.
fn beside(copy: &Path, what: &str) -> PathBuf {
    let name = copy.file_name().unwrap_or_default().to_string_lossy();
    let dir = copy.with_file_name(format!(".{name}.{what}"));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// 고칠 사본을 마련한다. 다 만든 뒤에 제자리에 놓고, 손으로 만든 폴더가 있으면 없는 파일만 채운다.
pub(crate) fn make_copy(copy: &Path, bundle: &Path) -> AppResult<()> {
    if copy.exists() {
        return copy_dir(bundle, copy);
    }
    let new = beside(copy, "new");
    let made = copy_dir(bundle, &new)
        .and_then(|()| write_base(&new, &hashes(bundle)?))
        .and_then(|()| std::fs::rename(&new, copy).map_err(io));
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&new);
    }
    made
}

/// 앱이 만든 사본이고, 앱에 든 것 말고는 아무것도 없는가 (숨은 파일 · 링크도 내 것이다).
fn is_same(copy: &Path, bundle: &Path) -> bool {
    let files = files_in(bundle);
    let ours = |e: walkdir::DirEntry| {
        let rel = e.path().strip_prefix(copy).unwrap_or(e.path());
        let rel = rel.to_string_lossy().replace('\\', "/");
        let kind = e.file_type();
        let known = rel == BASE_FILE || files.iter().any(|(f, _)| *f == rel);
        kind.is_dir() || e.file_name() == FINDER_FILE || (kind.is_file() && known)
    };
    let mut all = walkdir::WalkDir::new(copy).into_iter();
    copy.join(BASE_FILE).is_file()
        && all.all(|e| e.is_ok_and(ours))
        && files.iter().all(|(f, _)| {
            let of = |dir: &Path| std::fs::read(dir.join(f)).ok();
            of(copy) == of(bundle)
        })
}

/// 앱에 든 것과 같아진 사본을 치운다. 옮긴 뒤에 지워서 반만 지워진 사본을 쓰는 일이 없다.
pub(crate) fn drop_if_same(copy: &Path, bundle: &Path) {
    let gone = beside(copy, "old");
    if is_same(copy, bundle) && std::fs::rename(copy, &gone).is_ok() {
        let _ = std::fs::remove_dir_all(&gone);
    }
}

fn remove(copy: &Path, path: &str) -> AppResult<()> {
    std::fs::remove_file(stays_inside(copy, path)?).map_err(io)?;
    let mut dirs = Path::new(path).ancestors().skip(1);
    while let Some(dir) = dirs.next().filter(|d| !d.as_os_str().is_empty()) {
        if std::fs::remove_dir(copy.join(dir)).is_err() {
            break;
        }
    }
    Ok(())
}

fn follow(copy: &Path, bundle: &Path) -> AppResult<()> {
    let Ok(text) = std::fs::read_to_string(copy.join(BASE_FILE)) else {
        return Ok(());
    };
    let base: Hashes = serde_json::from_str(&text).map_err(AppError::internal)?;
    let (now, mine) = (hashes(bundle)?, hashes(copy)?);
    if base == now {
        return Ok(());
    }
    let mut next = now.clone();
    let mut failed = |path: &String, e: AppError| {
        tracing::warn!(copy = %copy.display(), path, error = %e, "skill file was not brought up to date");
        match base.get(path) {
            Some(old) => next.insert(path.clone(), old.clone()),
            None => next.remove(path),
        };
    };
    let left_alone = |path: &str| mine.get(path) == base.get(path);
    // 고친 SKILL.md 는 앱에서 없어진 파일을 아직 쓸 수 있다
    if left_alone(SKILL_FILE) {
        let gone = mine.keys().filter(|p| !now.contains_key(*p));
        for path in gone.filter(|p| left_alone(p)) {
            if let Err(e) = remove(copy, path) {
                failed(path, e);
            }
        }
    }
    let have = files_in(copy);
    let newer = now.iter().filter(|(p, hash)| base.get(*p) != Some(*hash));
    for (path, _) in newer.filter(|(p, _)| left_alone(p)) {
        let put = stays_inside(copy, path).and_then(|file| {
            let taken = !base.contains_key(path)
                && (std::fs::symlink_metadata(&file).is_ok()
                    || have.iter().any(|(f, _)| clashes(f, path)));
            if taken {
                return Ok(());
            }
            replace(&file, |tmp| std::fs::copy(bundle.join(path), tmp).map(drop))
        });
        if let Err(e) = put {
            failed(path, e);
        }
    }
    write_base(copy, &next)
}

impl SharedSkills {
    /// 앱이 켜질 때 한 번.
    pub fn follow_bundle(&self) {
        let ids = self.get().user_ids();
        for id in ids.iter().filter(|id| is_role_skill(id)) {
            let (copy, bundle) = (self.user_dir.join(id), self.code_dir.join(id));
            if !bundle.is_dir() {
                continue;
            }
            match follow(&copy, &bundle) {
                Ok(()) => drop_if_same(&copy, &bundle),
                Err(e) => {
                    tracing::warn!(id, error = %e, "skill copy was not brought up to date")
                }
            }
        }
        self.reload();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "---\ndescription: d\n---\n";

    fn put(dir: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    fn texts(dir: &Path) -> Vec<(String, String)> {
        let text = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        let files = files_in(dir).into_iter();
        files.map(|(p, _)| (p.clone(), text(&p))).collect()
    }

    fn has(dir: &Path, want: &[(&str, &str)]) {
        let want = want.iter().map(|(p, t)| (p.to_string(), t.to_string()));
        assert_eq!(texts(dir), want.collect::<Vec<_>>());
    }

    struct Rig {
        t: tempfile::TempDir,
        bundle: PathBuf,
        copy: PathBuf,
        s: SharedSkills,
    }

    fn rig(files: &[(&str, &str)]) -> Rig {
        let t = tempfile::tempdir().unwrap();
        let bundle = t.path().join("code/role-skills/notes");
        put(
            &bundle,
            &[("SKILL.md", HEAD), ("a.md", "a1"), ("b.md", "b1")],
        );
        put(&bundle, files);
        Rig {
            copy: t.path().join("user/role-skills/notes"),
            s: SharedSkills::new(t.path().join("code"), t.path().join("user")),
            bundle,
            t,
        }
    }

    impl Rig {
        fn edit_a(&self, text: &str) {
            self.s
                .write_role_skill("notes", "a.md", text, Some("a1"))
                .unwrap();
        }

        fn update(&self, gone: &[&str], files: &[(&str, &str)]) {
            for path in gone {
                std::fs::remove_file(self.bundle.join(path)).unwrap();
            }
            put(&self.bundle, files);
            for _ in 0..2 {
                self.s.follow_bundle();
            }
        }
    }

    #[test]
    fn an_app_update_changes_only_the_files_i_left_alone() {
        let r = rig(&[("c.md", "c1"), ("d.md", "d1")]);
        r.edit_a("mine");
        r.s.delete_role_skill_file("notes", "c.md").unwrap();
        r.s.write_role_skill("notes", "e.md", "my e", None).unwrap();
        r.s.write_role_skill("notes", "x/F.md", "my f", None)
            .unwrap();
        r.s.follow_bundle();
        assert_eq!(std::fs::read_to_string(r.copy.join("b.md")).unwrap(), "b1");
        r.update(
            &["d.md"],
            &[
                ("a.md", "a2"),
                ("b.md", "b2"),
                ("c.md", "c2"),
                ("e.md", "e2"),
                ("x/f.md", "f2"),
                ("new/g.md", "g2"),
            ],
        );
        has(
            &r.copy,
            &[
                ("SKILL.md", HEAD),
                ("a.md", "mine"),
                ("b.md", "b2"),
                ("e.md", "my e"),
                ("new/g.md", "g2"),
                ("x/F.md", "my f"),
            ],
        );
        let (text, original) = r.s.role_skill_text("notes", "a.md").unwrap();
        assert_eq!((text.as_str(), original.as_deref()), ("mine", Some("a2")));
    }

    #[test]
    fn a_file_the_app_renames_or_turns_into_a_folder_moves_along() {
        let r = rig(&[("Guide.md", "g"), ("notes", "n"), ("dir/x.md", "x")]);
        r.edit_a("mine");
        std::fs::remove_dir_all(r.bundle.join("dir")).unwrap();
        r.update(
            &["Guide.md", "notes"],
            &[("guide.md", "g"), ("notes/x.md", "n"), ("dir", "d")],
        );
        has(
            &r.copy,
            &[
                ("SKILL.md", HEAD),
                ("a.md", "mine"),
                ("b.md", "b1"),
                ("dir", "d"),
                ("guide.md", "g"),
                ("notes/x.md", "n"),
            ],
        );
    }

    #[test]
    fn my_skill_file_keeps_the_scripts_it_names() {
        let r = rig(&[("scripts/lint.py", "lint")]);
        let mine = format!("{HEAD}Run scripts/lint.py.\n");
        r.s.write_role_skill("notes", "SKILL.md", &mine, Some(HEAD))
            .unwrap();
        r.update(&["scripts/lint.py"], &[("b.md", "b2")]);
        has(
            &r.copy,
            &[
                ("SKILL.md", &mine),
                ("a.md", "a1"),
                ("b.md", "b2"),
                ("scripts/lint.py", "lint"),
            ],
        );
    }

    #[test]
    fn a_copy_that_matches_the_new_app_is_dropped() {
        let r = rig(&[]);
        r.edit_a("a2");
        put(&r.copy, &[(FINDER_FILE, "")]);
        r.update(&[], &[("a.md", "a2"), ("b.md", "b2")]);
        assert!(!r.copy.exists() && !r.s.get().has_user_copy("role-skills/notes"));
        let left = std::fs::read_dir(r.t.path().join("user/role-skills"));
        assert_eq!(left.unwrap().count(), 0);
    }

    #[test]
    fn a_copy_with_a_hidden_file_of_mine_stays() {
        let r = rig(&[]);
        r.edit_a("a2");
        put(&r.copy, &[(".notes.md", "mine")]);
        r.update(&[], &[("a.md", "a2")]);
        assert!(r.copy.join(".notes.md").is_file());
    }

    #[test]
    fn a_new_app_file_never_lands_on_one_the_list_leaves_out() {
        let r = rig(&[]);
        r.edit_a("mine");
        for i in 0..600 {
            put(&r.copy, &[(&format!("data/{i:03}.txt"), "x")]);
        }
        put(&r.copy, &[("scripts/new.py", "mine")]);
        r.update(&[], &[("scripts/new.py", "app")]);
        let kept = std::fs::read_to_string(r.copy.join("scripts/new.py"));
        assert_eq!(kept.unwrap(), "mine");
    }

    #[test]
    fn my_own_skill_and_a_folder_put_there_by_hand_are_left_alone() {
        let r = rig(&[]);
        r.s.create_role_skill("mine", "d").unwrap();
        put(
            &r.copy,
            &[("SKILL.md", HEAD), ("a.md", "a1"), ("b.md", "b1")],
        );
        r.s.reload();
        r.update(&[], &[("c.md", "c")]);
        assert_eq!(files_in(&r.copy).len(), 3);
        assert!(r.s.role_skill_dir("mine").unwrap().is_dir());
    }

    #[test]
    fn a_folder_made_by_hand_while_the_app_runs_is_not_overwritten() {
        let r = rig(&[]);
        put(&r.copy, &[("a.md", "by hand")]);
        let save = |was| r.s.write_role_skill("notes", "a.md", "in app", Some(was));
        assert_eq!(
            save("a1").unwrap_err().key(),
            Some("server.error.role_skill_file_changed")
        );
        let (text, _) = r.s.role_skill_text("notes", "a.md").unwrap();
        assert_eq!(text, "by hand");
        save("by hand").unwrap();
        has(
            &r.copy,
            &[("SKILL.md", HEAD), ("a.md", "in app"), ("b.md", "b1")],
        );
    }

    #[test]
    fn a_skill_file_in_another_encoding_still_marks_the_copy_as_used() {
        let r = rig(&[]);
        r.edit_a("mine");
        std::fs::write(r.copy.join("SKILL.md"), [0xff, 0xfe, b'x', 0]).unwrap();
        r.s.follow_bundle();
        assert_eq!(r.s.role_skill_dir("notes").unwrap(), r.copy);
        assert_eq!(r.s.role_skill_text("notes", "a.md").unwrap().0, "mine");
    }

    #[cfg(unix)] // cfg-allow: 링크는 unix 에서만 만들어 시험한다
    #[test]
    fn a_link_of_mine_is_kept_and_the_other_files_still_follow() {
        let r = rig(&[("refs/r.md", "r1")]);
        r.edit_a("mine");
        let out = r.t.path().join("out");
        put(&out, &[("r.md", "team")]);
        std::fs::remove_dir_all(r.copy.join("refs")).unwrap();
        std::os::unix::fs::symlink(&out, r.copy.join("refs")).unwrap();
        std::os::unix::fs::symlink(out.join("r.md"), r.copy.join("extra.md")).unwrap();
        r.update(
            &[],
            &[
                ("refs/new.md", "n"),
                ("extra.md", "app"),
                ("b.md", "b2"),
                ("z.md", "z"),
            ],
        );
        has(&out, &[("r.md", "team")]);
        has(
            &r.copy,
            &[
                ("SKILL.md", HEAD),
                ("a.md", "mine"),
                ("b.md", "b2"),
                ("z.md", "z"),
            ],
        );
    }
}
