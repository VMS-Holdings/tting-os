//! People: 명부 사람 · 그룹 · 날짜 축 위의 사람 연결 (할 일 마감 · 끝냄 + memory 서버의 원문 연결).

use std::collections::BTreeSet;
use std::time::Duration;

use chrono::NaiveDate;
use serde_json::{Value, json};
use tting_os_base::time::{day_range, kst_date};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{Config, EditOp, PERSON_ID_FIELDS, Person};
use tting_os_db::rusqlite::params;
use tting_os_db::{Ms, Store, all};
use tting_os_runtime::Ctx;
use tting_os_server_kit::AgentClient;

use crate::board::{self, belongs};
use crate::tasks::{ITEM_COLUMNS, Item};

const GROUP_MAX_CHARS: usize = 40;
/// memory 서버가 꺼져 있으면 할 일 연결만 보인다. 화면이 오래 기다리지 않게 짧게.
const MEMORY_TIMEOUT: Duration = Duration::from_secs(3);
const TASK_LIMIT: i64 = 5000;

pub async fn people(
    db: &Store,
    people: &[Person],
    today: NaiveDate,
    heads: &board::ScrumHeads,
) -> AppResult<Value> {
    let (items, saved) = db
        .read(move |c| {
            Ok((
                board::load_items(c, None)?,
                crate::scrum::saved_on(c, today)?,
            ))
        })
        .await?;
    let out: Vec<Value> = people
        .iter()
        .map(|p| {
            let mine: Vec<Item> = items
                .iter()
                .filter(|i| belongs(i, &p.handle, p.me))
                .cloned()
                .collect();
            let open: Vec<Value> = mine
                .iter()
                .filter(|i| i.is_open())
                .map(|i| board::card(i, None))
                .collect();
            // 손으로 고친 아침 스크럼이 있으면 그것을 보인다.
            let edited = saved.get(&(crate::scrum::norm_handle(&p.handle), "morning".to_string()));
            let ids: serde_json::Map<String, Value> = PERSON_ID_FIELDS
                .iter()
                .map(|f| (f.to_string(), json!(p.id(f))))
                .collect();
            json!({
                "handle": p.handle,
                "name": p.name.clone().unwrap_or_else(|| p.handle.clone()),
                "me": p.me,
                "group": p.group,
                "ids": ids,
                "open": open,
                "scrum": edited
                    .cloned()
                    .unwrap_or_else(|| board::scrum_text("morning", &mine, today, heads)),
                "scrum_saved": edited.is_some(),
            })
        })
        .collect();
    let groups: BTreeSet<&str> = people.iter().filter_map(|p| p.group.as_deref()).collect();
    Ok(json!({"groups": groups, "people": out}))
}

/// 사람 한 명의 그룹을 바꾸는 편집.
pub fn group_ops(cfg: &Config, handle: &str, group: Option<&str>) -> AppResult<Vec<EditOp>> {
    let group = group.map(str::trim).filter(|g| !g.is_empty());
    if group.is_some_and(|g| g.chars().count() > GROUP_MAX_CHARS) {
        return Err(AppError::invalid(format!(
            "group is limited to {GROUP_MAX_CHARS} characters"
        )));
    }
    rewrite_person(cfg, handle, |p| p.group = group.map(str::to_string))
}

/// 사람 한 명의 계정 id 칸(`PERSON_ID_FIELDS`)을 바꾸는 편집. 비우면 칸을 지운다.
pub fn id_ops(
    cfg: &Config,
    handle: &str,
    field: &str,
    value: Option<&str>,
) -> AppResult<Vec<EditOp>> {
    if !PERSON_ID_FIELDS.contains(&field) {
        return Err(AppError::invalid(format!("unknown id field {field}")));
    }
    let value = value.map(str::trim).filter(|v| !v.is_empty());
    rewrite_person(cfg, handle, |p| {
        if let Some(slot) = p.id_mut(field) {
            *slot = value.map(str::to_string);
        }
    })
}

/// 명부를 통째로 다시 쓴다 (목록 한 칸만 고치는 편집이 없다). 순서와 다른 사람은 그대로.
fn rewrite_person(
    cfg: &Config,
    handle: &str,
    change: impl FnOnce(&mut Person),
) -> AppResult<Vec<EditOp>> {
    let at = cfg
        .people
        .iter()
        .position(|p| p.handle == handle)
        .ok_or_else(|| AppError::not_found(format!("person {handle}")))?;
    let mut people = cfg.people.clone();
    change(&mut people[at]);
    let list = people
        .iter()
        .map(|p| serde_yaml::Value::Mapping(p.to_yaml()))
        .collect();
    Ok(vec![EditOp::set(
        &["people"],
        serde_yaml::Value::Sequence(list),
    )])
}

/// `[from, to]` 의 사람 연결. memory 서버가 없으면 `memory: false` 로 할 일 연결만.
pub async fn connections(ctx: &Ctx, from: NaiveDate, to: NaiveDate) -> AppResult<Value> {
    let people = ctx.config().people.clone();
    let mut items = task_connections(ctx.app_sqlite()?, &people, from, to).await?;
    let memory = AgentClient::new(&ctx.config().ports.memory_url(), MEMORY_TIMEOUT)
        .call_if_up(
            "memory.connections",
            json!({"from": from.to_string(), "to": to.to_string()}),
        )
        .await;
    let up = match memory {
        Ok(Some(v)) => {
            items.extend(v["items"].as_array().cloned().unwrap_or_default());
            true
        }
        Ok(None) => false,
        Err(e) => {
            tracing::warn!(error = %e, "memory.connections failed");
            false
        }
    };
    items.sort_by(|a, b| a["date"].as_str().cmp(&b["date"].as_str()));
    Ok(json!({"items": items, "memory": up}))
}

async fn task_connections(
    db: &Store,
    people: &[Person],
    from: NaiveDate,
    to: NaiveDate,
) -> AppResult<Vec<Value>> {
    let (start, end) = (day_range(from).0, day_range(to).1);
    let (from_s, to_s) = (from.to_string(), to.to_string());
    let tasks = db
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {ITEM_COLUMNS} FROM items
                     WHERE kind = 'task' AND invalid_at IS NULL
                       AND (due BETWEEN ?1 AND ?2 OR (done_at >= ?3 AND done_at < ?4))
                     ORDER BY seq LIMIT ?5"
                ),
                params![from_s, to_s, Ms(start), Ms(end), TASK_LIMIT],
                Item::from_row,
            )
        })
        .await?;
    Ok(place_tasks(&tasks, people, from, to))
}

/// 담당 · 태그로 명부 사람이 드러난 할 일만 (담당 없는 할 일을 나에게 돌리지 않는다).
fn place_tasks(tasks: &[Item], people: &[Person], from: NaiveDate, to: NaiveDate) -> Vec<Value> {
    let inside = |d: NaiveDate| d >= from && d <= to;
    let mut out = Vec::new();
    for t in tasks {
        let handles: Vec<&str> = people
            .iter()
            .filter(|p| belongs(t, &p.handle, false))
            .map(|p| p.handle.as_str())
            .collect();
        if handles.is_empty() {
            continue;
        }
        let entry = |date: NaiveDate, kind: &str| {
            json!({
                "date": date, "kind": kind, "item_kind": "task",
                "title": t.title.clone().unwrap_or_else(|| t.r#ref()),
                "ref": t.r#ref(), "url": null, "handles": handles,
            })
        };
        if let Some(d) = t.due.filter(|d| inside(*d) && t.is_open()) {
            out.push(entry(d, "due"));
        }
        if let Some(d) = t.done_at.map(kst_date).filter(|d| inside(*d)) {
            out.push(entry(d, "done"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::tests::item;

    fn person(handle: &str, me: bool, group: Option<&str>) -> Person {
        Person {
            handle: handle.into(),
            me,
            group: group.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn group_rewrites_only_that_person() {
        let cfg = Config {
            people: vec![person("jin", true, None), person("kim", false, Some("VMS"))],
            ..Default::default()
        };
        let ops = group_ops(&cfg, "jin", Some("  가족 ")).unwrap();
        let EditOp::Set { value, .. } = &ops[0] else {
            panic!("set")
        };
        let list = value.as_sequence().unwrap();
        assert_eq!(list[0]["group"].as_str(), Some("가족"));
        assert_eq!(list[0]["me"].as_bool(), Some(true));
        assert_eq!(list[1]["group"].as_str(), Some("VMS"));
        let cleared = group_ops(&cfg, "kim", Some(" ")).unwrap();
        let EditOp::Set { value, .. } = &cleared[0] else {
            panic!("set")
        };
        assert!(value[1].get("group").is_none());
        assert!(group_ops(&cfg, "nobody", None).is_err());
        assert!(group_ops(&cfg, "kim", Some(&"가".repeat(GROUP_MAX_CHARS + 1))).is_err());
    }

    #[test]
    fn id_rewrites_one_field_and_clears_empty() {
        let mut kim = person("kim", false, Some("VMS"));
        kim.github = Some("kim-gh".into());
        let cfg = Config {
            people: vec![person("jin", true, None), kim],
            ..Default::default()
        };
        let list = |ops: Vec<EditOp>| match ops.into_iter().next() {
            Some(EditOp::Set { value, .. }) => value,
            _ => panic!("set"),
        };
        let v = list(id_ops(&cfg, "kim", "notion", Some("  338d872b-594c ")).unwrap());
        assert_eq!(v[1]["notion"].as_str(), Some("338d872b-594c"));
        assert_eq!(v[1]["github"].as_str(), Some("kim-gh"));
        assert_eq!(v[1]["group"].as_str(), Some("VMS"));
        assert!(v[0].get("notion").is_none());
        let v = list(id_ops(&cfg, "kim", "github", Some(" ")).unwrap());
        assert!(v[1].get("github").is_none());
        let v = list(id_ops(&cfg, "kim", "github", None).unwrap());
        assert!(v[1].get("github").is_none());
        assert!(id_ops(&cfg, "kim", "handle", Some("x")).is_err());
        assert!(id_ops(&cfg, "nobody", "email", Some("a@b.c")).is_err());
    }

    #[test]
    fn tasks_need_a_named_person() {
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        let mut mine = item(1, "todo", "manual", None);
        mine.due = Some(d("2026-12-16"));
        let mut kims = item(2, "todo", "manual", None);
        kims.due = Some(d("2026-12-16"));
        kims.meta = json!({"assignee": "kim"});
        let mut late = kims.clone();
        late.due = Some(d("2027-01-30"));
        let people = [person("jin", true, None), person("kim", false, None)];
        let got = place_tasks(
            &[mine, kims, late],
            &people,
            d("2026-12-14"),
            d("2026-12-28"),
        );
        assert_eq!(got.len(), 1, "담당 없는 할 일 · 범위 밖 마감은 빠짐");
        assert_eq!(got[0]["handles"], json!(["kim"]));
        assert_eq!(got[0]["kind"], "due");
    }
}
