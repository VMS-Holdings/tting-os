//! Run 역할이 고르는 스킬 (`role-skills/<이름>/`). 모델이 폴더째 열어 읽는 글이라 섹션으로 나누지 않는다.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};

use crate::bundle::remember;
use crate::copy::copy_dir;
use crate::head::split_head;
use crate::{SKILL_FILE, SharedSkills, Skills, valid_id};

const GROUP: &str = "role-skills/";
pub const DESCRIPTION_MAX: usize = 1_024;
const TEXT_MAX: u64 = 400_000;
const PATH_MAX: usize = 200;
const FILES_MAX: usize = 500;

pub fn role_id(role: &str) -> String {
    format!("roles/role-{role}")
}

pub fn role_skill_id(name: &str) -> String {
    format!("{GROUP}{name}")
}

pub fn is_role_skill(id: &str) -> bool {
    id.starts_with(GROUP)
}

/// 역할에 든 스킬 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Member {
    pub name: String,
    pub on: bool,
    /// 역할의 기본 스킬 (뺄 수 없고 끄기만 한다)
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillFile {
    pub path: String,
    pub bytes: u64,
    /// 화면에서 고칠 수 있는 글
    pub text: bool,
    /// 앱에 든 것과 다르다 (내가 만든 스킬은 늘 false)
    pub edited: bool,
}

impl Skills {
    pub fn role_skill_names(&self) -> Vec<String> {
        let ids = self.all_ids().into_iter();
        ids.filter_map(|id| id.strip_prefix(GROUP).map(String::from))
            .collect()
    }

    fn defaults(&self, role: &str) -> Vec<(String, bool)> {
        let Some(s) = self.code_skill(&role_id(role)) else {
            return vec![];
        };
        let off = s.head.names("skills_off");
        let names = s.head.names("skills").into_iter();
        names.map(|n| (n.clone(), !off.contains(&n))).collect()
    }

    /// 기본 스킬, 더한 스킬 순서. `set` 은 `roles.<역할>.skills` 이고, 폴더가 없는 이름은 뺀다.
    pub fn role_members(&self, role: &str, set: &BTreeMap<String, bool>) -> Vec<Member> {
        let defaults = self.defaults(role);
        let added = set
            .iter()
            .filter(|(n, _)| !defaults.iter().any(|(d, _)| d == *n))
            .map(|(n, on)| (n.clone(), *on, false));
        let own = defaults.iter().map(|(n, on)| {
            let on = set.get(n).copied().unwrap_or(*on);
            (n.clone(), on, true)
        });
        own.chain(added)
            .filter(|(n, ..)| self.dir(&role_skill_id(n)).is_some())
            .map(|(name, on, default)| Member { name, on, default })
            .collect()
    }

    /// Run 을 맡기는 쪽이 역할을 고를 때 읽는 목록. 내 역할은 화면에서 붙인 이름으로 알린다.
    pub fn role_choices(&self, roles: &[(&str, Option<&str>)]) -> String {
        let line = |(r, title): &(&str, Option<&str>)| {
            let about = title.map(String::from);
            let about = about.or_else(|| self.description(&role_id(r)));
            format!("- `{r}`: {}", about.unwrap_or_default())
        };
        roles.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// Run 의 역할 규칙 뒤에 붙는 목록: 켠 스킬의 설명과 `SKILL.md` 경로.
    pub fn role_skill_list(&self, members: &[Member]) -> Option<String> {
        let lines: Vec<String> = members
            .iter()
            .filter(|m| m.on)
            .filter_map(|m| {
                let id = role_skill_id(&m.name);
                let file = self.dir(&id)?.join(SKILL_FILE);
                let about = self.description(&id).unwrap_or_default();
                Some(format!("- {}: {about} `{}`", m.name, file.display()))
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

pub(crate) fn io(e: std::io::Error) -> AppError {
    AppError::internal(e)
}

/// 스킬 폴더 안의 상대 경로만. 밖으로 나가거나 숨은 파일, Windows 에서 다른 파일이 되는 이름은 거절한다.
fn check_path(path: &str) -> AppResult<()> {
    let plain = |c: Component| match c {
        Component::Normal(n) => {
            let n = n.to_string_lossy();
            !n.starts_with('.') && !n.ends_with(['.', ' '])
        }
        _ => false,
    };
    let ok = !path.is_empty()
        && path.len() <= PATH_MAX
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && !path.split('/').any(str::is_empty)
        && Path::new(path).components().all(plain);
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid(format!("bad file path: {path}")))
    }
}

/// 한 폴더에 함께 둘 수 없는 두 경로: 대소문자만 다르거나(macOS · Windows 에서는 같은 파일) 파일 아래의 파일.
pub(crate) fn clashes(have: &str, path: &str) -> bool {
    let mut parts = have.split('/').zip(path.split('/'));
    match parts.find(|(a, b)| a != b) {
        Some((a, b)) => a.to_lowercase() == b.to_lowercase(),
        None => have != path,
    }
}

/// 이 경로까지 가는 길에 폴더 밖을 가리키는 링크가 없는가.
pub(crate) fn stays_inside(root: &Path, path: &str) -> AppResult<PathBuf> {
    check_path(path)?;
    let root = std::fs::canonicalize(root).map_err(io)?;
    let full = root.join(path);
    let near = full
        .ancestors()
        .find(|p| std::fs::symlink_metadata(p).is_ok())
        .unwrap_or(&root);
    match std::fs::canonicalize(near) {
        Ok(p) if p.starts_with(&root) => Ok(full),
        _ => Err(AppError::invalid(format!("bad file path: {path}"))),
    }
}

pub(crate) fn files_in(dir: &Path) -> Vec<(String, u64)> {
    let walk = walkdir::WalkDir::new(dir)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('.'));
    walk.flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let rel = e.path().strip_prefix(dir).ok()?;
            let bytes = e.metadata().ok()?.len();
            Some((rel.to_string_lossy().replace('\\', "/"), bytes))
        })
        .take(FILES_MAX)
        .collect()
}

fn text_of(file: &Path) -> Option<String> {
    let small = std::fs::metadata(file).ok()?.len() <= TEXT_MAX;
    small.then(|| std::fs::read_to_string(file).ok()).flatten()
}

pub(crate) fn same_dirs(a: &Path, b: &Path) -> bool {
    let (x, y) = (files_in(a), files_in(b));
    let same =
        |(f, _): &(String, u64)| std::fs::read(a.join(f)).ok() == std::fs::read(b.join(f)).ok();
    x == y && x.iter().all(same)
}

/// `SKILL.md` 는 모델이 고를 때 읽는 설명이 있어야 한다.
fn check_skill_file(text: &str) -> AppResult<()> {
    let about = split_head(text).0.field("description").unwrap_or_default();
    if about.is_empty() || about.chars().count() > DESCRIPTION_MAX {
        return Err(AppError::invalid(format!(
            "SKILL.md needs a description of 1–{DESCRIPTION_MAX} characters between the `---` lines"
        ))
        .with_key("server.error.role_skill_description", Default::default()));
    }
    Ok(())
}

impl SharedSkills {
    fn id_of(name: &str) -> AppResult<String> {
        let id = role_skill_id(name);
        if valid_id(&id) {
            Ok(id)
        } else {
            Err(AppError::invalid(format!("invalid skill name: {name}")))
        }
    }

    /// 지금 쓰는 폴더: 고친 사본이 있으면 사본.
    pub fn role_skill_dir(&self, name: &str) -> AppResult<PathBuf> {
        let id = Self::id_of(name)?;
        let dir = self.get().dir(&id).map(Path::to_path_buf);
        dir.ok_or_else(|| AppError::not_found(format!("skill {name}")))
    }

    /// 사용자 폴더(`~/.tting/skills/role-skills/<이름>`). 아직 없을 수 있다.
    pub fn role_skill_copy(&self, name: &str) -> AppResult<PathBuf> {
        Ok(self.user_dir.join(Self::id_of(name)?))
    }

    fn bundled(&self, name: &str) -> AppResult<Option<PathBuf>> {
        let dir = self.code_dir.join(Self::id_of(name)?);
        Ok(dir.join(SKILL_FILE).is_file().then_some(dir))
    }

    pub fn role_skill_files(&self, name: &str) -> AppResult<Vec<SkillFile>> {
        let dir = self.role_skill_dir(name)?;
        let original = self.bundled(name)?.filter(|b| *b != dir);
        let files = files_in(&dir).into_iter();
        Ok(files
            .map(|(path, bytes)| SkillFile {
                text: text_of(&dir.join(&path)).is_some(),
                edited: original.as_ref().is_some_and(|o| {
                    std::fs::read(o.join(&path)).ok() != std::fs::read(dir.join(&path)).ok()
                }),
                path,
                bytes,
            })
            .collect())
    }

    /// `(지금 글, 앱에 든 원래 글)`. 내가 만든 스킬 · 더한 파일은 원래 글이 없다.
    pub fn role_skill_text(&self, name: &str, path: &str) -> AppResult<(String, Option<String>)> {
        let file = stays_inside(&self.role_skill_dir(name)?, path)?;
        if !file.is_file() {
            return Err(AppError::not_found(format!("{name}/{path}")));
        }
        let text = text_of(&file).ok_or_else(|| {
            AppError::invalid(format!("{path} is not a text file that can be edited"))
        })?;
        let original = self.bundled(name)?.and_then(|o| text_of(&o.join(path)));
        Ok((text, original))
    }

    /// 앱에 든 스킬이면 사본을 만들어 그 안의 파일을 바꾼다. 사본이 원래와 같아지면 사본을 치운다.
    fn change(&self, name: &str, f: impl FnOnce(&Path) -> AppResult<()>) -> AppResult<()> {
        let copy = self.role_skill_copy(name)?;
        let original = self.bundled(name)?;
        if !copy.join(SKILL_FILE).is_file() {
            let Some(o) = &original else {
                return Err(AppError::not_found(format!("skill {name}")));
            };
            copy_dir(o, &copy)?;
            remember(&copy, o)?;
        }
        let done = f(&copy);
        if original.is_some_and(|o| same_dirs(&o, &copy)) {
            std::fs::remove_dir_all(&copy).map_err(io)?;
        }
        self.reload();
        done
    }

    /// 고치는 파일이 화면에서 읽은 글(`was`) 그대로인가. `was` 가 없으면 새 파일이다.
    fn check_was(&self, name: &str, path: &str, was: Option<&str>) -> AppResult<()> {
        let dir = self.role_skill_dir(name)?;
        let file = stays_inside(&dir, path)?;
        let near = files_in(&dir).into_iter().find(|(f, _)| clashes(f, path));
        let there = near.map(|(f, _)| f).or_else(|| {
            let new = was.is_none() && std::fs::symlink_metadata(&file).is_ok();
            new.then(|| path.to_string())
        });
        if let Some(there) = there {
            let e = AppError::conflict(format!("{there} is already in the skill"));
            return Err(e.keyed("server.error.role_skill_file_exists", "path", there));
        }
        if was.is_some_and(|w| text_of(&file).as_deref() != Some(w)) {
            let e = AppError::conflict(format!("{path} changed in the meantime; read it again"));
            return Err(e.keyed("server.error.role_skill_file_changed", "path", path));
        }
        Ok(())
    }

    pub fn write_role_skill(
        &self,
        name: &str,
        path: &str,
        text: &str,
        was: Option<&str>,
    ) -> AppResult<()> {
        self.check_was(name, path, was)?;
        if text.len() as u64 > TEXT_MAX {
            return Err(AppError::invalid(format!(
                "a skill file is limited to {TEXT_MAX} bytes"
            )));
        }
        if path == SKILL_FILE {
            check_skill_file(text)?;
        }
        self.change(name, |dir| {
            let file = stays_inside(dir, path)?;
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(io)?;
            }
            std::fs::write(&file, text).map_err(io)
        })
    }

    pub fn delete_role_skill_file(&self, name: &str, path: &str) -> AppResult<()> {
        if path == SKILL_FILE {
            return Err(AppError::invalid("a skill needs its SKILL.md"));
        }
        let files = files_in(&self.role_skill_dir(name)?);
        if !files.iter().any(|(f, _)| f == path) {
            return Err(AppError::not_found(format!("{name}/{path}")));
        }
        self.change(name, |dir| {
            std::fs::remove_file(stays_inside(dir, path)?).map_err(io)
        })
    }

    /// 새 스킬의 빈 폴더. 채운 뒤 `finish_role_skill` 을 부른다.
    pub fn new_role_skill(&self, name: &str) -> AppResult<PathBuf> {
        let copy = self.role_skill_copy(name)?;
        if self.bundled(name)?.is_some() || copy.exists() {
            return Err(
                AppError::conflict(format!("a skill named {name} already exists")).keyed(
                    "server.error.role_skill_exists",
                    "name",
                    name,
                ),
            );
        }
        std::fs::create_dir_all(&copy).map_err(io)?;
        Ok(copy)
    }

    /// 채운 폴더를 확인해 쓰기 시작한다. 스킬이 되지 못하면 폴더를 치운다.
    pub fn finish_role_skill(&self, name: &str, filled: AppResult<()>) -> AppResult<()> {
        let copy = self.role_skill_copy(name)?;
        let done = filled
            .and_then(|()| check_skill_file(&text_of(&copy.join(SKILL_FILE)).unwrap_or_default()));
        if done.is_err() {
            std::fs::remove_dir_all(&copy).map_err(io)?;
        }
        self.reload();
        done
    }

    pub fn create_role_skill(&self, name: &str, about: &str) -> AppResult<()> {
        let dir = self.new_role_skill(name)?;
        let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
        let quoted = about.replace('\\', "\\\\").replace('"', "\\\"");
        let text = format!("---\nname: {name}\ndescription: \"{quoted}\"\n---\n\n# {name}\n");
        let filled = std::fs::write(dir.join(SKILL_FILE), text).map_err(io);
        self.finish_role_skill(name, filled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn bundle() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills")
    }

    #[test]
    fn every_bundled_skill_belongs_to_a_role_and_can_be_chosen() {
        let s = Skills::load(&bundle(), Path::new("/nonexistent"));
        let roles: Vec<String> = s
            .ids()
            .filter_map(|id| id.strip_prefix("roles/role-").map(String::from))
            .collect();
        assert_eq!(roles.len(), 11);
        let mut used = BTreeSet::new();
        for r in &roles {
            let members = s.role_members(r, &BTreeMap::new());
            assert!(!members.is_empty(), "{r}");
            assert_eq!(members.len(), s.defaults(r).len(), "{r}");
            assert!(
                s.section(&role_id(r), "rules")
                    .unwrap()
                    .contains(&format!("[Role: {r}]"))
            );
            assert!(s.description(&role_id(r)).is_some(), "{r}");
            used.extend(members.into_iter().map(|m| m.name));
        }
        assert_eq!(used.into_iter().collect::<Vec<_>>(), s.role_skill_names());
        for name in s.role_skill_names() {
            let dir = s.dir(&role_skill_id(&name)).unwrap();
            let text = std::fs::read_to_string(dir.join(SKILL_FILE)).unwrap();
            check_skill_file(&text).unwrap();
            assert_eq!(
                split_head(&text).0.field("name").as_deref(),
                Some(name.as_str())
            );
            assert!(!dir.join("evals").exists(), "{name}");
        }
        for name in ["asis-tobe/LICENSE", "paradev/LICENSE.md"] {
            assert!(bundle().join(GROUP).join(name).is_file(), "{name}");
        }
    }

    #[test]
    fn switches_and_added_skills_decide_what_a_run_sees() {
        let s = Skills::load(&bundle(), Path::new("/nonexistent"));
        let on = |set: &BTreeMap<String, bool>| -> Vec<String> {
            let m = s.role_members("developer", set).into_iter();
            m.filter(|m| m.on).map(|m| m.name).collect()
        };
        let first = on(&BTreeMap::new());
        assert!(first.contains(&"pr-workflow".into()) && !first.contains(&"paradev".into()));
        let set = BTreeMap::from([
            ("paradev".to_string(), true),
            ("pr-workflow".to_string(), false),
            ("writing".to_string(), true),
            ("gone".to_string(), true),
        ]);
        let next = on(&set);
        assert!(next.contains(&"paradev".into()) && !next.contains(&"pr-workflow".into()));
        assert_eq!(next.last().map(String::as_str), Some("writing"));
        assert!(!next.contains(&"gone".into()));

        let list = s
            .role_skill_list(&s.role_members("developer", &set))
            .unwrap();
        assert_eq!(list.lines().count(), next.len());
        let line = list.lines().find(|l| l.starts_with("- writing: ")).unwrap();
        assert!(
            line.replace('\\', "/")
                .contains("role-skills/writing/SKILL.md`")
        );
        assert_eq!(s.role_skill_list(&[]), None);
    }

    fn shared() -> (tempfile::TempDir, SharedSkills) {
        let t = tempfile::tempdir().unwrap();
        let code = t.path().join("code/role-skills/notes");
        std::fs::create_dir_all(code.join("scripts")).unwrap();
        std::fs::write(code.join("SKILL.md"), "---\ndescription: d\n---\nbody\n").unwrap();
        std::fs::write(code.join("scripts/a.py"), "print(1)\n").unwrap();
        std::fs::write(code.join("pic.png"), [0xff, 0xfe, 0x00]).unwrap();
        let s = SharedSkills::new(t.path().join("code"), t.path().join("user"));
        (t, s)
    }

    #[test]
    fn editing_makes_a_copy_and_the_original_text_drops_it() {
        let (t, s) = shared();
        let copy = t.path().join("user/role-skills/notes");
        s.write_role_skill("notes", "scripts/a.py", "print(2)\n", Some("print(1)\n"))
            .unwrap();
        assert_eq!(s.role_skill_dir("notes").unwrap(), copy);
        assert_eq!(
            s.role_skill_text("notes", "scripts/a.py").unwrap(),
            ("print(2)\n".into(), Some("print(1)\n".into()))
        );
        let files = s.role_skill_files("notes").unwrap();
        let shown: Vec<_> = files
            .iter()
            .map(|f| (f.path.as_str(), f.text, f.edited))
            .collect();
        assert_eq!(
            shown,
            [
                ("SKILL.md", true, false),
                ("pic.png", false, false),
                ("scripts/a.py", true, true)
            ]
        );
        s.write_role_skill("notes", "scripts/a.py", "print(1)\n", Some("print(2)\n"))
            .unwrap();
        assert!(!copy.exists());

        s.write_role_skill("notes", "references/more.md", "x", None)
            .unwrap();
        assert_eq!(
            s.role_skill_text("notes", "references/more.md").unwrap().1,
            None
        );
        s.delete_role_skill_file("notes", "references/more.md")
            .unwrap();
        assert!(s.role_skill_text("notes", "references/more.md").is_err());
        assert!(s.delete_role_skill_file("notes", "SKILL.md").is_err());
        let head = s.role_skill_text("notes", "SKILL.md").unwrap().0;
        let bare = s.write_role_skill("notes", "SKILL.md", "no head", Some(&head));
        assert_eq!(
            bare.unwrap_err().key(),
            Some("server.error.role_skill_description")
        );
        assert!(s.role_skill_text("notes", "pic.png").is_err());
    }

    #[test]
    fn files_stay_inside_the_skill_folder() {
        let (t, s) = shared();
        std::fs::write(t.path().join("secret"), "x").unwrap();
        for bad in [
            "../secret",
            "/etc/hosts",
            "a/../../secret",
            ".env",
            "a/.git/x",
            "",
            "a//b",
            "c:x",
            "a\\b",
            "SKILL.md.",
            "a /b",
        ] {
            assert!(
                s.write_role_skill("notes", bad, "x", None).is_err(),
                "{bad}"
            );
            assert!(s.role_skill_text("notes", bad).is_err(), "{bad}");
        }
        for bad in ["../notes", "Notes", "", "a/b"] {
            assert!(s.role_skill_dir(bad).is_err(), "{bad}");
        }
    }

    #[cfg(unix)] // cfg-allow: 링크는 unix 에서만 만들어 시험한다
    #[test]
    fn a_link_out_of_the_skill_folder_is_not_followed() {
        let (t, s) = shared();
        let secret = t.path().join("secret");
        std::fs::write(&secret, "x").unwrap();
        s.write_role_skill("notes", "x.md", "x", None).unwrap();
        let copy = s.role_skill_copy("notes").unwrap();
        std::os::unix::fs::symlink(t.path(), copy.join("out")).unwrap();
        std::os::unix::fs::symlink(&secret, copy.join("out.md")).unwrap();
        for path in ["out/secret", "out.md"] {
            for was in [None, Some("x")] {
                assert!(
                    s.write_role_skill("notes", path, "y", was).is_err(),
                    "{path}"
                );
            }
            assert!(s.role_skill_text("notes", path).is_err(), "{path}");
        }
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "x");
    }

    #[test]
    fn a_new_file_never_lands_on_one_that_is_there() {
        let (_t, s) = shared();
        for path in [
            "SKILL.md",
            "skill.md",
            "Scripts/b.py",
            "scripts/A.py",
            "SKILL.md/x",
            "scripts",
        ] {
            let e = s.write_role_skill("notes", path, "", None).unwrap_err();
            assert_eq!(
                e.key(),
                Some("server.error.role_skill_file_exists"),
                "{path}"
            );
        }
        assert!(s.delete_role_skill_file("notes", "Pic.png").is_err());
        assert!(!s.role_skill_copy("notes").unwrap().exists());
        s.write_role_skill("notes", "scripts/b.py", "", None)
            .unwrap();
    }

    #[test]
    fn text_changed_outside_the_app_is_not_overwritten() {
        let (_t, s) = shared();
        s.create_role_skill("mine", "d").unwrap();
        s.write_role_skill("mine", "a.md", "one", None).unwrap();
        let file = s.role_skill_dir("mine").unwrap().join("a.md");
        std::fs::write(&file, "outside").unwrap();
        let e = s.write_role_skill("mine", "a.md", "two", Some("one"));
        assert_eq!(
            e.unwrap_err().key(),
            Some("server.error.role_skill_file_changed")
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "outside");
        s.write_role_skill("mine", "a.md", "two", Some("outside"))
            .unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(
            s.write_role_skill("mine", "a.md", "x", Some("two"))
                .is_err()
        );
    }

    #[test]
    fn a_skill_file_inside_a_skill_is_only_a_file_of_it() {
        let (_t, s) = shared();
        s.create_role_skill("mine", "d").unwrap();
        s.write_role_skill("mine", "examples/SKILL.md", "sample", None)
            .unwrap();
        assert_eq!(s.get().role_skill_names(), ["mine", "notes"]);
        assert_eq!(s.role_skill_files("mine").unwrap().len(), 2);
    }

    #[test]
    fn my_role_is_offered_under_the_name_i_gave_it() {
        let (_t, s) = shared();
        let sections = BTreeMap::from([("rules".to_string(), "do".to_string())]);
        s.write_user("roles/role-mine", &sections, Some("First name"))
            .unwrap();
        let g = s.get();
        assert_eq!(
            g.role_choices(&[("mine", Some("New name")), ("mine", None)]),
            "- `mine`: New name\n- `mine`: First name"
        );
    }

    #[test]
    fn a_new_skill_needs_a_free_name_and_a_description() {
        let (_t, s) = shared();
        assert!(s.create_role_skill("notes", "d").is_err());
        assert!(s.create_role_skill("mine", "  ").is_err());
        assert!(!s.role_skill_copy("mine").unwrap().exists());
        s.create_role_skill("mine", "Use when: \"asked\"\nnow")
            .unwrap();
        let g = s.get();
        assert_eq!(
            g.description("role-skills/mine").as_deref(),
            Some("Use when: \"asked\" now")
        );
        assert_eq!(g.role_skill_names(), ["mine", "notes"]);
    }
}
