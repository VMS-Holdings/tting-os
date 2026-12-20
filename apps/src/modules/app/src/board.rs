//! Today — 오늘 할 일 · Waiting · Scrum 글, 그리고 MCP 가 쓰는 5칸 보드(칸당 20장) · 요약.

use std::collections::HashMap;

use chrono::{Days, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::time::kst_date;
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Ms, all};

use crate::decide::{self, Decision};
use crate::tasks::{ITEM_COLUMNS, Item, status_of};

pub(crate) const COLUMNS: [&str; 5] = ["backlog", "todo", "in_progress", "in_review", "done"];
pub(crate) const PER_COLUMN: usize = 20;
/// Done 칸은 최근 며칠 끝낸 것만.
pub(crate) const DONE_DAYS: u64 = 7;
/// 오늘 화면 「오늘 할 일」에 보이는 수.
pub(crate) const TODO_SHOWN: usize = 7;

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Summary {
    pub requests: usize,
    pub check: usize,
    pub waiting: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Board {
    pub backlog: Vec<Value>,
    pub todo: Vec<Value>,
    pub in_progress: Vec<Value>,
    pub in_review: Vec<Value>,
    pub done: Vec<Value>,
}

impl Board {
    #[cfg(test)]
    fn column(&self, name: &str) -> &Vec<Value> {
        match name {
            "backlog" => &self.backlog,
            "todo" => &self.todo,
            "in_progress" => &self.in_progress,
            "in_review" => &self.in_review,
            _ => &self.done,
        }
    }
    fn column_mut(&mut self, name: &str) -> &mut Vec<Value> {
        match name {
            "backlog" => &mut self.backlog,
            "todo" => &mut self.todo,
            "in_progress" => &mut self.in_progress,
            "in_review" => &mut self.in_review,
            _ => &mut self.done,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Today {
    pub summary: Summary,
    pub board: Board,
    /// 칸별 전체 수 (20장 넘는 것 표시용).
    pub counts: HashMap<String, usize>,
    pub todo: Todo,
    pub waiting: Vec<Value>,
    pub scrum: Scrum,
}

/// 예정 · 진행 중 가운데 오늘 볼 내 할 일. `total` 은 줄이기 전 수.
#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Todo {
    pub items: Vec<Value>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Scrum {
    pub morning: String,
    pub evening: String,
}

/// Scrum 글의 머리말. 화면에 보이는 글은 화면 언어로 옮기고, vault 에 남는 글은 화면 언어가 바뀌어도 같게 영어로 둔다.
#[derive(Debug, Clone)]
pub struct ScrumHeads {
    yesterday: String,
    today: String,
    blockers: String,
    done_today: String,
    in_progress: String,
    tomorrow: String,
}

impl ScrumHeads {
    pub fn english() -> Self {
        Self::with(|_, en| en.into())
    }

    pub fn translated(t: impl Fn(&str) -> String) -> Self {
        Self::with(|key, _| t(key))
    }

    fn with(text: impl Fn(&str, &str) -> String) -> Self {
        Self {
            yesterday: text("server.scrum.yesterday", "Yesterday"),
            today: text("server.scrum.today", "Today"),
            blockers: text("server.scrum.blockers", "Blockers"),
            done_today: text("server.scrum.done_today", "Done today"),
            in_progress: text("server.scrum.in_progress", "In progress"),
            tomorrow: text("server.scrum.tomorrow", "Tomorrow"),
        }
    }
}

/// 원문 쪽에서 닫혀 자동으로 끝난 할 일 (Reopen 가능).
pub(crate) fn auto_closed(item: &Item) -> bool {
    item.meta
        .get("auto_closed")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || (status_of(item) == "done"
            && item.meta.get("closed_by").and_then(Value::as_str) == Some("source"))
}

fn priority_rank(p: Option<&str>) -> u8 {
    match p {
        Some("P0") => 0,
        Some("P1") => 1,
        Some("P2") => 2,
        Some("P3") => 3,
        _ => 4,
    }
}

/// 화면이 고친 우선순위가 먼저, 없으면 원문 우선순위.
fn urgency(item: &Item) -> u8 {
    match item.priority_level.as_deref() {
        Some("urgent") => 0,
        Some("high") => 1,
        Some("medium") => 2,
        Some("low") => 3,
        _ => priority_rank(item.priority.as_deref()),
    }
}

/// 오늘 할 일: 오늘 하기로 한 것, 기한이 오늘이거나 지난 것, 진행 중, 그다음 우선순위 순.
pub(crate) fn todo_list(
    items: &[Item],
    decisions: &[Decision],
    today: NaiveDate,
    me: Option<&str>,
) -> Todo {
    let by_id: HashMap<&str, &Decision> =
        decisions.iter().map(|d| (d.item_id.as_str(), d)).collect();
    let mut list: Vec<(&Item, Option<&Decision>)> = items
        .iter()
        .filter(|i| i.kind == "task" && !is_deleted(i))
        .filter(|i| matches!(status_of(i), "todo" | "in_progress"))
        .filter(|i| me.is_none_or(|h| belongs(i, h, true)))
        .filter_map(|i| {
            let d = by_id
                .get(i.id.as_str())
                .copied()
                .filter(|d| decide::effective(d, decide::basis_of(i).as_deref(), today));
            let put_off = d.is_some_and(|d| d.action != "today");
            (!put_off).then_some((i, d))
        })
        .collect();
    list.sort_by_key(|(i, d)| {
        let group = if i.due.is_some_and(|due| due <= today) {
            0
        } else if status_of(i) == "in_progress" {
            1
        } else {
            2
        };
        (
            d.is_none(),
            group,
            urgency(i),
            i.due.is_none(),
            i.due,
            std::cmp::Reverse(i.updated_at),
        )
    });
    Todo {
        total: list.len(),
        items: list
            .into_iter()
            .take(TODO_SHOWN)
            .map(|(i, d)| card(i, d))
            .collect(),
    }
}

/// 끝낼지 묻는 할 일 (`meta.finish_ask`). 최근에 물은 것이 먼저.
pub(crate) fn finish_asks(c: &Connection, workspace: Option<&str>) -> AppResult<Vec<Item>> {
    let mut items = load_items(c, workspace)?;
    items.retain(|i| {
        i.is_open() && !is_deleted(i) && i.meta.get("finish_ask").is_some_and(|v| !v.is_null())
    });
    Ok(items)
}

/// 카드 JSON (`auto_closed` · `decision` 덧붙임).
pub(crate) fn card(item: &Item, d: Option<&Decision>) -> Value {
    let mut v = item.to_json();
    if let Value::Object(m) = &mut v {
        m.insert("auto_closed".into(), json!(auto_closed(item)));
        if let Some(d) = d {
            m.insert(
                "decision".into(),
                json!({"action": d.action, "until": d.until}),
            );
        }
    }
    v
}

/// `items` 는 열린 할 일 + 최근 끝낸 할 일.
pub(crate) fn arrange(
    items: &[Item],
    decisions: &[Decision],
    today: NaiveDate,
) -> (Board, HashMap<String, usize>, Vec<Value>, Summary) {
    let by_id: HashMap<&str, &Decision> =
        decisions.iter().map(|d| (d.item_id.as_str(), d)).collect();
    let mut cols: HashMap<&str, Vec<(&Item, Option<&Decision>)>> = HashMap::new();
    let mut waiting: Vec<(&Item, &Decision)> = Vec::new();
    let mut summary = Summary::default();
    for it in items.iter().filter(|i| i.kind == "task" && !is_deleted(i)) {
        let st = status_of(it);
        if st == "canceled" {
            continue;
        }
        let d = by_id
            .get(it.id.as_str())
            .copied()
            .filter(|d| decide::effective(d, decide::basis_of(it).as_deref(), today));
        if st != "done" {
            if let Some(d) = d {
                match d.action.as_str() {
                    "ignore" => continue,
                    "tomorrow" | "date" => {
                        waiting.push((it, d));
                        continue;
                    }
                    _ => {}
                }
            }
            if it.meta.get("finish_ask").is_some_and(|v| !v.is_null()) {
                summary.check += 1;
            }
            if is_request(it, d) {
                summary.requests += 1;
            }
        }
        let col = if COLUMNS.contains(&st) { st } else { "todo" };
        cols.entry(col).or_default().push((it, d));
    }
    let mut board = Board::default();
    let mut counts = HashMap::new();
    for c in COLUMNS {
        let mut v = cols.remove(c).unwrap_or_default();
        if c == "done" {
            v.sort_by_key(|a| std::cmp::Reverse(a.0.done_at));
        } else {
            v.sort_by(|a, b| {
                let ka = (
                    a.1.map(|d| d.action != "today").unwrap_or(true),
                    priority_rank(a.0.priority.as_deref()),
                    a.0.due.is_none(),
                    a.0.due,
                );
                let kb = (
                    b.1.map(|d| d.action != "today").unwrap_or(true),
                    priority_rank(b.0.priority.as_deref()),
                    b.0.due.is_none(),
                    b.0.due,
                );
                ka.cmp(&kb).then(b.0.updated_at.cmp(&a.0.updated_at))
            });
        }
        counts.insert(c.to_string(), v.len());
        *board.column_mut(c) = v
            .into_iter()
            .take(PER_COLUMN)
            .map(|(i, d)| card(i, d))
            .collect();
    }
    waiting.sort_by_key(|a| a.1.until);
    summary.waiting = waiting.len();
    let waiting = waiting.into_iter().map(|(i, d)| card(i, Some(d))).collect();
    (board, counts, waiting, summary)
}

/// 밖에서 들어와 아직 아무것도 정하지 않은 할 일 (Today 의 요청 수와 요청 목록이 같이 쓴다).
/// Task MCP 에서 온 것은 할 일인지 이미 정해졌으므로 뺀다.
fn is_request(item: &Item, d: Option<&Decision>) -> bool {
    crate::tasks::is_external(&item.source)
        && item.meta.get("task_mcp").is_none()
        && matches!(status_of(item), "backlog" | "todo")
        && d.is_none()
}

pub(crate) fn requests(
    c: &Connection,
    workspace: Option<&str>,
    today: NaiveDate,
) -> AppResult<Vec<Item>> {
    let mut items = load_items(c, workspace)?;
    let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    let decisions = decide::for_items(c, &ids)?;
    items.retain(|i| {
        let d = decisions.iter().find(|d| {
            d.item_id == i.id && decide::effective(d, decide::basis_of(i).as_deref(), today)
        });
        !is_deleted(i) && is_request(i, d)
    });
    Ok(items)
}

fn is_deleted(item: &Item) -> bool {
    item.meta.get("deleted").and_then(Value::as_bool) == Some(true)
}

/// 보드에 올릴 후보 (열린 할 일 + 최근 끝낸 할 일).
pub(crate) fn load_items(c: &Connection, workspace: Option<&str>) -> AppResult<Vec<Item>> {
    let done_since = Ms(chrono::Utc::now() - Days::new(DONE_DAYS));
    all(
        c,
        &format!(
            "SELECT {ITEM_COLUMNS} FROM items
             WHERE kind = 'task' AND invalid_at IS NULL AND (?2 IS NULL OR workspace = ?2)
               AND (COALESCE(status,'todo') NOT IN ('done','canceled')
                    OR (status = 'done' AND done_at > ?1))
             ORDER BY updated_at DESC NULLS LAST LIMIT 5000"
        ),
        params![done_since, workspace],
        Item::from_row,
    )
}

/// 사람 거르기. `me` 면 담당이 비어 있는 것도 내 것.
pub(crate) fn belongs(item: &Item, handle: &str, me: bool) -> bool {
    match item.meta.get("assignee").and_then(Value::as_str) {
        Some(a) => a == handle,
        None => {
            me || item
                .tags
                .iter()
                .any(|t| t == handle || t.trim_start_matches('@') == handle)
        }
    }
}

fn line(i: &Item) -> String {
    format!("• {}", crate::notes::slack_title(i))
}

fn block(out: &mut Vec<String>, heading: &str, lines: Vec<String>) {
    out.push(format!("*{heading}*"));
    if lines.is_empty() {
        out.push("• -".into());
    } else {
        out.extend(lines);
    }
}

/// Scrum 글. `items` 는 보드 후보와 같다.
pub(crate) fn scrum_text(
    kind: &str,
    items: &[Item],
    today: NaiveDate,
    heads: &ScrumHeads,
) -> String {
    let yesterday = today - Days::new(1);
    let tomorrow = today + Days::new(1);
    let done_on = |d: NaiveDate| -> Vec<String> {
        items
            .iter()
            .filter(|i| status_of(i) == "done" && i.done_at.map(kst_date) == Some(d))
            .map(line)
            .collect()
    };
    let doing: Vec<String> = items
        .iter()
        .filter(|i| matches!(status_of(i), "in_progress" | "in_review"))
        .map(line)
        .collect();
    let blocked: Vec<String> = items
        .iter()
        .filter(|i| {
            i.is_open()
                && i.meta
                    .get("blocked")
                    .is_some_and(|v| !v.is_null() && v != &json!(false))
        })
        .map(line)
        .collect();
    let mut out = Vec::new();
    if kind == "evening" {
        block(&mut out, &heads.done_today, done_on(today));
        block(&mut out, &heads.in_progress, doing);
        let next: Vec<String> = items
            .iter()
            .filter(|i| status_of(i) == "todo" && i.due.is_some_and(|d| d <= tomorrow))
            .map(line)
            .collect();
        block(&mut out, &heads.tomorrow, next);
    } else {
        block(&mut out, &heads.yesterday, done_on(yesterday));
        let mut plan = doing;
        plan.extend(
            items
                .iter()
                .filter(|i| status_of(i) == "todo" && i.due.is_some_and(|d| d <= today))
                .map(line),
        );
        block(&mut out, &heads.today, plan);
        block(&mut out, &heads.blockers, blocked);
    }
    out.join("\n")
}

pub(crate) fn today(
    c: &Connection,
    workspace: Option<&str>,
    today: NaiveDate,
    me: Option<&str>,
    heads: &ScrumHeads,
) -> AppResult<Today> {
    let items = load_items(c, workspace)?;
    let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    let decisions = decide::for_items(c, &ids)?;
    let (board, counts, waiting, summary) = arrange(&items, &decisions, today);
    let todo = todo_list(&items, &decisions, today, me);
    let mine: Vec<Item> = match me {
        Some(h) => items.into_iter().filter(|i| belongs(i, h, true)).collect(),
        None => items,
    };
    let scrum = Scrum {
        morning: scrum_text("morning", &mine, today, heads),
        evening: scrum_text("evening", &mine, today, heads),
    };
    Ok(Today {
        summary,
        board,
        counts,
        todo,
        waiting,
        scrum,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::Utc;
    use proptest::prelude::*;

    pub fn item(id: usize, status: &str, source: &str, priority: Option<&str>) -> Item {
        Item {
            id: format!("ID{id:06}"),
            kind: "task".into(),
            title: Some(format!("t{id}")),
            body: None,
            source: source.into(),
            source_id: format!("s{id}"),
            url: None,
            workspace: "default".into(),
            project: None,
            status: Some(status.into()),
            priority_level: None,
            priority: priority.map(str::to_string),
            due: None,
            tier: None,
            tags: vec![],
            meta: json!({}),
            created_at: Some(Utc::now()),
            updated_at: Some(Utc::now()),
            done_at: if status == "done" {
                Some(Utc::now())
            } else {
                None
            },
        }
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 12).unwrap()
    }

    #[test]
    fn waiting_and_ignore_leave_board() {
        let items = vec![
            item(1, "todo", "slack", None),
            item(2, "todo", "manual", Some("P0")),
            item(3, "todo", "manual", None),
        ];
        let mk = |id: &str, action: &str, until| Decision {
            item_id: id.into(),
            action: action.into(),
            until,
            basis_status: None,
            reason: None,
            prev: None,
            decided_at: Utc::now(),
        };
        let ds = vec![
            mk("ID000001", "tomorrow", today().succ_opt()),
            mk("ID000003", "ignore", None),
        ];
        let (b, counts, waiting, s) = arrange(&items, &ds, today());
        assert_eq!(b.todo.len(), 1);
        assert_eq!(b.todo[0]["id"], "ID000002");
        assert_eq!(waiting.len(), 1);
        assert_eq!(s.waiting, 1);
        assert_eq!(s.requests, 0);
        assert_eq!(counts["todo"], 1);
        // 미룬 날이 지나면 다시 보드로
        let (b, _, _, s) = arrange(&items, &ds, today() + Days::new(2));
        assert_eq!(b.todo.len(), 2);
        assert_eq!(s.requests, 1);
    }

    #[test]
    fn task_mcp_work_is_not_a_request() {
        let mut mine = item(1, "todo", "linear", None);
        assert!(is_request(&mine, None));
        mine.meta = json!({"task_mcp": {}});
        assert!(!is_request(&mine, None));
    }

    #[test]
    fn auto_closed_flag_and_scrum() {
        let mut d = item(1, "done", "linear", None);
        d.meta = json!({"auto_closed": true});
        let (b, _, _, _) = arrange(&[d.clone()], &[], today());
        assert_eq!(b.done[0]["auto_closed"], true);
        let items = [d, item(2, "in_progress", "manual", None)];
        let day = tting_task_manager_base::time::today_kst();
        let t = scrum_text("evening", &items, day, &ScrumHeads::english());
        assert!(t.contains("*Done today*") && t.contains("t1") && t.contains("t2"));

        let heads = ScrumHeads::translated(|key| format!("<{key}>"));
        assert_eq!(
            scrum_text("evening", &items, day, &heads),
            "*<server.scrum.done_today>*\n• t1\n*<server.scrum.in_progress>*\n• t2\n*<server.scrum.tomorrow>*\n• -"
        );
        assert_eq!(
            scrum_text("morning", &[], day, &heads),
            "*<server.scrum.yesterday>*\n• -\n*<server.scrum.today>*\n• -\n*<server.scrum.blockers>*\n• -"
        );
    }

    #[test]
    fn todo_puts_due_then_in_progress_then_priority_and_caps() {
        let day = today();
        let mut due = item(1, "todo", "manual", None);
        due.due = Some(day);
        let doing = item(2, "in_progress", "manual", None);
        let mut high = item(3, "todo", "manual", None);
        high.priority_level = Some("high".into());
        let low = item(4, "todo", "manual", Some("P3"));
        let mut later = item(5, "todo", "manual", None);
        later.due = Some(day + Days::new(3));
        later.priority_level = Some("urgent".into());
        let mut theirs = item(6, "todo", "manual", None);
        theirs.meta = json!({"assignee": "sam"});
        let hidden = [
            item(7, "backlog", "manual", None),
            item(8, "in_review", "manual", None),
            item(9, "done", "manual", None),
        ];
        let mut all = vec![low, later, high, doing, due, theirs];
        all.extend(hidden);
        let t = todo_list(&all, &[], day, Some("alex"));
        let ids: Vec<&str> = t.items.iter().map(|v| v["id"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            ["ID000001", "ID000002", "ID000005", "ID000003", "ID000004"]
        );
        assert_eq!(t.total, 5);

        // 미룬 것은 빠지고, 오늘 하기로 한 것은 맨 앞
        let mk = |id: &str, action: &str, until| Decision {
            item_id: id.into(),
            action: action.into(),
            until,
            basis_status: None,
            reason: None,
            prev: None,
            decided_at: Utc::now(),
        };
        let ds = [
            mk("ID000001", "tomorrow", day.succ_opt()),
            mk("ID000004", "today", None),
        ];
        let t = todo_list(&all, &ds, day, Some("alex"));
        let ids: Vec<&str> = t.items.iter().map(|v| v["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["ID000004", "ID000002", "ID000005", "ID000003"]);

        let many: Vec<Item> = (0..30).map(|n| item(n, "todo", "manual", None)).collect();
        let t = todo_list(&many, &[], day, None);
        assert_eq!((t.items.len(), t.total), (TODO_SHOWN, 30));
    }

    proptest! {
        /// 칸당 20장을 넘지 않고, counts 는 칸 전체 수와 맞고, 카드는 한 곳에만 있다.
        #[test]
        fn board_caps_columns(specs in prop::collection::vec((prop::sample::select(vec!["backlog","todo","in_progress","in_review","done","canceled"]), prop::sample::select(vec!["manual","slack"]), prop::option::of(prop::sample::select(vec!["P0","P1","P3"]))), 0..120)) {
            let items: Vec<Item> = specs.iter().enumerate().map(|(n, (s, src, p))| item(n, s, src, *p)).collect();
            let (b, counts, waiting, _) = arrange(&items, &[], today());
            let mut seen = std::collections::HashSet::new();
            for c in COLUMNS {
                let col = b.column(c);
                prop_assert!(col.len() <= PER_COLUMN);
                let total = specs.iter().filter(|(s, _, _)| *s == c).count();
                prop_assert_eq!(counts[c], total);
                prop_assert_eq!(col.len(), total.min(PER_COLUMN));
                for v in col {
                    prop_assert!(seen.insert(v["id"].as_str().unwrap().to_string()));
                }
            }
            prop_assert!(waiting.is_empty());
        }
    }
}
