//! 통합 검색 (`app.search` · MCP `search`) — 할 일·Run·대화·일지·메모. 제목에 맞은 것을 먼저, 그다음 최근 순.
//! knowledge 칸은 비워 둔다 (화면이 `knowledge.search` 를 따로 부른다).

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::refs::to_ref;
use tting_os_base::text::clip;
use tting_os_base::{AppError, AppResult};
use tting_os_db::rusqlite::{Connection, params};
use tting_os_db::{Json, Store, all, like_pattern};

pub(crate) const SECTIONS: [&str; 6] = ["knowledge", "tasks", "runs", "chats", "days", "memos"];
pub(crate) const PER_SECTION_DEFAULT: i64 = 20;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Hit {
    pub r#ref: String,
    pub title: String,
    pub snippet: String,
    pub route: Value,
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

struct ItemHit {
    id: String,
    title: Option<String>,
    body: Option<String>,
    task_id: Option<String>,
}

// TODO(TNG-5242): 낱말 검색은 2C 에서 Tantivy 색인으로 바꾼다.
fn items_of(c: &Connection, kinds: &[&str], q: &str, limit: i64) -> AppResult<Vec<ItemHit>> {
    all(
        c,
        "SELECT id, title, body, meta ->> 'task_id' AS task_id FROM items
         WHERE kind IN (SELECT value FROM json_each(?1)) AND invalid_at IS NULL
           AND (title LIKE ?2 ESCAPE '\\' OR body LIKE ?2 ESCAPE '\\')
         ORDER BY instr(lower(COALESCE(title,'')), lower(?3)) > 0 DESC, updated_at DESC NULLS LAST
         LIMIT ?4",
        params![Json(kinds), like_pattern(q), q.trim(), limit],
        |r| {
            Ok(ItemHit {
                id: r.get(0)?,
                title: r.get(1)?,
                body: r.get(2)?,
                task_id: r.get(3)?,
            })
        },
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

/// `{ sections: { knowledge, tasks, runs, chats, days, memos } }`
pub(crate) async fn search(
    db: &Store,
    q: &str,
    sections: Option<Vec<String>>,
    limit: i64,
) -> AppResult<Value> {
    let q = q.to_owned();
    db.read(move |c| search_in(c, &q, sections.as_deref(), limit))
        .await
}

fn search_in(c: &Connection, q: &str, sections: Option<&[String]>, limit: i64) -> AppResult<Value> {
    if q.trim().is_empty() {
        return Err(AppError::invalid("search query is empty"));
    }
    let want = |s: &str| sections.is_none_or(|ss| ss.is_empty() || ss.iter().any(|x| x == s));
    if let Some(ss) = sections
        && let Some(bad) = ss.iter().find(|s| !SECTIONS.contains(&s.as_str()))
    {
        return Err(AppError::invalid(format!("unknown search section: {bad}")));
    }
    let limit = limit.clamp(1, 100);
    let mut out = serde_json::Map::new();
    out.insert("knowledge".into(), json!([]));
    if want("tasks") {
        let hits: Vec<Hit> = items_of(c, &["task"], q, limit)?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: json!({"screen": "rooms", "task": to_ref(&h.id)}),
            })
            .collect();
        out.insert("tasks".into(), json!(hits));
    }
    if want("memos") {
        let hits: Vec<Hit> = items_of(c, &["note", "comment"], q, limit)
?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: json!({"screen": "memo", "ref": to_ref(&h.id), "task": h.task_id.as_deref().map(to_ref)}),
            })
            .collect();
        out.insert("memos".into(), json!(hits));
    }
    if want("days") {
        let hits: Vec<Hit> = items_of(c, &["daily"], q, limit)?
            .into_iter()
            .map(|h| Hit {
                r#ref: to_ref(&h.id),
                title: h.title.clone().unwrap_or_default(),
                snippet: text_hit(h.title.as_deref(), h.body.as_deref(), q),
                route: json!({"screen": "notes", "ref": to_ref(&h.id), "date": h.title}),
            })
            .collect();
        out.insert("days".into(), json!(hits));
    }
    if want("runs") {
        let rows = all(
            c,
            "SELECT r.id, r.task_id, COALESCE(r.draft_title, i.title) AS title,
                    concat_ws(' · ', r.summary, r.note, r.plan) AS text
             FROM runs r LEFT JOIN items i ON i.id = r.task_id
             WHERE r.note LIKE ?1 ESCAPE '\\' OR r.summary LIKE ?1 ESCAPE '\\' OR r.draft_title LIKE ?1 ESCAPE '\\'
                OR r.plan LIKE ?1 ESCAPE '\\' OR r.draft_body LIKE ?1 ESCAPE '\\'
             ORDER BY r.updated_at DESC LIMIT ?2",
            params![like_pattern(q), limit],
            |r| {
                Ok(RunHit {
                    id: r.get(0)?,
                    task_id: r.get(1)?,
                    title: r.get(2)?,
                    text: r.get(3)?,
                })
            },
        )?;
        let hits: Vec<Hit> = rows
            .into_iter()
            .map(|r| Hit {
                r#ref: to_ref(&r.task_id),
                title: r.title.clone().unwrap_or_else(|| "Run".into()),
                snippet: text_hit(r.title.as_deref(), r.text.as_deref(), q),
                route: json!({"screen": "rooms", "task": to_ref(&r.task_id), "run": r.id}),
            })
            .collect();
        out.insert("runs".into(), json!(hits));
    }
    if want("chats") {
        let rows = all(
            c,
            "SELECT m.session_id, m.seq, s.title, m.text, s.task_id
             FROM chat_messages m JOIN chat_sessions s ON s.id = m.session_id
             WHERE s.deleted_at IS NULL AND m.role IN ('user','assistant') AND m.text LIKE ?1 ESCAPE '\\'
             ORDER BY m.at DESC LIMIT ?2",
            params![like_pattern(q), limit],
            |r| {
                Ok(ChatHit {
                    session_id: r.get(0)?,
                    seq: r.get(1)?,
                    title: r.get(2)?,
                    text: r.get(3)?,
                    task_id: r.get(4)?,
                })
            },
        )?;
        let hits: Vec<Hit> = rows
            .into_iter()
            .map(|c| Hit {
                r#ref: c.task_id.as_deref().map(to_ref).unwrap_or_else(|| c.session_id.clone()),
                title: c.title.clone().unwrap_or_else(|| "Chat".into()),
                snippet: snippet(c.text.as_deref().unwrap_or_default(), q, 120),
                route: json!({"screen": "rooms", "task": c.task_id.as_deref().map(to_ref), "session": c.session_id, "seq": c.seq}),
            })
            .collect();
        out.insert("chats".into(), json!(hits));
    }
    Ok(json!({"sections": out}))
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
}
