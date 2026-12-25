//! 앱이 바뀌면 역할 스킬 사본에서 손대지 않은 파일만 새 것으로 맞춘다. 사본을 만들 때의 앱 파일 해시(`.base.json`)와 견준다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex};

use crate::roles::{clashes, files_in, io, same_dirs, stays_inside};
use crate::{SharedSkills, is_role_skill};

const BASE_FILE: &str = ".base.json";

type Hashes = BTreeMap<String, String>;

fn hashes(dir: &Path) -> AppResult<Hashes> {
    let hash = |(path, _): (String, u64)| {
        let bytes = std::fs::read(dir.join(&path)).map_err(io)?;
        Ok((path, sha256_hex(bytes)))
    };
    files_in(dir).into_iter().map(hash).collect()
}

fn write(copy: &Path, base: &Hashes) -> AppResult<()> {
    let text = serde_json::to_string_pretty(base).map_err(AppError::internal)?;
    std::fs::write(copy.join(BASE_FILE), text).map_err(io)
}

pub(crate) fn remember(copy: &Path, bundle: &Path) -> AppResult<()> {
    write(copy, &hashes(bundle)?)
}

fn follow(copy: &Path, bundle: &Path) -> AppResult<()> {
    let Ok(text) = std::fs::read_to_string(copy.join(BASE_FILE)) else {
        return Ok(());
    };
    let base: Hashes = serde_json::from_str(&text).map_err(AppError::internal)?;
    let (now, mine) = (hashes(bundle)?, hashes(copy)?);
    let paths: BTreeSet<&String> = base.keys().chain(now.keys()).collect();
    for path in paths {
        let touched = mine.get(path) != base.get(path);
        if touched || now.get(path) == base.get(path) || mine.keys().any(|m| clashes(m, path)) {
            continue;
        }
        let file = stays_inside(copy, path)?;
        if !now.contains_key(path) {
            std::fs::remove_file(file).map_err(io)?;
            continue;
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::copy(bundle.join(path), file).map_err(io)?;
    }
    write(copy, &now)
}

impl SharedSkills {
    /// 앱이 켜질 때 한 번. 앱에 든 것과 같아진 사본은 치운다.
    pub fn follow_bundle(&self) {
        let ids = self.get().user_ids();
        for id in ids.iter().filter(|id| is_role_skill(id)) {
            let (copy, bundle) = (self.user_dir.join(id), self.code_dir.join(id));
            if !bundle.is_dir() {
                continue;
            }
            let done = follow(&copy, &bundle).and_then(|()| {
                if same_dirs(&bundle, &copy) {
                    std::fs::remove_dir_all(&copy).map_err(io)?;
                }
                Ok(())
            });
            if let Err(e) = done {
                tracing::warn!(id, error = %e, "skill copy was not brought up to date");
            }
        }
        self.reload();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const HEAD: &str = "---\ndescription: d\n---\n";

    fn put(dir: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    fn rig() -> (tempfile::TempDir, PathBuf, PathBuf, SharedSkills) {
        let t = tempfile::tempdir().unwrap();
        let bundle = t.path().join("code/role-skills/notes");
        let copy = t.path().join("user/role-skills/notes");
        put(
            &bundle,
            &[
                ("SKILL.md", HEAD),
                ("a.md", "a1"),
                ("b.md", "b1"),
                ("c.md", "c1"),
                ("d.md", "d1"),
            ],
        );
        let s = SharedSkills::new(t.path().join("code"), t.path().join("user"));
        (t, bundle, copy, s)
    }

    #[test]
    fn an_app_update_changes_only_the_files_i_left_alone() {
        let (_t, bundle, copy, s) = rig();
        s.write_role_skill("notes", "a.md", "mine", Some("a1"))
            .unwrap();
        s.delete_role_skill_file("notes", "c.md").unwrap();
        s.write_role_skill("notes", "e.md", "my e", None).unwrap();
        s.write_role_skill("notes", "x/F.md", "my f", None).unwrap();
        s.follow_bundle();
        assert_eq!(std::fs::read_to_string(copy.join("b.md")).unwrap(), "b1");

        put(
            &bundle,
            &[
                ("a.md", "a2"),
                ("b.md", "b2"),
                ("c.md", "c2"),
                ("e.md", "e2"),
                ("x/f.md", "f2"),
                ("new/g.md", "g2"),
            ],
        );
        std::fs::remove_file(bundle.join("d.md")).unwrap();
        for _ in 0..2 {
            s.follow_bundle();
            let texts: BTreeMap<String, String> = files_in(&copy)
                .into_iter()
                .map(|(p, _)| (p.clone(), std::fs::read_to_string(copy.join(p)).unwrap()))
                .collect();
            let want = [
                ("SKILL.md", HEAD),
                ("a.md", "mine"),
                ("b.md", "b2"),
                ("e.md", "my e"),
                ("new/g.md", "g2"),
                ("x/F.md", "my f"),
            ];
            assert_eq!(
                texts,
                want.map(|(p, t)| (p.to_string(), t.to_string())).into()
            );
        }
        let (text, original) = s.role_skill_text("notes", "a.md").unwrap();
        assert_eq!((text.as_str(), original.as_deref()), ("mine", Some("a2")));
    }

    #[test]
    fn a_copy_that_matches_the_new_app_is_dropped() {
        let (_t, bundle, copy, s) = rig();
        s.write_role_skill("notes", "a.md", "a2", Some("a1"))
            .unwrap();
        put(&bundle, &[("a.md", "a2"), ("b.md", "b2")]);
        s.follow_bundle();
        assert!(!copy.exists() && !s.get().has_user_copy("role-skills/notes"));
    }

    #[test]
    fn my_own_skill_and_a_folder_put_there_by_hand_are_left_alone() {
        let (t, _bundle, _copy, s) = rig();
        s.create_role_skill("mine", "d").unwrap();
        let hand = t.path().join("user/role-skills/notes");
        put(&hand, &[("SKILL.md", HEAD), ("b.md", "old")]);
        s.reload();
        s.follow_bundle();
        assert_eq!(files_in(&hand).len(), 2);
        assert!(s.role_skill_dir("mine").unwrap().is_dir());
    }
}
