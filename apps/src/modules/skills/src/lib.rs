//! 내장 시스템 프롬프트 (`skills/<맥락>/<이름>/SKILL.md`).
//!
//! - 사용자 사본(`~/.tting/skills/...`)을 먼저 읽고, 파일·`## 키` 섹션이 없거나 슬롯이 깨졌으면
//!   번들 원본으로 폴백한다.
//! - MCP 도구 설명 · 인자 설명도 코드가 아니라 여기 `## <도구>` · `## <도구>.args.<인자>` 섹션에 둔다.
//! - 모델이 돌려줄 JSON 형식은 여기 두지 않는다. 각 크레이트의 `schema.rs` 상수다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use tting_task_manager_base::{AppError, AppResult};

mod bundle;
mod copy;
mod head;
mod roles;
pub use copy::{SkillDoc, replace_sections, slots_in, valid_id};
pub use head::{Head, split_head};
pub use roles::{Member, SkillFile, is_role_skill, role_id, role_skill_id};

pub(crate) const SKILL_FILE: &str = "SKILL.md";

#[derive(Debug, Clone, Default)]
pub struct Skill {
    pub dir: PathBuf,
    pub head: Head,
    pub sections: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Skills {
    code: BTreeMap<String, Skill>,
    user: BTreeMap<String, Skill>,
}

impl Skills {
    pub fn load(code_dir: &Path, user_dir: &Path) -> Self {
        Self {
            code: scan(code_dir),
            user: scan(user_dir),
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.code.keys().map(String::as_str)
    }

    /// 번들 스킬과 사용자가 만든 것까지.
    pub fn all_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.code.keys().chain(self.user.keys()).cloned().collect();
        ids.sort();
        ids.dedup();
        ids
    }

    pub(crate) fn user_ids(&self) -> Vec<String> {
        self.user.keys().cloned().collect()
    }

    pub fn dir(&self, id: &str) -> Option<&Path> {
        self.user
            .get(id)
            .or_else(|| self.code.get(id))
            .map(|s| s.dir.as_path())
    }

    /// 머리말의 `description`. 사용자 사본에 없으면 원본.
    pub fn description(&self, id: &str) -> Option<String> {
        let of = |s: Option<&Skill>| s?.head.field("description");
        of(self.user.get(id)).or_else(|| of(self.code.get(id)))
    }

    /// `## key` 섹션. 사용자 사본에 없으면 원본.
    pub fn section(&self, id: &str, key: &str) -> Option<&str> {
        self.user
            .get(id)
            .and_then(|s| s.sections.get(key))
            .or_else(|| self.code.get(id).and_then(|s| s.sections.get(key)))
            .map(String::as_str)
    }

    pub fn require_section(&self, id: &str, key: &str) -> AppResult<&str> {
        self.section(id, key)
            .ok_or_else(|| AppError::internal(format!("skill section missing: {id} ## {key}")))
    }

    /// 섹션을 슬롯으로 채운다. 사용자 사본의 슬롯이 깨졌으면 원본으로 다시 한다.
    /// 값이 `None` 인 슬롯이 든 줄은 통째로 뺀다.
    pub fn render(&self, id: &str, key: &str, slots: &Slots) -> AppResult<String> {
        if let Some(user) = self.user.get(id).and_then(|s| s.sections.get(key)) {
            if let Ok(out) = render_template(user, slots) {
                return Ok(out);
            }
            tracing::warn!(
                id,
                key,
                "user skill copy has bad slots, using bundled skill"
            );
        }
        let tpl = self
            .code
            .get(id)
            .and_then(|s| s.sections.get(key))
            .ok_or_else(|| AppError::internal(format!("skill section missing: {id} ## {key}")))?;
        render_template(tpl, slots)
    }

    /// 사용자 사본이 아니라 원본만 (테스트·doctor 용).
    pub fn code_skill(&self, id: &str) -> Option<&Skill> {
        self.code.get(id)
    }

    pub fn has_user_copy(&self, id: &str) -> bool {
        self.user.contains_key(id)
    }

    /// 사람이 볼 HTML 을 만들 때의 규칙. 일반 대화 · 할 일 대화 · Run 의 규칙 뒤에 붙는다.
    pub fn page_rules(&self) -> AppResult<String> {
        let dir = self.dir(PAGES).map(|d| d.to_string_lossy().to_string());
        self.render(
            PAGES,
            "rules",
            &slots! {"skill_dir" => dir.unwrap_or_default()},
        )
    }
}

pub type Slots = BTreeMap<String, Option<String>>;

pub const PAGES: &str = "app-sessions/visualization-html";

#[macro_export]
macro_rules! slots {
    ($($k:expr => $v:expr),* $(,)?) => {{
        let mut m = $crate::Slots::new();
        $( m.insert($k.to_string(), $crate::IntoSlot::into_slot($v)); )*
        m
    }};
}

pub trait IntoSlot {
    fn into_slot(self) -> Option<String>;
}
impl IntoSlot for String {
    fn into_slot(self) -> Option<String> {
        Some(self)
    }
}
impl IntoSlot for &str {
    fn into_slot(self) -> Option<String> {
        Some(self.to_string())
    }
}
impl IntoSlot for &String {
    fn into_slot(self) -> Option<String> {
        Some(self.clone())
    }
}
impl<T: ToString> IntoSlot for Option<T> {
    fn into_slot(self) -> Option<String> {
        self.map(|v| v.to_string())
    }
}

/// `{{slot}}` 치환. 모르는 슬롯이 남으면 오류.
pub fn render_template(tpl: &str, slots: &Slots) -> AppResult<String> {
    let mut out_lines = Vec::new();
    'line: for line in tpl.lines() {
        let mut cur = line.to_string();
        let mut start = 0;
        while let Some(open) = cur[start..].find("{{") {
            let open = start + open;
            let Some(close) = cur[open..].find("}}") else {
                break;
            };
            let close = open + close;
            let name = cur[open + 2..close].trim().to_string();
            match slots.get(&name) {
                Some(Some(v)) => {
                    cur.replace_range(open..close + 2, v);
                    start = open + v.len();
                }
                Some(None) => continue 'line,
                None => return Err(AppError::internal(format!("unknown slot: {{{{{name}}}}}"))),
            }
        }
        out_lines.push(cur);
    }
    Ok(out_lines.join("\n").trim().to_string())
}

fn scan(root: &Path) -> BTreeMap<String, Skill> {
    let mut out = BTreeMap::new();
    if !root.is_dir() {
        return out;
    }
    for entry in walkdir::WalkDir::new(root)
        .max_depth(4)
        .into_iter()
        .flatten()
    {
        if entry.file_name() != SKILL_FILE {
            continue;
        }
        let Some(dir) = entry.path().parent() else {
            continue;
        };
        let Ok(rel) = dir.strip_prefix(root) else {
            continue;
        };
        let id = rel.to_string_lossy().replace('\\', "/");
        if is_role_skill(&id) && !valid_id(&id) {
            continue;
        }
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let (_, sections) = parse_sections(&text);
        out.insert(
            id,
            Skill {
                dir: dir.to_path_buf(),
                head: split_head(&text).0,
                sections,
            },
        );
    }
    out
}

/// `## key` 로 나눈다. 머리말(`---`)을 뺀 본문과 섹션을 돌려준다.
pub fn parse_sections(text: &str) -> (String, BTreeMap<String, String>) {
    let (_, text) = split_head(text);
    let mut sections = BTreeMap::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            if let Some((k, v)) = cur.take() {
                sections.insert(k, v.trim().to_string());
            }
            cur = Some((h.trim().to_string(), String::new()));
            continue;
        }
        if let Some((_, v)) = &mut cur {
            v.push_str(line);
            v.push('\n');
        }
    }
    if let Some((k, v)) = cur {
        sections.insert(k, v.trim().to_string());
    }
    (text.trim().to_string(), sections)
}

/// 서버가 들고 다니는, 다시 읽을 수 있는 스킬 묶음.
#[derive(Clone)]
pub struct SharedSkills {
    inner: Arc<RwLock<Skills>>,
    code_dir: PathBuf,
    user_dir: PathBuf,
}

impl SharedSkills {
    pub fn new(code_dir: PathBuf, user_dir: PathBuf) -> Self {
        let s = Skills::load(&code_dir, &user_dir);
        Self {
            inner: Arc::new(RwLock::new(s)),
            code_dir,
            user_dir,
        }
    }

    pub fn reload(&self) {
        let s = Skills::load(&self.code_dir, &self.user_dir);
        *self.inner.write().expect("skills lock") = s;
    }

    pub fn get(&self) -> std::sync::RwLockReadGuard<'_, Skills> {
        self.inner.read().expect("skills lock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omits_null_lines_and_rejects_unknown() {
        let tpl = "할 일 {{ref}}\n출처: {{url}}\n끝";
        let s = slots! { "ref" => "#A", "url" => None::<String> };
        assert_eq!(render_template(tpl, &s).unwrap(), "할 일 #A\n끝");
        assert!(render_template("{{nope}}", &s).is_err());
    }

    #[test]
    fn bundled_skills_hold_no_answer_format() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let s = Skills::load(&dir, Path::new("/nonexistent"));
        assert!(s.ids().count() > 40);
        for (id, skill) in &s.code {
            let bad = skill.sections.keys().find(|k| k.ends_with(".schema"));
            assert_eq!(bad, None, "{id}");
        }
    }

    /// 미리 보기는 스크립트를 끄고 밖의 자원을 받지 않는다: 견본 페이지도 그 조건에서 다 보여야 한다.
    #[test]
    fn the_page_skill_ships_a_page_the_preview_can_show() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let s = Skills::load(&dir, Path::new("/nonexistent"));
        let rules = s.page_rules().unwrap();
        let at = s.dir(PAGES).unwrap().to_string_lossy().to_string();
        assert!(rules.contains(&format!("`{at}/SKILL.md`")) && !rules.contains("{{"));
        let guide = s.section(PAGES, "guide").unwrap();
        assert!(guide.contains("data-anchor") && guide.contains("data-theme"));
        assert!(slots_in(guide).is_empty());

        let page = std::fs::read_to_string(s.dir(PAGES).unwrap().join("references/page.html"))
            .unwrap()
            .to_lowercase();
        assert!(page.starts_with("<!doctype html>"));
        for banned in [
            "<script", "http://", "https://", "@import", "<link", "<iframe",
        ] {
            assert!(!page.contains(banned), "{banned}");
        }
        assert_eq!(page.matches("<style>").count(), 1);
        assert!(
            page.contains("prefers-color-scheme: dark")
                && page.contains(":root[data-theme=\"dark\"]")
        );
        let body = page.split("</style>").nth(1).unwrap();
        assert!(!body.contains("fill=\"#") && !body.contains("stroke=\"#"));
        assert!(body.contains("data-anchor="));
    }

    #[test]
    fn user_copy_falls_back_per_section() {
        let code = tempfile::tempdir().unwrap();
        let user = tempfile::tempdir().unwrap();
        let d = code.path().join("app-sessions/x");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("SKILL.md"),
            "---\nname: x\n---\n# X\n## a\n원본 A {{v}}\n## b\n원본 B\n",
        )
        .unwrap();
        let u = user.path().join("app-sessions/x");
        std::fs::create_dir_all(&u).unwrap();
        std::fs::write(u.join("SKILL.md"), "## a\n사본 A {{broken}}\n").unwrap();
        let s = Skills::load(code.path(), user.path());
        assert_eq!(
            s.render("app-sessions/x", "a", &slots! {"v" => "1"})
                .unwrap(),
            "원본 A 1"
        );
        assert_eq!(s.section("app-sessions/x", "b"), Some("원본 B"));
    }
}
