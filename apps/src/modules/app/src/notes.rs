//! Notes(주·월·분기 집계) · 타임라인 · Members · Scrum.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::time::{day_range, kst_date};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Person;
use tting_os_db::rusqlite::{Connection, Row, params};
use tting_os_db::{Json, Ms, RowExt, Store, all};

use crate::board::{self, belongs};
use crate::tasks::{ITEM_COLUMNS, Item, status_of};

pub const PERIODS: [&str; 3] = ["weekly", "monthly", "quarterly"];
/// 타임라인 최대 일수.
const TIMELINE_MAX_DAYS: i64 = 93;

/// 기간 `[from, to]` (KST 날짜, 양끝 포함).
pub fn range(period: &str, date: NaiveDate) -> AppResult<(NaiveDate, NaiveDate)> {
    let first_of = |y: i32, m: u32| NaiveDate::from_ymd_opt(y, m, 1).expect("월 첫날");
    match period {
        "weekly" => {
            let from = date - Days::new(date.weekday().num_days_from_monday() as u64);
            Ok((from, from + Days::new(6)))
        }
        "monthly" => {
            let from = first_of(date.year(), date.month());
            Ok((from, from + Months::new(1) - Days::new(1)))
        }
        "quarterly" => {
            let from = first_of(date.year(), (date.month0() / 3) * 3 + 1);
            Ok((from, from + Months::new(3) - Days::new(1)))
        }
        _ => Err(AppError::invalid(format!(
            "unknown period: {period} (weekly|monthly|quarterly)"
        ))),
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Section {
    pub heading: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Notes {
    pub title: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub sections: Vec<Section>,
    pub slack_text: String,
}

/// 끝낸 Run 한 줄 재료.
#[derive(Debug, Clone)]
struct RunDone {
    pub task_id: String,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub pr_url: Option<String>,
    pub finished_at: Option<DateTime<Utc>>,
}

fn in_range(t: Option<DateTime<Utc>>, from: NaiveDate, to: NaiveDate) -> bool {
    t.map(kst_date).is_some_and(|d| d >= from && d <= to)
}

/// Slack 에 붙일 한 줄 제목. 원문 링크가 있으면 `<url|제목>`, 없으면 제목만 (내부 id 는 남이 못 여니 넣지 않는다).
pub fn slack_title(i: &Item) -> String {
    let t = i
        .title
        .as_deref()
        .unwrap_or("(제목 없음)")
        .replace(['<', '>', '|'], " ");
    match i.url.as_deref().filter(|u| u.starts_with("http")) {
        Some(u) => format!("<{u}|{t}>"),
        None => t,
    }
}

/// `items` 는 할 일, `runs` 는 끝낸 Run.
fn compose(
    period: &str,
    from: NaiveDate,
    to: NaiveDate,
    items: &[Item],
    runs: &[RunDone],
    today: NaiveDate,
) -> Notes {
    let tasks: Vec<&Item> = items.iter().filter(|i| i.kind == "task").collect();
    let mut done: Vec<&Item> = tasks
        .iter()
        .copied()
        .filter(|i| status_of(i) == "done" && in_range(i.done_at, from, to))
        .collect();
    done.sort_by_key(|i| i.done_at);
    let mut created: Vec<&Item> = tasks
        .iter()
        .copied()
        .filter(|i| in_range(i.created_at, from, to))
        .collect();
    created.sort_by_key(|i| i.created_at);
    let mut sections = vec![
        Section {
            heading: "Done".into(),
            lines: done.iter().map(|i| slack_title(i)).collect(),
        },
        Section {
            heading: "New".into(),
            lines: created.iter().map(|i| slack_title(i)).collect(),
        },
    ];
    if from <= today && today <= to {
        let doing = tasks
            .iter()
            .filter(|i| matches!(status_of(i), "in_progress" | "in_review"))
            .map(|i| slack_title(i))
            .collect();
        sections.push(Section {
            heading: "In progress".into(),
            lines: doing,
        });
    }
    let run_lines = runs
        .iter()
        .filter(|r| in_range(r.finished_at, from, to))
        .map(|r| {
            let mut l = r
                .title
                .clone()
                .unwrap_or_else(|| "Run".into())
                .lines()
                .next()
                .unwrap_or("Run")
                .to_string();
            if let Some(s) = r.summary.as_deref().filter(|s| !s.trim().is_empty()) {
                l.push_str(&format!(
                    " — {}",
                    s.lines().next().unwrap_or_default().trim()
                ));
            }
            if let Some(p) = &r.pr_url {
                l.push_str(&format!(" {p}"));
            }
            l
        })
        .collect();
    sections.push(Section {
        heading: "Runs".into(),
        lines: run_lines,
    });
    let label = match period {
        "weekly" => "Weekly",
        "monthly" => "Monthly",
        _ => "Quarterly",
    };
    let title = format!("{label} {from} ~ {to}");
    let slack_text = slack(&title, &sections);
    Notes {
        title,
        from,
        to,
        sections,
        slack_text,
    }
}

/// `Copy for Slack` 글.
fn slack(title: &str, sections: &[Section]) -> String {
    let mut out = vec![format!("*{title}*")];
    for s in sections {
        out.push(String::new());
        out.push(format!("*{}* ({})", s.heading, s.lines.len()));
        if s.lines.is_empty() {
            out.push("• -".into());
        }
        out.extend(s.lines.iter().map(|l| format!("• {l}")));
    }
    out.join("\n")
}

impl RunDone {
    fn from_row(r: &Row<'_>) -> tting_os_db::rusqlite::Result<Self> {
        Ok(Self {
            task_id: r.get("task_id")?,
            title: r.get("title")?,
            summary: r.get("summary")?,
            pr_url: r.get("pr_url")?,
            finished_at: r.time_opt("finished_at")?,
        })
    }
}

/// 날짜 `[from, to]` (양끝 포함) 를 UTC 밀리초 `[시작, 끝)` 으로.
fn span(from: NaiveDate, to: NaiveDate) -> (Ms, Ms) {
    (Ms(day_range(from).0), Ms(day_range(to).1))
}

/// 기간에 걸친 할 일 (만든 날·끝낸 날 또는 지금 열린 것).
fn period_items(c: &Connection, from: NaiveDate, to: NaiveDate) -> AppResult<Vec<Item>> {
    let (start, end) = span(from, to);
    all(
        c,
        &format!(
            "SELECT {ITEM_COLUMNS} FROM items
             WHERE kind = 'task' AND invalid_at IS NULL AND (
               (created_at >= ?1 AND created_at < ?2)
               OR (done_at >= ?1 AND done_at < ?2)
               OR status IN ('in_progress','in_review'))
             ORDER BY seq LIMIT 5000"
        ),
        params![start, end],
        Item::from_row,
    )
}

fn period_runs(c: &Connection, from: NaiveDate, to: NaiveDate) -> AppResult<Vec<RunDone>> {
    let (start, end) = span(from, to);
    all(
        c,
        "SELECT r.task_id, COALESCE(r.draft_title, i.title, substr(r.note, 1, 80)) AS title, r.summary, r.pr_url, r.finished_at
         FROM runs r LEFT JOIN items i ON i.id = r.task_id
         WHERE r.state = 'done' AND r.finished_at >= ?1 AND r.finished_at < ?2
         ORDER BY r.finished_at LIMIT 2000",
        params![start, end],
        RunDone::from_row,
    )
}

pub async fn notes(
    db: &Store,
    period: &str,
    date: NaiveDate,
    today: NaiveDate,
) -> AppResult<Notes> {
    let (from, to) = range(period, date)?;
    let period = period.to_owned();
    db.read(move |c| {
        let items = period_items(c, from, to)?;
        let runs = period_runs(c, from, to)?;
        Ok(compose(&period, from, to, &items, &runs, today))
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
struct Entry {
    pub at: DateTime<Utc>,
    /// `created` · `done` · `memo` · `run`
    pub kind: String,
    pub r#ref: String,
    pub title: String,
    pub route: Value,
}

fn task_route(r: &str) -> Value {
    json!({"screen": "rooms", "task": r})
}

/// 날짜별로 묶는다. 최근 날짜가 위.
fn group_days(items: &[Item], runs: &[RunDone], from: NaiveDate, to: NaiveDate) -> Vec<Value> {
    let mut days: BTreeMap<NaiveDate, Vec<Entry>> = BTreeMap::new();
    let mut push =
        |at: Option<DateTime<Utc>>, kind: &str, r: String, title: String, route: Value| {
            if let Some(at) = at.filter(|t| in_range(Some(*t), from, to)) {
                days.entry(kst_date(at)).or_default().push(Entry {
                    at,
                    kind: kind.into(),
                    r#ref: r,
                    title,
                    route,
                });
            }
        };
    for i in items {
        let t = i.title.clone().unwrap_or_default();
        if i.kind == "task" {
            push(
                i.created_at,
                "created",
                i.r#ref(),
                t.clone(),
                task_route(&i.r#ref()),
            );
            if status_of(i) == "done" {
                push(i.done_at, "done", i.r#ref(), t, task_route(&i.r#ref()));
            }
        } else {
            push(
                i.created_at,
                "memo",
                i.r#ref(),
                t,
                json!({"screen": "memo", "ref": i.r#ref()}),
            );
        }
    }
    for r in runs {
        let tr = tting_os_base::refs::to_ref(&r.task_id);
        push(
            r.finished_at,
            "run",
            tr.clone(),
            r.title.clone().unwrap_or_default(),
            task_route(&tr),
        );
    }
    days.into_iter()
        .rev()
        .map(|(d, mut es)| {
            es.sort_by_key(|a| std::cmp::Reverse(a.at));
            json!({"date": d, "entries": es})
        })
        .collect()
}

pub async fn timeline(
    db: &Store,
    from: NaiveDate,
    to: NaiveDate,
    person: Option<&Person>,
) -> AppResult<Value> {
    if to < from {
        return Err(AppError::invalid("to is before from"));
    }
    if (to - from).num_days() > TIMELINE_MAX_DAYS {
        return Err(AppError::invalid(format!(
            "timeline is limited to {TIMELINE_MAX_DAYS} days"
        )));
    }
    let person = person.cloned();
    db.read(move |c| timeline_in(c, from, to, person.as_ref()))
        .await
}

fn timeline_in(
    c: &Connection,
    from: NaiveDate,
    to: NaiveDate,
    person: Option<&Person>,
) -> AppResult<Value> {
    let (start, end) = span(from, to);
    let mut items = all(
        c,
        &format!(
            "SELECT {ITEM_COLUMNS} FROM items
             WHERE kind IN ('task','note') AND invalid_at IS NULL AND (
               (created_at >= ?1 AND created_at < ?2)
               OR (done_at >= ?1 AND done_at < ?2))
             ORDER BY seq LIMIT 5000"
        ),
        params![start, end],
        Item::from_row,
    )?;
    let mut runs = period_runs(c, from, to)?;
    if let Some(p) = person {
        let owners: HashMap<String, bool> = {
            let ids: Vec<String> = runs.iter().map(|r| r.task_id.clone()).collect();
            let ts = all(
                c,
                &format!(
                    "SELECT {ITEM_COLUMNS} FROM items WHERE id IN (SELECT value FROM json_each(?1))"
                ),
                [Json(&ids)],
                Item::from_row,
            )?;
            ts.iter()
                .map(|t| (t.id.clone(), belongs(t, &p.handle, p.me)))
                .collect()
        };
        items.retain(|i| belongs(i, &p.handle, p.me));
        runs.retain(|r| owners.get(&r.task_id).copied().unwrap_or(false));
    }
    Ok(json!({"days": group_days(&items, &runs, from, to)}))
}

pub async fn members(db: &Store, people: &[Person], today: NaiveDate) -> AppResult<Value> {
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
            json!({
                "handle": p.handle,
                "name": p.name,
                "me": p.me,
                "open": open,
                "scrum": edited
                    .cloned()
                    .unwrap_or_else(|| board::scrum_text("morning", &mine, today)),
                "scrum_saved": edited.is_some(),
            })
        })
        .collect();
    Ok(json!({"people": out}))
}

pub async fn scrum(
    db: &Store,
    kind: &str,
    me: Option<&str>,
    today: NaiveDate,
) -> AppResult<String> {
    crate::scrum::check_kind(kind)?;
    let items = db.read(|c| board::load_items(c, None)).await?;
    let mine: Vec<Item> = match me {
        Some(h) => items.into_iter().filter(|i| belongs(i, h, true)).collect(),
        None => items,
    };
    Ok(board::scrum_text(kind, &mine, today))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::tests::item;
    use proptest::prelude::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn ranges() {
        assert_eq!(
            range("weekly", d(2026, 12, 12)).unwrap(),
            (d(2026, 12, 7), d(2026, 12, 13))
        );
        assert_eq!(
            range("monthly", d(2026, 2, 12)).unwrap(),
            (d(2026, 2, 1), d(2026, 2, 28))
        );
        assert_eq!(
            range("quarterly", d(2026, 12, 12)).unwrap(),
            (d(2026, 10, 1), d(2026, 12, 31))
        );
        assert!(range("daily", d(2026, 1, 1)).is_err());
    }

    fn at(day: NaiveDate) -> DateTime<Utc> {
        // KST 정오
        day.and_hms_opt(3, 0, 0).unwrap().and_utc()
    }

    proptest! {
        /// 기간은 날짜를 품고, Done 줄 수는 기간 안에 끝낸 할 일 수와 같고, slack 글 머리 수도 같다.
        #[test]
        fn notes_counts(
            period in prop::sample::select(PERIODS.to_vec()),
            base in 0u64..400,
            specs in prop::collection::vec((prop::sample::select(vec!["todo","in_progress","done","canceled"]), 0u64..200, 0u64..200), 0..60),
        ) {
            let start = d(2026, 1, 1);
            let date = start + Days::new(base);
            let (from, to) = range(period, date).unwrap();
            prop_assert!(from <= date && date <= to);
            let items: Vec<Item> = specs.iter().enumerate().map(|(n, (s, c, k))| {
                let mut i = item(n, s, "manual", None);
                i.created_at = Some(at(start + Days::new(*c + 100)));
                i.done_at = if *s == "done" { Some(at(start + Days::new(*c + 100 + *k))) } else { None };
                i
            }).collect();
            let notes = compose(period, from, to, &items, &[], date);
            let want_done = items.iter().filter(|i| i.status.as_deref() == Some("done") && in_range(i.done_at, from, to)).count();
            let want_new = items.iter().filter(|i| in_range(i.created_at, from, to)).count();
            prop_assert_eq!(notes.sections[0].lines.len(), want_done);
            prop_assert_eq!(notes.sections[1].lines.len(), want_new);
            let done_head = format!("*Done* ({want_done})");
            prop_assert!(notes.slack_text.contains(&done_head));
            // 타임라인 항목 수 = 기간 안 생성 + 끝냄
            let days = group_days(&items, &[], from, to);
            let n: usize = days.iter().map(|d| d["entries"].as_array().unwrap().len()).sum();
            prop_assert_eq!(n, want_done + want_new);
        }
    }
}
