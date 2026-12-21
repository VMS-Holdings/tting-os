//! 통합 검색 (`app.search` · MCP `search`) — 할 일·Run·대화·일지·메모·Note 페이지. 전문 검색 색인(BM25) 순위로 찾고
//! 본문은 app.sqlite · vault 파일에서.
//! 색인이 아직 없으면 원본에서 낱말을 품은 것을 제목 일치 먼저 → 최근 순으로 답하고 `preparing` 을 켠다.
//! knowledge 칸은 비워 둔다 (화면이 `knowledge.search` 를 따로 부른다).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Store, all, like_pattern};
use tting_task_manager_index::{Filters, Indexes, NOTE_KEY_PREFIX, NOTE_KIND, Status, index_set};
use tting_task_manager_note::{NoteDoc, note_doc, note_stamps};
use tting_task_manager_runtime::Ctx;

use crate::notes::{NOTE_INBOX, NOTE_SUMMARY};

pub(crate) const SECTIONS: [&str; 7] = [
    "knowledge",
    "tasks",
    "runs",
    "chats",
    "days",
    "memos",
    "pages",
];
pub(crate) const PER_SECTION_DEFAULT: i64 = 20;
/// 색인에는 memory 원본 · 지운 행도 섞여 있어 거른 뒤 모자라지 않게 넉넉히 받는다.
const OVERSAMPLE: usize = 4;

/// 섹션 → (색인 `Doc.kind` 목록, 색인 키 접두사).
const INDEXED: [(&str, &[&str], &str); 6] = [
    ("tasks", &["task"], "app:items:"),
    ("memos", &["note", "comment"], "app:items:"),
    ("days", &["daily"], "app:items:"),
    ("runs", &["run"], "app:runs:"),
    ("chats", &["message"], "app:chat_messages:"),
    ("pages", &[NOTE_KIND], NOTE_KEY_PREFIX),
];

/// 섹션마다 색인 순위대로 늘어선 행 키. 없으면 원본 낱말 일치로 찾는다.
type Ranked = HashMap<&'static str, Vec<String>>;

fn ranked(idx: &Indexes, q: &str, limit: usize) -> AppResult<Ranked> {
    let mut out = Ranked::new();
    for (section, kinds, prefix) in INDEXED {
        let filters = Filters {
            kinds: kinds.iter().map(|k| k.to_string()).collect(),
            ..Default::default()
        };
        let keys = idx
            .text
            .search(q, &filters, limit * OVERSAMPLE)?
            .into_iter()
            .filter_map(|h| h.id.strip_prefix(prefix).map(str::to_string))
            .collect();
        out.insert(section, keys);
    }
    Ok(out)
}

/// 색인 순서를 지킨다: SQL 은 키 목록으로 거르기만 한다.
fn in_rank_order<T>(
    keys: &[String],
    rows: Vec<T>,
    key: impl Fn(&T) -> String,
    limit: i64,
) -> Vec<T> {
    let mut by: HashMap<String, T> = rows.into_iter().map(|r| (key(&r), r)).collect();
    keys.iter()
        .filter_map(|k| by.remove(k))
        .take(limit as usize)
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Hit {
    pub r#ref: String,
    pub title: String,
    pub snippet: String,
    pub route: Value,
    /// Note 페이지의 상위 페이지 제목들.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

/// 맞은 곳 앞뒤를 `width` 글자로 잘라 보여 준다.
pub(crate) fn snippet(text: &str, q: &str, width: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = flat.to_lowercase();
    let needle = q.trim().to_lowercase();
    // 소문자로 바꾸며 글자 수가 달라지면 위치를 옮길 수 없어 앞에서부터 보인다.
    let pos = (!needle.is_empty() && lower.chars().count() == flat.chars().count())
        .then(|| lower.find(&needle))
        .flatten()
        .map(|b| lower[..b].chars().count());
    let start = pos.map(|p| p.saturating_sub(width / 3)).unwrap_or(0);
    let body = clip(&flat.chars().skip(start).collect::<String>(), width);
    if start > 0 {
        format!("…{body}")
    } else {
        body
    }
}

/// 지금 workspace. 할 일 없는 대화에 workspace 가 없으면 기본 workspace 의 것이다.
struct Scope {
    name: String,
    default: String,
}

struct ItemHit {
    id: String,
    title: Option<String>,
    body: Option<String>,
    task_id: Option<String>,
}

fn item_hit(
    r: &tting_task_manager_db::rusqlite::Row<'_>,
) -> tting_task_manager_db::rusqlite::Result<ItemHit> {
    Ok(ItemHit {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        task_id: r.get(3)?,
    })
}

fn items_of(
    c: &Connection,
    kinds: &[&str],
    q: &str,
    keys: Option<&Vec<String>>,
    limit: i64,
    ws: Option<&str>,
) -> AppResult<Vec<ItemHit>> {
    if let Some(keys) = keys {
        let rows = all(
            c,
            "SELECT id, title, body, meta ->> 'task_id' AS task_id FROM items
             WHERE id IN (SELECT value FROM json_each(?1)) AND invalid_at IS NULL
               AND (?2 IS NULL OR workspace = ?2)",
            params![Json(keys), ws],
            item_hit,
        )?;
        return Ok(in_rank_order(keys, rows, |h| h.id.clone(), limit));
    }
    all(
        c,
        "SELECT id, title, body, meta ->> 'task_id' AS task_id FROM items
         WHERE kind IN (SELECT value FROM json_each(?1)) AND invalid_at IS NULL
           AND (title LIKE ?2 ESCAPE '\\' OR body LIKE ?2 ESCAPE '\\')
           AND (?5 IS NULL OR workspace = ?5)
         ORDER BY instr(lower(COALESCE(title,'')), lower(?3)) > 0 DESC, updated_at DESC NULLS LAST
         LIMIT ?4",
        params![Json(kinds), like_pattern(q), q.trim(), limit, ws],
        item_hit,
    )
}

fn text_hit(title: Option<&str>, body: Option<&str>, q: &str) -> String {
    match body.filter(|b| b.to_lowercase().contains(&q.trim().to_lowercase())) {
        Some(b) => snippet(b, q, 120),
        None => snippet(body.or(title).unwrap_or_default(), q, 120),
    }
}

struct RunHit {
    id: String,
    task_id: String,
    title: Option<String>,
    text: Option<String>,
}

struct ChatHit {
    session_id: String,
    seq: i64,
    title: Option<String>,
    text: Option<String>,
    task_id: Option<String>,
}

/// `{ sections: { knowledge, tasks, runs, chats, days, memos }, preparing }`
pub(crate) async fn search(
    ctx: &Ctx,
    q: &str,
    sections: Option<Vec<String>>,
    limit: i64,
    workspace: Option<String>,
) -> AppResult<Value> {
    if q.trim().is_empty() {
        return Err(AppError::invalid("search query is empty"));
    }
    let limit = limit.clamp(1, 100);
    let idx = index_set(ctx)
        .filter(|s| s.status() != Status::Preparing)
        .map(|s| s.current())
        .transpose()?;
    let ranked = idx
        .as_deref()
        .map(|i| ranked(i, q, limit as usize))
        .transpose()?;
    let page_keys = ranked.as_ref().and_then(|r| r.get("pages")).cloned();
    let want_pages = sections
        .as_ref()
        .is_none_or(|ss| ss.is_empty() || ss.iter().any(|s| s == "pages"));
    let db: &Store = ctx.app_sqlite()?;
    let qs = q.to_owned();
    let scope = workspace
        .filter(|w| !w.trim().is_empty())
        .map(|name| Scope {
            name,
            default: ctx.config().default_workspace().to_string(),
        });
    let mut v = db
        .read(move |c| {
            search_in(
                c,
                &qs,
                sections.as_deref(),
                ranked.as_ref(),
                limit,
                scope.as_ref(),
            )
        })
        .await?;
    if want_pages {
        let hits = page_hits(
            &tting_task_manager_note::root(ctx),
            q,
            page_keys.as_deref(),
            limit,
        )?;
        v["sections"]["pages"] = json!(hits);
    }
    v["preparing"] = json!(idx.is_none());
    Ok(v)
}

fn page_hit(d: NoteDoc, q: &str) -> Hit {
    Hit {
        snippet: text_hit(Some(&d.title), Some(&d.body), q),
        route: json!({"screen": "note", "key": d.path}),
        r#ref: d.path,
        context: (!d.trail.is_empty()).then(|| d.trail.join(" / ")),
        title: d.title,
    }
}

/// 색인 순위가 있으면 그 순서로 파일을 읽고, 없으면 모든 페이지에서 낱말을 품은 것을 제목 일치 먼저 → 최근 순으로.
fn page_hits(
    root: &std::path::Path,
    q: &str,
    keys: Option<&[String]>,
    limit: i64,
) -> AppResult<Vec<Hit>> {
    let limit = limit as usize;
    if let Some(keys) = keys {
        let mut out = Vec::new();
        for path in keys {
            if let Some(d) = note_doc(root, path)? {
                out.push(page_hit(d, q));
            }
            if out.len() >= limit {
                break;
            }
        }
        return Ok(out);
    }
    let needle = q.trim().to_lowercase();
    let mut found = Vec::new();
    for (path, _) in note_stamps(root) {
        let Some(d) = note_doc(root, &path)? else {
            continue;
        };
        let in_title = d.title.to_lowercase().contains(&needle);
        if in_title || d.body.to_lowercase().contains(&needle) {
            found.push((in_title, d));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.updated.cmp(&a.1.updated)));
    Ok(found
        .into_iter()
        .take(limit)
        .map(|(_, d)| page_hit(d, q))
        .collect())
}

fn search_in(
    c: &Connection,
    q: &str,
    sections: Option<&[String]>,
    ranked: Option<&Ranked>,
    limit: i64,
    scope: Option<&Scope>,
) -> AppResult<Value> {
    let ws = scope.map(|s| s.name.as_str());
    let keys = |s: &str| ranked.and_then(|r| r.get(s));
    let want = |s: &str| sections.is_none_or(|ss| ss.is_empty() || ss.iter().any(|x| x == s));
    if let Some(ss) = sections
        && let Some(bad) = ss.iter().find(|s| !SECTIONS.contains(&s.as_str()))
    {
        return Err(AppError::invalid(format!("unknown search section: {bad}")));
    }
    let mut out = serde_json::Map::new();
    out.insert("knowledge".into(), json!([]));
    if want("tasks") {
        let hits: Vec<Hit> = items_of(c, &["task"], q, keys("tasks"), limit, ws)?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: json!({"screen": "rooms", "task": to_ref(&h.id)}),
                context: None,
            })
            .collect();
        out.insert("tasks".into(), json!(hits));
    }
    if want("memos") {
        let hits: Vec<Hit> = items_of(c, &["note", "comment"], q, keys("memos"), limit, ws)?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: match h.task_id.as_deref() {
                    Some(t) => json!({"screen": "rooms", "task": to_ref(t)}),
                    None => json!({"screen": "note", "key": NOTE_INBOX, "ref": to_ref(&h.id)}),
                },
                context: None,
            })
            .collect();
        out.insert("memos".into(), json!(hits));
    }
    if want("days") {
        let hits: Vec<Hit> = items_of(c, &["daily"], q, keys("days"), limit, None)?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: json!({"screen": "note", "key": NOTE_SUMMARY, "date": h.title}),
                context: None,
            })
            .collect();
        out.insert("days".into(), json!(hits));
    }
    if want("runs") {
        let run_hit = |r: &tting_task_manager_db::rusqlite::Row<'_>| {
            Ok(RunHit {
                id: r.get(0)?,
                task_id: r.get(1)?,
                title: r.get(2)?,
                text: r.get(3)?,
            })
        };
        const RUN_COLS: &str = "SELECT r.id, r.task_id, COALESCE(r.draft_title, i.title) AS title,
                    concat_ws(' · ', r.summary, r.note, r.plan) AS text
             FROM runs r LEFT JOIN items i ON i.id = r.task_id WHERE r.deleted_at IS NULL";
        let rows = match keys("runs") {
            Some(k) => {
                let rows = all(
                    c,
                    &format!("{RUN_COLS} AND r.id IN (SELECT value FROM json_each(?1)) AND (?2 IS NULL OR i.workspace = ?2)"),
                    params![Json(k), ws],
                    run_hit,
                )?;
                in_rank_order(k, rows, |r| r.id.clone(), limit)
            }
            None => all(
                c,
                &format!("{RUN_COLS}
             AND (r.note LIKE ?1 ESCAPE '\\' OR r.summary LIKE ?1 ESCAPE '\\' OR r.draft_title LIKE ?1 ESCAPE '\\'
                OR r.plan LIKE ?1 ESCAPE '\\' OR r.draft_body LIKE ?1 ESCAPE '\\') AND (?3 IS NULL OR i.workspace = ?3)
             ORDER BY r.updated_at DESC LIMIT ?2"),
                params![like_pattern(q), limit, ws],
                run_hit,
            )?,
        };
        let hits: Vec<Hit> = rows
            .into_iter()
            .map(|r| Hit {
                r#ref: to_ref(&r.task_id),
                title: r.title.clone().unwrap_or_else(|| "Run".into()),
                snippet: text_hit(r.title.as_deref(), r.text.as_deref(), q),
                route: json!({"screen": "rooms", "task": to_ref(&r.task_id), "run": r.id}),
                context: None,
            })
            .collect();
        out.insert("runs".into(), json!(hits));
    }
    if want("chats") {
        let chat_hit = |r: &tting_task_manager_db::rusqlite::Row<'_>| {
            Ok(ChatHit {
                session_id: r.get(0)?,
                seq: r.get(1)?,
                title: r.get(2)?,
                text: r.get(3)?,
                task_id: r.get(4)?,
            })
        };
        const CHAT_COLS: &str = "SELECT m.session_id, m.seq, COALESCE(i.title, s.title), m.text, s.task_id
             FROM chat_messages m JOIN chat_sessions s ON s.id = m.session_id LEFT JOIN items i ON i.id = s.task_id
             WHERE s.deleted_at IS NULL AND m.role IN ('user','assistant')
               AND (?2 IS NULL OR COALESCE(i.workspace, s.workspace, ?3) = ?2)";
        let default = scope.map(|s| s.default.as_str());
        let rows = match keys("chats") {
            Some(k) => {
                let rows = all(
                    c,
                    &format!(
                        "{CHAT_COLS} AND m.session_id || '/' || m.seq IN (SELECT value FROM json_each(?1))"
                    ),
                    params![Json(k), ws, default],
                    chat_hit,
                )?;
                in_rank_order(k, rows, |h| format!("{}/{}", h.session_id, h.seq), limit)
            }
            None => all(
                c,
                &format!("{CHAT_COLS} AND m.text LIKE ?1 ESCAPE '\\' ORDER BY m.at DESC LIMIT ?4"),
                params![like_pattern(q), ws, default, limit],
                chat_hit,
            )?,
        };
        let hits: Vec<Hit> = rows
            .into_iter()
            .map(|c| Hit {
                r#ref: c
                    .task_id
                    .as_deref()
                    .map(to_ref)
                    .unwrap_or_else(|| c.session_id.clone()),
                title: c.title.clone().unwrap_or_else(|| "Chat".into()),
                snippet: snippet(c.text.as_deref().unwrap_or_default(), q, 120),
                route: chat_route(c.task_id.as_deref(), &c.session_id, c.seq),
                context: None,
            })
            .collect();
        out.insert("chats".into(), json!(hits));
    }
    Ok(json!({"sections": out}))
}

fn chat_route(task_id: Option<&str>, session: &str, seq: i64) -> Value {
    match task_id {
        Some(t) => json!({"screen": "rooms", "task": to_ref(t), "session": session, "seq": seq}),
        None => json!({"screen": "chats", "session": session, "seq": seq}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_cuts_around_match() {
        let t = format!("{} 광고 캐시 TTL {}", "가".repeat(100), "나".repeat(100));
        let s = snippet(&t, "캐시", 30);
        assert!(s.contains("캐시") && s.starts_with('…') && s.ends_with('…'));
        assert_eq!(snippet("짧은 글", "없음", 30), "짧은 글");
    }

    #[test]
    fn a_chat_hit_opens_the_task_room_or_the_free_chat() {
        assert_eq!(
            chat_route(Some("T1"), "S1", 3),
            json!({"screen": "rooms", "task": "#T1", "session": "S1", "seq": 3})
        );
        assert_eq!(
            chat_route(None, "S2", 4),
            json!({"screen": "chats", "session": "S2", "seq": 4})
        );
    }
}
