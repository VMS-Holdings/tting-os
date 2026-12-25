//! 시험 대상: 「역할 & 영역」의 프롬프트, tting-task-manager 스킬, 보관함 · 내 디렉토리의 스킬. 그리고 그 글이 실제로 놓이는 시스템 프롬프트.

use std::sync::Arc;

use tting_task_manager_base::time::today_kst;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, ROLE_SLOTS, WorkArea};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skillhub::KeptText;
use tting_task_manager_skills::{Slots, is_role_skill, render_template, slots, slots_in};

const CHAT: &str = "app-sessions/app-mcp-instructions";
const TASK_CHAT: &str = "app-sessions/task-chat-room-rules";
const RUN: &str = "delegated-runs/run-rules";
const ROLES: &str = "roles/role-";
const RULES: &str = "rules";
/// 모델에게 주는 지침이 담긴 섹션. 이 밖의 섹션(도구 설명 · 보내는 글)만 있는 스킬은 시험하지 않는다.
const SECTIONS: [&str; 2] = [RULES, "system"];
/// 답하는 쪽 · 채점하는 쪽에 주는 글.
pub(crate) const TEST: &str = "lab/prompt-test";

#[derive(Debug, Clone)]
enum What {
    Area(WorkArea),
    Role(String),
    /// tting-task-manager 스킬의 id 와 섹션
    Own(String, &'static str),
    Mine(KeptText),
}

#[derive(Debug, Clone)]
pub(crate) struct Subject {
    what: What,
    /// 지금 쓰는 글
    pub now: String,
}

/// 스킬 파일의 어느 섹션인가. 내 디렉토리의 스킬은 본문 전체라 없다.
struct Place {
    skill: String,
    section: &'static str,
}

impl Subject {
    fn of(ctx: &Ctx, what: What) -> Option<Self> {
        let mut s = Self {
            what,
            now: String::new(),
        };
        s.now = match (&s.what, s.place()) {
            (What::Mine(k), _) => k.text.trim().to_string(),
            (_, Some(at)) => {
                let skills = ctx.skills.get();
                skills.section(&at.skill, at.section)?.trim().to_string()
            }
            _ => return None,
        };
        (!s.now.is_empty()).then_some(s)
    }

    /// 프롬프트(영역 · 역할), tting-task-manager 스킬, 내 스킬 순서.
    pub async fn all(ctx: &Arc<Ctx>) -> AppResult<Vec<Self>> {
        let mut out = Self::ours(ctx);
        let mine = tting_task_manager_skillhub::hub(ctx).kept_texts().await?;
        out.extend(
            mine.into_iter()
                .filter_map(|k| Self::of(ctx, What::Mine(k))),
        );
        Ok(out)
    }

    fn ours(ctx: &Ctx) -> Vec<Self> {
        let cfg = ctx.config();
        let roles = cfg.role_names().into_iter().map(String::from);
        let skills = ctx.skills.get();
        let own = skills.all_ids().into_iter().filter_map(|id| {
            let prompt = [CHAT, TASK_CHAT, RUN, TEST].contains(&id.as_str());
            if prompt || id.starts_with(ROLES) || is_role_skill(&id) {
                return None;
            }
            let section = SECTIONS
                .into_iter()
                .find(|k| skills.section(&id, k).is_some())?;
            Some(What::Own(id, section))
        });
        WorkArea::ALL
            .into_iter()
            .map(What::Area)
            .chain(roles.map(What::Role))
            .chain(own)
            .filter_map(|w| Self::of(ctx, w))
            .collect()
    }

    pub async fn find(ctx: &Arc<Ctx>, id: &str) -> AppResult<Self> {
        let all = if id.starts_with("mine:") {
            Self::all(ctx).await?
        } else {
            Self::ours(ctx)
        };
        all.into_iter()
            .find(|s| s.id() == id)
            .ok_or_else(|| AppError::not_found(format!("test {id}")))
    }

    pub fn id(&self) -> String {
        let name = match &self.what {
            What::Own(id, _) => id,
            What::Mine(k) => &k.key,
            _ => self.name(),
        };
        format!("{}:{name}", self.kind())
    }

    pub fn kind(&self) -> &'static str {
        match self.what {
            What::Area(_) => "area",
            What::Role(_) => "role",
            What::Own(..) => "skill",
            What::Mine(_) => "mine",
        }
    }

    pub fn name(&self) -> &str {
        match &self.what {
            What::Area(a) => a.as_str(),
            What::Role(n) => n,
            What::Own(id, _) => id.rsplit('/').next().unwrap_or(id),
            What::Mine(k) => &k.name,
        }
    }

    /// 이름 아래 적는 자리: 스킬 id 나 폴더.
    pub fn path(&self) -> Option<String> {
        match &self.what {
            What::Mine(k) => k.dir.clone(),
            _ => self.place().map(|p| p.skill),
        }
    }

    fn place(&self) -> Option<Place> {
        let (skill, section) = match &self.what {
            What::Area(WorkArea::Chat) => (CHAT.to_string(), RULES),
            What::Area(WorkArea::TaskChat) => (TASK_CHAT.to_string(), RULES),
            What::Area(WorkArea::Run) => (RUN.to_string(), RULES),
            What::Role(n) => (format!("{ROLES}{n}"), RULES),
            What::Own(id, section) => (id.clone(), *section),
            What::Mine(_) => return None,
        };
        Some(Place { skill, section })
    }

    /// 지금 이 글에 쓰는 모델.
    pub fn model(&self, cfg: &Config) -> String {
        match &self.what {
            What::Area(a) => cfg.area_model(*a),
            What::Role(n) => cfg
                .roles
                .get(n)
                .map(|r| r.model.trim().to_string())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| cfg.area_model(WorkArea::Run)),
            What::Own(id, _) if id.starts_with("enrich/") || id == "batch/prompt-job" => {
                cfg.models.batch.clone()
            }
            What::Own(..) => cfg.models.judge.clone(),
            What::Mine(_) => cfg.models.conversation.clone(),
        }
    }

    pub fn effort(&self, cfg: &Config) -> String {
        match &self.what {
            What::Area(a) => cfg.effort_for(*a, None),
            What::Role(n) => cfg.effort_for(WorkArea::Run, Some(n)),
            What::Own(..) | What::Mine(_) => None,
        }
        .unwrap_or_default()
    }

    /// 후보 글이 이 자리에 쓸 수 있는 글인가: 모르는 슬롯이 없고, 섹션을 가르는 제목 줄이 없다.
    pub fn check(&self, ctx: &Ctx, text: &str) -> AppResult<()> {
        let Some(at) = self.place() else {
            return Ok(());
        };
        if text.lines().any(|l| l.starts_with("## ")) {
            return Err(AppError::invalid(
                "a line starting with `## ` would split this prompt; use `### `",
            ));
        }
        let skills = ctx.skills.get();
        let original = skills
            .code_skill(&at.skill)
            .and_then(|s| s.sections.get(at.section));
        let allowed: Vec<String> = match original {
            Some(t) => slots_in(t).into_iter().collect(),
            None => ROLE_SLOTS.iter().map(|s| s.to_string()).collect(),
        };
        match slots_in(text).into_iter().find(|s| !allowed.contains(s)) {
            Some(bad) => Err(AppError::invalid(format!(
                "unknown slot {{{{{bad}}}}} (allowed: {})",
                if allowed.is_empty() {
                    "none".to_string()
                } else {
                    allowed.join(", ")
                }
            ))),
            None => Ok(()),
        }
    }

    /// 후보의 앞뒤에 놓이는 글. 할 일 대화방은 일반 대화 규칙 뒤에, 역할은 Run 규칙 뒤에 붙는다.
    pub fn around(&self, ctx: &Ctx) -> AppResult<(Vec<String>, Vec<String>)> {
        let skills = ctx.skills.get();
        let section = |id: &str, key: &str| skills.require_section(id, key).map(String::from);
        let before = match &self.what {
            What::Area(WorkArea::TaskChat) => vec![section(CHAT, RULES)?],
            What::Role(_) => vec![section(RUN, RULES)?, skills.page_rules()?],
            _ => vec![],
        };
        let mut after = Vec::new();
        if matches!(self.what, What::Area(_)) {
            after.push(skills.page_rules()?);
        }
        if let What::Role(n) = &self.what {
            let set = ctx.config().roles.get(n).map(|r| r.skills.clone());
            let members = skills.role_members(n, &set.unwrap_or_default());
            if skills.role_skill_list(&members).is_some() {
                after.push(section(RUN, "role-skills")?);
            }
        }
        after.push(section(TEST, "answer")?);
        Ok((before, after))
    }

    /// 슬롯을 채운 시스템 프롬프트. 할 일 · Run 은 견본 번호를 쓰고, 채울 값이 없는 슬롯은 적힌 대로 둔다.
    pub fn system(&self, ctx: &Ctx, candidate: &str) -> AppResult<String> {
        let (before, after) = self.around(ctx)?;
        let values = self.values(ctx);
        let fill = |t: &str| {
            let mut slots = values.clone();
            for name in slots_in(t) {
                let as_is = format!("{{{{{name}}}}}");
                slots.entry(name).or_insert(Some(as_is));
            }
            render_template(t, &slots)
        };
        let mut parts = Vec::new();
        for t in &before {
            parts.push(fill(t)?);
        }
        parts.push(match self.what {
            What::Mine(_) => candidate.to_string(),
            _ => fill(candidate)?,
        });
        for t in &after {
            parts.push(fill(t)?);
        }
        Ok(parts.join("\n\n"))
    }

    fn values(&self, ctx: &Ctx) -> Slots {
        let cfg = ctx.config();
        let skills = ctx.skills.get();
        let dir = self.place().and_then(|p| {
            let d = skills.dir(&p.skill)?;
            Some(d.to_string_lossy().to_string())
        });
        slots! {
            "today" => today_kst().to_string(),
            "me" => cfg.me().map(|p| p.handle.clone()),
            "language" => ctx.lang_label(),
            "ref" => "#sample",
            "run" => "sample",
            "workspace" => ctx.paths.workspaces_root().to_string_lossy().to_string(),
            "projects" => cfg.project_refs().join(", "),
            "skill_dir" => dir.unwrap_or_default(),
            "roles" => skills.role_choices(&cfg.role_offers()),
            "skills" => match &self.what {
                What::Role(n) => {
                    let set = cfg.roles.get(n).map(|r| r.skills.clone());
                    skills.role_skill_list(&skills.role_members(n, &set.unwrap_or_default()))
                }
                _ => None,
            },
            "preview_dir" => ctx.paths.data_dir().join("previews/sample").to_string_lossy().to_string(),
        }
    }

    /// 이 글을 tting-task-manager(또는 내 폴더의 `SKILL.md`)가 쓰게 한다.
    pub async fn apply(&self, ctx: &Arc<Ctx>, text: &str) -> AppResult<()> {
        self.check(ctx, text)?;
        match (&self.what, self.place()) {
            (What::Mine(k), _) => {
                tting_task_manager_skillhub::hub(ctx)
                    .rewrite(&k.key, &self.now, text)
                    .await
            }
            (_, Some(at)) => {
                let sections = [(at.section.to_string(), text.trim().to_string())].into();
                ctx.skills.write_user(&at.skill, &sections, None)?;
                ctx.events.changed("skills");
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
