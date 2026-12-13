//! 사용자 사본 고치기: 설정 화면이 지침 섹션을 고쳐 쓰거나 원래대로 돌린다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tting_os_base::{AppError, AppResult};

use crate::{SharedSkills, parse_sections};

/// SKILL.md 한 장 (섹션은 파일 순서)
#[derive(Debug, Clone, Default)]
pub struct SkillDoc {
    pub title: String,
    pub description: String,
    pub sections: Vec<(String, String)>,
}

impl SkillDoc {
    pub fn read(path: &Path) -> Option<SkillDoc> {
        let text = std::fs::read_to_string(path).ok()?;
        let description = text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split("\n---").next())
            .and_then(|fm| fm.lines().find_map(|l| l.strip_prefix("description:")))
            .map(|d| d.trim().to_string())
            .unwrap_or_default();
        let (body, map) = parse_sections(&text);
        let title = body
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .unwrap_or_default()
            .trim()
            .to_string();
        let sections = body
            .lines()
            .filter_map(|l| l.strip_prefix("## "))
            .map(str::trim)
            .filter_map(|k| map.get(k).map(|v| (k.to_string(), v.clone())))
            .collect();
        Some(SkillDoc {
            title,
            description,
            sections,
        })
    }

    pub fn section(&self, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// 글이 쓰는 `{{슬롯}}` 이름
pub fn slots_in(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            break;
        };
        out.insert(after[..close].trim().to_string());
        rest = &after[close + 2..];
    }
    out
}

/// `<맥락>/<이름>` (소문자 · 숫자 · `-`) 만 — 경로 밖으로 나가지 못하게
pub fn valid_id(id: &str) -> bool {
    let ok = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    matches!(id.split('/').collect::<Vec<_>>()[..], [a, b] if ok(a) && ok(b))
}

/// 섹션 본문만 바꾼다. 머리말 · 제목 · 다른 섹션 · 순서는 그대로, 없던 키는 끝에 붙인다.
pub fn replace_sections(text: &str, sections: &BTreeMap<String, String>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut done = BTreeSet::new();
    let mut skipping = false;
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let key = h.trim();
            skipping = false;
            if let Some(body) = sections.get(key) {
                out.push(line.to_string());
                out.extend(body.trim().lines().map(str::to_string));
                out.push(String::new());
                done.insert(key.to_string());
                skipping = true;
                continue;
            }
        }
        if !skipping {
            out.push(line.to_string());
        }
    }
    for (k, v) in sections.iter().filter(|(k, _)| !done.contains(*k)) {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        out.push(format!("## {k}"));
        out.extend(v.trim().lines().map(str::to_string));
        out.push(String::new());
    }
    let mut s = out.join("\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn copy_dir(from: &Path, to: &Path) -> AppResult<()> {
    for e in walkdir::WalkDir::new(from).into_iter().flatten() {
        let Ok(rel) = e.path().strip_prefix(from) else {
            continue;
        };
        let dest = to.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&dest).map_err(AppError::internal)?;
        } else {
            std::fs::copy(e.path(), &dest).map_err(AppError::internal)?;
        }
    }
    Ok(())
}

impl SharedSkills {
    pub fn code_file(&self, id: &str) -> PathBuf {
        self.code_dir.join(id).join("SKILL.md")
    }

    pub fn user_file(&self, id: &str) -> PathBuf {
        self.user_dir.join(id).join("SKILL.md")
    }

    /// 사본에 섹션을 써 넣고 다시 읽는다. 사본이 없으면 번들 폴더를 통째로 복사한다
    /// (`{{skill_dir}}` 가 가리키는 스크립트도 같이). 번들이 없는 내 스킬은 `new_title` 로 새로 만든다.
    pub fn write_user(
        &self,
        id: &str,
        sections: &BTreeMap<String, String>,
        new_title: Option<&str>,
    ) -> AppResult<()> {
        if !valid_id(id) {
            return Err(AppError::invalid(format!("잘못된 스킬 id: {id}")));
        }
        let user = self.user_file(id);
        let dir = self.user_dir.join(id);
        if !user.is_file() {
            let code = self.code_dir.join(id);
            if code.join("SKILL.md").is_file() {
                copy_dir(&code, &dir)?;
            } else {
                let Some(title) = new_title else {
                    return Err(AppError::not_found(format!("스킬 {id}")));
                };
                std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
                let name = id.rsplit('/').next().unwrap_or(id);
                let head = format!(
                    "---\nname: {name}\ndescription: {}\n---\n# {}\n",
                    title.replace('\n', " "),
                    title.replace('\n', " ")
                );
                std::fs::write(&user, head).map_err(AppError::internal)?;
            }
        }
        let text = std::fs::read_to_string(&user).map_err(AppError::internal)?;
        let next = replace_sections(&text, sections);
        let tmp = user.with_extension("md.tmp");
        std::fs::write(&tmp, next).map_err(AppError::internal)?;
        std::fs::rename(&tmp, &user).map_err(AppError::internal)?;
        self.reload();
        Ok(())
    }

    /// 사본을 지우고 다시 읽는다 (번들 원본으로 돌아간다)
    pub fn remove_user(&self, id: &str) -> AppResult<()> {
        if !valid_id(id) {
            return Err(AppError::invalid(format!("잘못된 스킬 id: {id}")));
        }
        let dir = self.user_dir.join(id);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(AppError::internal)?;
        }
        self.reload();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\nname: x\ndescription: 설명\n---\n# 제목\n\n머리 글\n\n## rules\n원래 {{ref}}\n둘째 줄\n\n## other\n그대로\n";

    #[test]
    fn replaces_only_named_sections_and_keeps_order() {
        let mut m = BTreeMap::new();
        m.insert("rules".to_string(), "새 글 {{ref}}".to_string());
        m.insert("extra".to_string(), "붙임".to_string());
        let out = replace_sections(SKILL, &m);
        assert!(out.starts_with("---\nname: x\ndescription: 설명\n---\n# 제목\n\n머리 글\n\n## rules\n새 글 {{ref}}\n\n## other\n그대로\n"));
        assert!(out.ends_with("## extra\n붙임\n"));
        assert!(!out.contains("원래"));
    }

    #[test]
    fn reads_doc_slots_and_ids() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("SKILL.md");
        std::fs::write(&f, SKILL).unwrap();
        let d = SkillDoc::read(&f).unwrap();
        assert_eq!((d.title.as_str(), d.description.as_str()), ("제목", "설명"));
        assert_eq!(
            d.sections
                .iter()
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>(),
            ["rules", "other"]
        );
        assert_eq!(
            slots_in(d.section("rules").unwrap()),
            BTreeSet::from(["ref".to_string()])
        );
        assert!(valid_id("roles/role-reviewer"));
        for bad in ["../x/y", "roles/../a", "a", "a/b/c", "Roles/x", "a/"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn write_copies_bundle_then_reset_restores() {
        let code = tempfile::tempdir().unwrap();
        let user = tempfile::tempdir().unwrap();
        let cdir = code.path().join("roles/role-dev");
        std::fs::create_dir_all(cdir.join("scripts")).unwrap();
        std::fs::write(cdir.join("SKILL.md"), SKILL).unwrap();
        std::fs::write(cdir.join("scripts/a.mjs"), "x").unwrap();
        let s = SharedSkills::new(code.path().into(), user.path().into());
        let mut m = BTreeMap::new();
        m.insert("rules".to_string(), "고친 {{ref}}".to_string());
        s.write_user("roles/role-dev", &m, None).unwrap();
        assert!(user.path().join("roles/role-dev/scripts/a.mjs").is_file());
        assert_eq!(
            s.get().section("roles/role-dev", "rules"),
            Some("고친 {{ref}}")
        );
        s.remove_user("roles/role-dev").unwrap();
        assert!(
            s.get()
                .section("roles/role-dev", "rules")
                .unwrap()
                .starts_with("원래")
        );
        // 번들이 없는 내 스킬
        assert!(s.write_user("roles/role-mine", &m, None).is_err());
        s.write_user("roles/role-mine", &m, Some("내 역할"))
            .unwrap();
        assert_eq!(
            s.get().section("roles/role-mine", "rules"),
            Some("고친 {{ref}}")
        );
    }
}
