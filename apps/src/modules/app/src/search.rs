//! 통합 검색 (`app.search` · MCP `search`) — 할 일·Run·대화·일지·메모. pg_trgm 유사도 순.
//! knowledge 칸은 비워 둔다 (화면이 `knowledge.search` 를 따로 부른다).

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::refs::to_ref;
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::tasks::like_pattern;

pub const SECTIONS: [&str; 6] = ["knowledge", "tasks", "runs", "chats", "days", "memos"];
pub const PER_SECTION_DEFAULT: i64 = 20;

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub r#ref: String,
    pub title: String,
    pub snippet: String,
    pub route: Value,
}

/// 맞은 곳 앞뒤를 잘라 보여준다 (문자 단위).
pub fn snippet(text: &str, q: &str, width: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    let lower: Vec<char> = flat.to_lowercase().chars().collect();
    let needle: Vec<char> = q.trim().to_lowercase().chars().collect();
    let pos = if needle.is_empty() || lower.len() != chars.len() {
        None
    } else {
        lower
            .windows(needle.len())
            .position(|w| w == needle.as_slice())
    };
    let start = pos.map(|p| p.saturating_sub(width / 3)).unwrap_or(0);
    let end = (start + width).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

#[derive(FromRow)]
struct ItemHit {
    id: String,
    title: Option<String>,
    body: Option<String>,
    task_id: Option<String>,
}

async fn items_of(pool: &PgPool, kinds: &[&str], q: &str, limit: i64) -> AppResult<Vec<ItemHit>> {
    let kinds: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
    sqlx::query_as::<_, ItemHit>(
        "SELECT id, title, body, meta->>'task_id' AS task_id FROM items
         WHERE kind = ANY($1) AND invalid_at IS NULL AND (title ILIKE $2 OR body ILIKE $2)
         ORDER BY GREATEST(similarity(COALESCE(title,''), $3), similarity(COALESCE(body,''), $3) * 0.8) DESC, updated_at DESC NULLS LAST
         LIMIT $4",
    )
    .bind(&kinds)
    .bind(like_pattern(q))
    .bind(q.trim())
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

fn text_hit(title: Option<&str>, body: Option<&str>, q: &str) -> String {
    match body.filter(|b| b.to_lowercase().contains(&q.trim().to_lowercase())) {
        Some(b) => snippet(b, q, 120),
        None => snippet(body.or(title).unwrap_or_default(), q, 120),
    }
}

#[derive(FromRow)]
struct RunHit {
    id: String,
    task_id: String,
    title: Option<String>,
    text: Option<String>,
}

#[derive(FromRow)]
struct ChatHit {
    session_id: String,
    seq: i32,
    title: Option<String>,
    text: Option<String>,
    task_id: Option<String>,
}

/// `{ sections: { knowledge, tasks, runs, chats, days, memos } }`
pub async fn search(
    pool: &PgPool,
    q: &str,
    sections: Option<&[String]>,
    limit: i64,
) -> AppResult<Value> {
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
        let hits: Vec<Hit> = items_of(pool, &["task"], q, limit)
            .await?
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
        let hits: Vec<Hit> = items_of(pool, &["note", "comment"], q, limit)
            .await?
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
        let hits: Vec<Hit> = items_of(pool, &["daily"], q, limit)
            .await?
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
        let rows = sqlx::query_as::<_, RunHit>(
            "SELECT r.id, r.task_id, COALESCE(r.draft_title, i.title) AS title,
                    concat_ws(' · ', r.summary, r.note, r.plan) AS text
             FROM runs r LEFT JOIN items i ON i.id = r.task_id
             WHERE r.note ILIKE $1 OR r.summary ILIKE $1 OR r.draft_title ILIKE $1 OR r.plan ILIKE $1 OR r.draft_body ILIKE $1
             ORDER BY r.updated_at DESC LIMIT $2",
        )
        .bind(like_pattern(q))
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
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
        let rows = sqlx::query_as::<_, ChatHit>(
            "SELECT m.session_id, m.seq, s.title, m.text, s.task_id
             FROM chat_messages m JOIN chat_sessions s ON s.id = m.session_id
             WHERE s.deleted_at IS NULL AND m.role IN ('user','assistant') AND m.text ILIKE $1
             ORDER BY similarity(m.text, $2) DESC, m.at DESC LIMIT $3",
        )
        .bind(like_pattern(q))
        .bind(q.trim())
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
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
