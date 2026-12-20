//! 쌓인 사용 기록 읽기: 이름별 누적 · 날짜별 수 · 거른 목록.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::time::{day_range, kst_date};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Ms, all, scalar};

use super::{Kind, Tokens};
use crate::providers::Provider;

pub(crate) fn file_count(c: &Connection) -> AppResult<i64> {
    scalar(c, "SELECT count(*) FROM skillhub_files", [])
}

/// 이름(과 MCP 도구) 하나의 누적. 토큰은 도구로 나뉘지 않아 `tool` 이 빈 줄에만 있다.
#[derive(Debug, Clone)]
pub(crate) struct Total {
    pub provider: Provider,
    pub kind: Kind,
    pub name: String,
    pub tool: String,
    pub calls: i64,
    pub calls_recent: i64,
    pub tokens: Tokens,
    pub result_chars: i64,
    pub last_at: Option<DateTime<Utc>>,
}

/// 앱이 아는 에이전트의 누적만. 전용 MCP 로 알려 온 다른 AI 는 목록에 둘 스킬 · 서버가 없다.
pub(crate) fn totals(c: &Connection, recent_from: NaiveDate) -> AppResult<Vec<Total>> {
    let used = all(
        c,
        "SELECT provider, kind, name, tool, count(*), sum(at >= ?1), sum(result_chars), max(at)
         FROM skillhub_events GROUP BY provider, kind, name, tool",
        [Ms(day_range(recent_from).0)],
        |r| {
            let provider: String = r.get(0)?;
            let total = Total {
                provider: Provider::Claude,
                kind: Kind::parse(&r.get::<_, String>(1)?),
                name: r.get(2)?,
                tool: r.get(3)?,
                calls: r.get(4)?,
                calls_recent: r.get(5)?,
                tokens: Tokens::default(),
                result_chars: r.get(6)?,
                last_at: r.get::<_, Option<Ms>>(7)?.map(|m| m.0),
            };
            Ok(Provider::parse(&provider).map(|provider| Total { provider, ..total }))
        },
    )?;
    let spent = all(
        c,
        "SELECT provider, kind, name, sum(input_tokens), sum(output_tokens), sum(cache_write_tokens), sum(cache_read_tokens)
         FROM skillhub_tokens GROUP BY provider, kind, name",
        [],
        |r| {
            let provider: String = r.get(0)?;
            let total = Total {
                provider: Provider::Claude,
                kind: Kind::parse(&r.get::<_, String>(1)?),
                name: r.get(2)?,
                tool: String::new(),
                calls: 0,
                calls_recent: 0,
                tokens: Tokens {
                    input: r.get(3)?,
                    output: r.get(4)?,
                    cache_write: r.get(5)?,
                    cache_read: r.get(6)?,
                },
                result_chars: 0,
                last_at: None,
            };
            Ok(Provider::parse(&provider).map(|provider| Total { provider, ..total }))
        },
    )?;
    Ok(used.into_iter().chain(spent).flatten().collect())
}

pub(crate) fn shown_names(c: &Connection) -> AppResult<HashMap<(Provider, String), String>> {
    let rows = all(
        c,
        "SELECT provider, name, display FROM skillhub_names",
        [],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|(p, name, shown)| Some(((Provider::parse(&p)?, name), shown)))
        .collect())
}

/// 날짜별 호출 수와 쓴 토큰. 기록이 있는 날만 돌려준다.
pub(crate) fn days(
    c: &Connection,
    provider: Provider,
    kind: Kind,
    names: &[String],
    from: NaiveDate,
) -> AppResult<Vec<(NaiveDate, i64, i64)>> {
    let mut out: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();
    let used: Vec<Ms> = all(
        c,
        "SELECT at FROM skillhub_events
         WHERE provider = ?1 AND kind = ?2 AND at >= ?3 AND name IN (SELECT value FROM json_each(?4))",
        params![provider.id(), kind.id(), Ms(day_range(from).0), Json(names)],
        |r| r.get(0),
    )?;
    for at in used {
        out.entry(kst_date(at.0)).or_default().0 += 1;
    }
    let spent: Vec<(NaiveDate, i64)> = all(
        c,
        "SELECT day, sum(input_tokens + output_tokens + cache_write_tokens) FROM skillhub_tokens
         WHERE provider = ?1 AND kind = ?2 AND day >= ?3 AND name IN (SELECT value FROM json_each(?4))
         GROUP BY day",
        params![provider.id(), kind.id(), from, Json(names)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    for (day, tokens) in spent {
        out.entry(day).or_default().1 += tokens;
    }
    Ok(out.into_iter().map(|(d, (n, t))| (d, n, t)).collect())
}

pub(crate) fn first_at(c: &Connection) -> AppResult<Option<DateTime<Utc>>> {
    let at: Option<Ms> = scalar(c, "SELECT min(at) FROM skillhub_events", [])?;
    Ok(at.map(|m| m.0))
}

/// 사용 기록을 거르는 값. `names` 는 `에이전트:종류:이름` 들이다.
#[derive(Debug, Clone, Default)]
pub(crate) struct Filter {
    pub agent: Option<String>,
    pub kind: Option<Kind>,
    pub q: Option<String>,
    pub names: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub agent: String,
    pub kind: Kind,
    pub name: String,
    pub tool: String,
    /// 기록에 나온 보이는 이름.
    pub display: Option<String>,
}

impl Row {
    pub(crate) fn name_key(agent: &str, kind: Kind, name: &str) -> String {
        format!("{agent}:{}:{name}", kind.id())
    }
}

/// `[from, to)` 의 사용을 새것부터.
pub(crate) fn rows(
    c: &Connection,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    f: &Filter,
) -> AppResult<Vec<Row>> {
    let q = f.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
    all(
        c,
        "SELECT e.id, e.at, e.provider, e.kind, e.name, e.tool, n.display
         FROM skillhub_events e
         LEFT JOIN skillhub_names n ON n.provider = e.provider AND n.name = e.name AND e.kind = 'mcp'
         WHERE e.at >= ?1 AND e.at < ?2
           AND (?3 IS NULL OR e.provider = ?3)
           AND (?4 IS NULL OR e.kind = ?4)
           AND (?5 IS NULL OR instr(lower(e.name || ' ' || e.tool || ' ' || coalesce(n.display, '')), ?5) > 0)
           AND (?6 IS NULL OR e.provider || ':' || e.kind || ':' || e.name IN (SELECT value FROM json_each(?6)))
         ORDER BY e.at DESC, e.id DESC",
        params![
            Ms(from),
            Ms(to),
            f.agent,
            f.kind.map(Kind::id),
            q.map(str::to_lowercase),
            f.names.as_ref().map(Json)
        ],
        |r| {
            Ok(Row {
                id: r.get(0)?,
                at: r.get::<_, Ms>(1)?.0,
                agent: r.get(2)?,
                kind: Kind::parse(&r.get::<_, String>(3)?),
                name: r.get(4)?,
                tool: r.get(5)?,
                display: r.get(6)?,
            })
        },
    )
}
