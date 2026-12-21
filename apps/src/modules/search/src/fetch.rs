//! app 원본(할 일 · Run · 대화) 후보. 낱말 채널은 전문 검색 색인, 최신성과 본문은 `app.sqlite`.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip;
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Ms, Store, db_err};
use tting_task_manager_index::{Filters, Hit, Indexes};

use crate::{Bucket, Candidate, Ranks, Truth, rank_by};

/// 색인 키 `app:<표>:<행 키>` 의 원본 이름.
const APP_SOURCE: &str = "app";
/// 다른 원본(memory) · 다른 버킷이 섞여 나오므로 채널 수보다 넉넉히 받는다.
const OVERSAMPLE: usize = 4;

/// 낱말 채널에 남기는 히트: 1등 BM25 점수의 이 비율 이상.
/// 질의 낱말 하나만 겹친 것이 최신성 순위를 업고 제대로 맞은 것을 밀어내지 않게 한다.
pub const KEYWORD_MIN_SHARE: f32 = 0.6;

/// 점수 내림차순 히트에서 1등 점수의 `KEYWORD_MIN_SHARE` 이상만.
pub fn strong_hits(hits: Vec<Hit>) -> Vec<Hit> {
    let top = hits.first().map(|h| h.score).unwrap_or_default();
    hits.into_iter()
        .filter(|h| h.score >= top * KEYWORD_MIN_SHARE)
        .collect()
}

/// 질의 맥락 (qualifierMatch 재료).
#[derive(Debug, Clone, Default)]
pub struct QualCtx {
    pub scope: Option<String>,
    pub env: Option<String>,
    pub repo: Option<String>,
}

/// 맥락 차원 중 qualifiers 와 맞는 비율 (`all`·같은 값이면 일치).
pub fn qualifier_match(q: &Value, ctx: &QualCtx) -> f64 {
    let dims = [
        ("scope", &ctx.scope),
        ("env", &ctx.env),
        ("repo", &ctx.repo),
    ];
    let asked: Vec<_> = dims.iter().filter(|(_, v)| v.is_some()).collect();
    if asked.is_empty() {
        return 0.0;
    }
    let hit = asked
        .iter()
        .filter(|(k, v)| {
            let want = v.as_deref().unwrap_or_default();
            match q.get(*k).and_then(Value::as_str) {
                Some(have) => have == want || have == "all",
                None => false,
            }
        })
        .count();
    hit as f64 / asked.len() as f64
}

pub fn bucket_of_type(t: Option<&str>) -> Bucket {
    match t {
        Some("work_item") | Some("issue") => Bucket::Work,
        Some("episode") => Bucket::Episode,
        _ => Bucket::Knowledge,
    }
}

pub fn truth_of(status: Option<&str>, rank: Option<&str>) -> Truth {
    if status == Some("deprecated") || rank == Some("deprecated") {
        Truth::Deprecated
    } else if status == Some("draft") {
        Truth::Candidate
    } else {
        Truth::Confirmed
    }
}

struct AppRow {
    id: String,
    title: Option<String>,
    snippet: String,
    status: Option<String>,
    ts: Option<DateTime<Utc>>,
}

/// 표마다 (버킷, 행 키 목록을 받아 행을 읽는 SQL). 행 키 열은 색인 키와 같은 모양으로 만든다.
const TABLES: [(&str, Bucket, &str); 3] = [
    (
        "items",
        Bucket::Work,
        "SELECT id, title, substr(coalesce(body, ''), 1, 200), status, coalesce(updated_at, created_at)
           FROM items WHERE invalid_at IS NULL AND id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "runs",
        Bucket::Episode,
        "SELECT id, coalesce(draft_title, substr(note, 1, 80)), substr(coalesce(summary, note, ''), 1, 200), state, updated_at
           FROM runs WHERE deleted_at IS NULL AND id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "chat_messages",
        Bucket::Chat,
        "SELECT session_id || '/' || seq, NULL, substr(coalesce(text, ''), 1, 200), role, at
           FROM chat_messages WHERE session_id || '/' || seq IN (SELECT value FROM json_each(?1))
            AND session_id NOT IN (SELECT id FROM chat_sessions WHERE deleted_at IS NOT NULL)",
    ),
];

fn rows(c: &Connection, sql: &str, keys: &[String]) -> AppResult<Vec<AppRow>> {
    let mut st = c.prepare_cached(sql).map_err(db_err)?;
    let it = st
        .query_map(params![Json(keys)], |r| {
            Ok(AppRow {
                id: r.get(0)?,
                title: r.get(1)?,
                snippet: r.get(2)?,
                status: r.get(3)?,
                ts: r.get::<_, Option<Ms>>(4)?.map(|m| m.0),
            })
        })
        .map_err(db_err)?;
    it.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

/// 채팅 행 키 `<세션>/<순번>` 은 화면에 `<세션>:<순번>` 으로 낸다.
fn public_id(table: &str, key: &str) -> String {
    if table == "chat_messages" {
        key.replacen('/', ":", 1)
    } else {
        key.to_string()
    }
}

fn candidate(bucket: Bucket, id: String, row: &AppRow, ranks: Ranks) -> Candidate {
    Candidate {
        id,
        bucket,
        ranks,
        truth: if bucket == Bucket::Chat {
            Truth::Candidate
        } else {
            Truth::Confirmed
        },
        qualifier_match: 0.0,
        title: row
            .title
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| clip(&row.snippet, 60)),
        snippet: row.snippet.clone(),
        meta: json!({"status": row.status, "ts": row.ts}),
    }
}

/// 할 일(work) · Run(episode) · 대화(chat). 표마다 낱말 순위 `per_channel` 개, 그 안에서 최신성 순위.
pub async fn app_candidates(
    idx: &Indexes,
    app: &Store,
    q: &str,
    per_channel: usize,
) -> AppResult<Vec<Candidate>> {
    let filters = Filters {
        buckets: vec![Bucket::Work, Bucket::Episode, Bucket::Chat],
        ..Default::default()
    };
    let hits = strong_hits(idx.text.search(
        q,
        &filters,
        per_channel * TABLES.len() * OVERSAMPLE,
    )?);
    let mut by_table: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for h in &hits {
        let mut parts = h.id.splitn(3, ':');
        let (Some(APP_SOURCE), Some(table), Some(key)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let Some((name, ..)) = TABLES.iter().find(|(n, ..)| *n == table) {
            let keys = by_table.entry(name).or_default();
            if keys.len() < per_channel {
                keys.push(key.to_string());
            }
        }
    }
    let loaded = app
        .read(move |c| {
            let mut out = Vec::new();
            for (table, bucket, sql) in TABLES {
                let Some(keys) = by_table.get(table) else {
                    continue;
                };
                let mut found: BTreeMap<String, AppRow> = rows(c, sql, keys)?
                    .into_iter()
                    .map(|r| (r.id.clone(), r))
                    .collect();
                let ordered: Vec<AppRow> = keys.iter().filter_map(|k| found.remove(k)).collect();
                out.push((table, bucket, ordered));
            }
            Ok(out)
        })
        .await?;
    let mut out = Vec::new();
    for (table, bucket, ordered) in loaded {
        let rec: BTreeMap<String, usize> = rank_by(
            &ordered
                .iter()
                .filter_map(|r| r.ts.map(|t| (r.id.clone(), t.timestamp_millis() as f64)))
                .collect::<Vec<_>>(),
        )
        .into_iter()
        .collect();
        for (i, r) in ordered.iter().enumerate() {
            let ranks = Ranks {
                keyword: Some(i + 1),
                recency: rec.get(&r.id).copied(),
                ..Default::default()
            };
            out.push(candidate(bucket, public_id(table, &r.id), r, ranks));
        }
    }
    Ok(out)
}

/// 색인이 아직 없을 때: 제목이 질의를 품은 할 일 · Run 을 최근 순으로.
pub async fn app_title_match(app: &Store, q: &str, limit: usize) -> AppResult<Vec<Candidate>> {
    let needle = q.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    let sqls = [
        (
            Bucket::Work,
            "SELECT id, title, substr(coalesce(body, ''), 1, 200), status, coalesce(updated_at, created_at)
               FROM items WHERE invalid_at IS NULL AND instr(lower(coalesce(title, '')), ?1) > 0
              ORDER BY coalesce(updated_at, created_at) DESC LIMIT ?2",
        ),
        (
            Bucket::Episode,
            "SELECT id, coalesce(draft_title, substr(note, 1, 80)), substr(coalesce(summary, note, ''), 1, 200), state, updated_at
               FROM runs WHERE deleted_at IS NULL AND instr(lower(coalesce(draft_title, note, '')), ?1) > 0
              ORDER BY updated_at DESC LIMIT ?2",
        ),
    ];
    app.read(move |c| {
        let mut out = Vec::new();
        for (bucket, sql) in sqls {
            let mut st = c.prepare_cached(sql).map_err(db_err)?;
            let found = st
                .query_map(params![needle, limit as i64], |r| {
                    Ok(AppRow {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        snippet: r.get(2)?,
                        status: r.get(3)?,
                        ts: r.get::<_, Option<Ms>>(4)?.map(|m| m.0),
                    })
                })
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            for (i, r) in found.iter().enumerate() {
                let ranks = Ranks {
                    keyword: Some(i + 1),
                    ..Default::default()
                };
                out.push(candidate(bucket, r.id.clone(), r, ranks));
            }
        }
        Ok(out)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualifier_matching() {
        let ctx = QualCtx {
            env: Some("prod".into()),
            scope: Some("ai-tting".into()),
            repo: None,
        };
        assert_eq!(
            qualifier_match(&json!({"env": "prod", "scope": "ai-tting"}), &ctx),
            1.0
        );
        assert_eq!(qualifier_match(&json!({"env": "all"}), &ctx), 0.5);
        assert_eq!(qualifier_match(&json!({"env": "alpha"}), &ctx), 0.0);
        assert_eq!(qualifier_match(&json!({}), &QualCtx::default()), 0.0);
        assert_eq!(public_id("chat_messages", "s1/3"), "s1:3");
        assert_eq!(bucket_of_type(Some("issue")), Bucket::Work);
    }
}
