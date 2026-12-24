//! 주제와 관계 대상 — 주제로 쓰지 않는 이름을 거르고, 관계의 대상을 vault 가 읽는 urn 으로 바꾼다.

use std::path::Path;

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_config::Config;
use tting_task_manager_vault::write::slugify;

use crate::entities::{self, MENTIONS, PENDING};
use crate::ontology::TBox;

pub(crate) const TOPICS_SHOWN: usize = 60;
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn person_of<'a>(cfg: &'a Config, s: &str) -> Option<&'a str> {
    let s = s.trim().trim_start_matches('@');
    cfg.people
        .iter()
        .find(|p| same(&p.handle, s) || p.name.as_deref().is_some_and(|n| same(n, s)))
        .map(|p| p.handle.as_str())
}

fn project_of<'a>(cfg: &'a Config, s: &str) -> Option<&'a str> {
    cfg.workspaces
        .iter()
        .flat_map(|w| &w.projects)
        .find(|p| same(&p.name, s))
        .map(|p| p.name.as_str())
}

pub(crate) fn project_names(cfg: &Config) -> Vec<String> {
    let mut names: Vec<String> = cfg
        .workspaces
        .iter()
        .flat_map(|w| &w.projects)
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// 주제로 쓸 수 있는 이름만 남긴다. 티켓 번호와 사람 이름은 주제가 아니다.
pub(crate) fn clean_topic(cfg: &Config, raw: Option<&str>) -> Option<String> {
    let t = raw?.trim();
    if t.is_empty()
        || tting_task_manager_vault::okf::looks_like_ticket(t)
        || person_of(cfg, t).is_some()
    {
        return None;
    }
    Some(t.to_string())
}

pub(crate) fn existing(vault_root: &Path, vault: &str) -> Vec<String> {
    tting_task_manager_vault::okf::knowledge_topics(&vault_root.join(vault))
        .into_iter()
        .take(TOPICS_SHOWN)
        .map(|(name, _)| name)
        .collect()
}

/// 주제가 놓이는 폴더 이름. 주제가 없으면 `general`.
pub(crate) fn folder(topic: Option<&str>) -> String {
    topic
        .map(slugify)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "general".into())
}

/// 후보에 적어 두는 관계 대상: urn · `person:<handle>` · `run:<id>` · `task:<id>` · `project:<이름>`.
/// 명부에 없는 사람은 `?person:<이름>` 으로 남겨, 저장한 뒤 엔티티 사전에서 찾는다.
fn target(tbox: &TBox, cfg: &Config, to: &str) -> Option<String> {
    let to = to.trim();
    if tbox.urn_re.is_match(to) {
        return Some(to.to_string());
    }
    match to.split_once(':') {
        Some(("person", h)) => person_of(cfg, h)
            .map(|h| format!("person:{h}"))
            .or_else(|| entities::clean_name(h).map(|n| format!("{PENDING}person:{n}"))),
        Some(("project", p)) => project_of(cfg, p).map(|p| format!("project:{p}")),
        Some((kind @ ("run" | "task"), id)) => {
            let id = id.trim().trim_start_matches('#');
            (!id.is_empty()).then(|| format!("{kind}:{id}"))
        }
        _ => person_of(cfg, to)
            .map(|h| format!("person:{h}"))
            .or_else(|| project_of(cfg, to).map(|p| format!("project:{p}"))),
    }
}

/// 글에 나온 엔티티 `<종류>:<이름>`. 어느 엔티티인지는 저장한 뒤에 가르므로 `?` 를 붙여 둔다.
fn mention(tbox: &TBox, cfg: &Config, to: &str) -> Option<String> {
    let (typ, name) = to.trim().trim_start_matches(PENDING).split_once(':')?;
    if !entities::is_type(tbox, typ) {
        return None;
    }
    let name = match typ {
        "person" => person_of(cfg, name).map(str::to_string),
        "project" => project_of(cfg, name).map(str::to_string),
        _ => None,
    }
    .or_else(|| entities::clean_name(name))?;
    Some(format!("{PENDING}{typ}:{name}"))
}

/// 아직 엔티티로 가르지 않은 대상인가.
pub(crate) fn is_pending(to: &str) -> bool {
    to.starts_with(PENDING)
}

pub(crate) fn relations(tbox: &TBox, cfg: &Config, v: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for r in v.and_then(Value::as_array).into_iter().flatten() {
        let (Some(rel), Some(to)) = (
            r.get("rel").and_then(Value::as_str),
            r.get("to").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !tbox.relations.contains_key(rel) {
            continue;
        }
        let to = if rel == MENTIONS {
            mention(tbox, cfg, to)
        } else {
            target(tbox, cfg, to).or_else(|| {
                let person_only = tbox.relations[rel].range == ["person"];
                entities::clean_name(to)
                    .filter(|_| person_only && !to.contains(':'))
                    .map(|n| format!("{PENDING}person:{n}"))
            })
        };
        let Some(to) = to else {
            continue;
        };
        let mut row = json!({"rel": rel, "to": to});
        for key in ["what", "picked"] {
            if let Some(text) = r
                .get(key)
                .and_then(Value::as_str)
                .filter(|_| rel == MENTIONS)
            {
                row[key] = json!(tting_task_manager_base::text::clip_line(text, 160));
            }
        }
        if !out
            .iter()
            .any(|o: &Value| o["rel"] == row["rel"] && o["to"] == row["to"])
        {
            out.push(row);
        }
    }
    out
}

/// 후보의 관계 대상을 머리말에 쓰는 urn 으로. Run · 할 일은 `episodic/` 의 거울 문서를 가리킨다.
pub(crate) fn urn_of(to: &str) -> String {
    match to.split_once(':') {
        Some(("person", h)) => urn_id("person", h),
        Some(("project", p)) => urn_id("project", p),
        Some(("run", id)) => run_urn(id),
        Some(("task", id)) => task_urn(id),
        _ => to.to_string(),
    }
}

pub(crate) fn run_urn(id: &str) -> String {
    urn_id("episode", &format!("run:{id}"))
}

pub(crate) fn task_urn(id: &str) -> String {
    urn_id("work_item", &format!("task:{id}"))
}

pub(crate) fn ensure_project(vault_root: &Path, vault: &str, name: &str) -> AppResult<bool> {
    let slug = slugify(name);
    if slug.is_empty() {
        return Ok(false);
    }
    let rel = format!("knowledge/{slug}/project-{slug}.md");
    if vault_root.join(vault).join(&rel).exists() {
        return Ok(false);
    }
    let now = tting_task_manager_vault::now_kst();
    let front = json!({
        "type": "project", "id": format!("project-{slug}"), "urn_id": urn_id("project", name),
        "title": name, "status": "stable",
        "generated": {"by": tting_task_manager_vault::generated_by(), "at": now},
    });
    tting_task_manager_vault::write::upsert_json(
        vault_root,
        vault,
        &rel,
        &front,
        &format!("# {name}\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::repo_tbox;

    fn cfg() -> Config {
        tting_task_manager_config::parse(
            "people:\n  - handle: alex\n    name: Alex Morgan\n    me: true\nworkspaces:\n  - name: acme\n    projects:\n      - name: ads-billing\n",
        )
        .unwrap()
    }

    #[test]
    fn tickets_and_people_are_not_topics() {
        let c = cfg();
        for bad in [
            "TNG-123",
            "ads-412",
            "#T1001",
            "1001",
            "alex",
            "Alex Morgan",
            "  ",
        ] {
            assert_eq!(clean_topic(&c, Some(bad)), None, "{bad}");
        }
        for ok in ["ads-billing", "phase-2", "Slack integration"] {
            assert_eq!(clean_topic(&c, Some(ok)).as_deref(), Some(ok));
        }
        assert_eq!(folder(Some("Slack integration")), "slack-integration");
        assert_eq!(folder(None), "general");
    }

    #[test]
    fn relations_keep_known_terms_and_targets() {
        let (t, c) = (repo_tbox(), cfg());
        let v = json!([
            {"rel": "decided_by", "to": "@alex"},
            {"rel": "requested_by", "to": "Dana Kim"},
            {"rel": "about", "to": "ads-billing"},
            {"rel": "produced_by", "to": "run:R1"},
            {"rel": "invented", "to": "alex"},
            {"rel": "about", "to": "unv:fact:0123456789ab"},
            {"rel": "mentions", "to": "system:Report exporter", "what": "exports the daily report"},
            {"rel": "mentions", "to": "project:ADS-BILLING"},
            {"rel": "mentions", "to": "system:ADS-412"},
            {"rel": "mentions", "to": "weather:rain"},
        ]);
        let got = relations(&t, &c, Some(&v));
        assert_eq!(
            got,
            vec![
                json!({"rel": "decided_by", "to": "person:alex"}),
                json!({"rel": "requested_by", "to": "?person:Dana Kim"}),
                json!({"rel": "about", "to": "project:ads-billing"}),
                json!({"rel": "produced_by", "to": "run:R1"}),
                json!({"rel": "about", "to": "unv:fact:0123456789ab"}),
                json!({"rel": "mentions", "to": "?system:Report exporter", "what": "exports the daily report"}),
                json!({"rel": "mentions", "to": "?project:ads-billing"}),
            ]
        );
        assert!(is_pending("?system:Report exporter") && !is_pending("person:alex"));
        assert_eq!(urn_of("person:alex"), urn_id("person", "alex"));
        assert_eq!(urn_of("run:R1"), urn_id("episode", "run:R1"));
        assert_eq!(urn_of("unv:fact:0123456789ab"), "unv:fact:0123456789ab");
    }
}
