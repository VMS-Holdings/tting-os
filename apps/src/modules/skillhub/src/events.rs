//! 「사용 기록」: 날짜 × 시간 표와 한 번 한 번의 목록.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::time::{kst_date, local};

use crate::usage::{Kind, Row};
use crate::view::{McpOut, SkillOut};

const HOURS: usize = 24;
pub(crate) const MAX_DAYS: i64 = 90;
pub(crate) const MAX_ROWS: usize = 1000;
pub(crate) const PAGE: usize = 100;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FilterArgs {
    pub agent: Option<String>,
    pub kind: Option<Kind>,
    pub q: Option<String>,
    /// 스킬 · 서버 줄의 key 들.
    pub keys: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayHours {
    pub day: NaiveDate,
    pub calls: i64,
    pub hours: [i64; HOURS],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentCalls {
    pub agent: String,
    pub calls: i64,
}

#[derive(Debug, Serialize)]
pub struct Grid {
    pub days: Vec<DayHours>,
    pub calls: i64,
    pub skills: i64,
    pub mcp: i64,
    pub agents: Vec<AgentCalls>,
    pub first_day: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
pub struct EventOut {
    pub id: i64,
    pub at: DateTime<Utc>,
    /// 표의 칸과 같은 시간대의 시각(`15:42`).
    pub time: String,
    pub agent: String,
    pub kind: Kind,
    pub name: String,
    pub tool: Option<String>,
    pub key: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventPage {
    pub items: Vec<EventOut>,
    pub more: bool,
}

/// `days` 는 오늘을 포함한 날 수. `rows` 는 `agent` 만 빼고 거른 것이어야 에이전트별 수가 맞는다.
pub(crate) fn grid(
    rows: &[Row],
    agent: Option<&str>,
    today: NaiveDate,
    days: i64,
    first: Option<DateTime<Utc>>,
) -> Grid {
    let mut out: Vec<DayHours> = (0..days)
        .map(|back| DayHours {
            day: today - Duration::days(back),
            calls: 0,
            hours: [0; HOURS],
        })
        .collect();
    let mut agents: BTreeMap<&str, i64> = BTreeMap::new();
    let (mut skills, mut mcp) = (0, 0);
    for r in rows {
        *agents.entry(&r.agent).or_default() += 1;
        if agent.is_some_and(|a| a != r.agent) {
            continue;
        }
        let back = (today - kst_date(r.at)).num_days();
        let Some(day) = usize::try_from(back).ok().and_then(|i| out.get_mut(i)) else {
            continue;
        };
        day.calls += 1;
        day.hours[local(r.at).hour() as usize] += 1;
        match r.kind {
            Kind::Skill => skills += 1,
            Kind::Mcp => mcp += 1,
        }
    }
    let mut agents: Vec<AgentCalls> = agents
        .into_iter()
        .map(|(agent, calls)| AgentCalls {
            agent: agent.to_string(),
            calls,
        })
        .collect();
    agents.sort_by_key(|a| std::cmp::Reverse(a.calls));
    Grid {
        days: out,
        calls: skills + mcp,
        skills,
        mcp,
        agents,
        first_day: first.map(kst_date),
    }
}

/// 이름 하나를 쓴 수. 많이 쓴 것부터.
#[derive(Debug, Serialize)]
pub struct NameCalls {
    pub kind: Kind,
    pub name: String,
    pub calls: i64,
    pub last_at: DateTime<Utc>,
    pub agents: Vec<String>,
}

/// `rows` 는 새것부터다.
pub(crate) fn names(rows: Vec<EventOut>, limit: usize) -> Vec<NameCalls> {
    let mut by: HashMap<(&'static str, String), NameCalls> = HashMap::new();
    for r in rows {
        let hit = by
            .entry((r.kind.id(), r.name.clone()))
            .or_insert_with(|| NameCalls {
                kind: r.kind,
                name: r.name,
                calls: 0,
                last_at: r.at,
                agents: Vec::new(),
            });
        hit.calls += 1;
        if !hit.agents.contains(&r.agent) {
            hit.agents.push(r.agent);
        }
    }
    let mut out: Vec<NameCalls> = by.into_values().collect();
    out.sort_by(|a, b| (b.calls, &a.name).cmp(&(a.calls, &b.name)));
    out.truncate(limit);
    out
}

/// 기록 속 이름이 화면의 어느 줄인지. 키는 [`Row::name_key`].
pub(crate) struct Index(HashMap<String, (String, Option<String>)>);

impl Index {
    pub(crate) fn new(skills: &[SkillOut], mcp: &[McpOut]) -> Self {
        let skills = skills.iter().flat_map(|s| {
            s.usage_names.iter().map(|n| {
                let name = Row::name_key(s.provider.id(), Kind::Skill, n);
                (name, (s.key.clone(), None))
            })
        });
        let mcp = mcp.iter().map(|m| {
            let name = Row::name_key(m.provider.id(), Kind::Mcp, &m.name);
            (name, (m.key.clone(), m.display.clone()))
        });
        Self(skills.chain(mcp).collect())
    }

    pub(crate) fn names_of(&self, keys: &[String]) -> Vec<String> {
        self.0
            .iter()
            .filter(|(_, (key, _))| keys.contains(key))
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(crate) fn event(&self, r: Row) -> EventOut {
        let row = self.0.get(&Row::name_key(&r.agent, r.kind, &r.name));
        let shown = row.and_then(|(_, display)| display.clone()).or(r.display);
        EventOut {
            id: r.id,
            at: r.at,
            time: local(r.at).format("%H:%M").to_string(),
            agent: r.agent,
            kind: r.kind,
            name: shown.unwrap_or(r.name),
            tool: Some(r.tool).filter(|t| !t.is_empty()),
            key: row.map(|(key, _)| key.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: &str, agent: &str, kind: Kind) -> Row {
        Row {
            id: 1,
            at: crate::usage::parse_time(at).unwrap(),
            agent: agent.into(),
            kind,
            name: "x".into(),
            tool: String::new(),
            display: None,
        }
    }

    #[test]
    fn cells_follow_the_app_time_zone() {
        let rows = [
            row("2026-12-16T15:00:00Z", "claude", Kind::Mcp),
            row("2026-12-16T14:59:59Z", "claude", Kind::Skill),
            row("2026-12-17T06:10:00Z", "goose", Kind::Mcp),
            row("2026-12-01T00:00:00Z", "claude", Kind::Mcp),
        ];
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let g = grid(&rows, None, today, 7, Some(rows[3].at));
        assert_eq!(g.days.len(), 7);
        assert_eq!(g.days[0].day, today, "newest first");
        assert_eq!(
            (g.days[0].calls, g.days[0].hours[0], g.days[0].hours[15]),
            (2, 1, 1)
        );
        assert_eq!((g.days[1].calls, g.days[1].hours[23]), (1, 1));
        assert_eq!(
            (g.calls, g.skills, g.mcp),
            (3, 1, 2),
            "rows before the range are not counted"
        );
        assert_eq!(g.first_day, NaiveDate::from_ymd_opt(2026, 12, 1));

        let g = grid(&rows[..3], Some("goose"), today, 7, None);
        assert_eq!((g.calls, g.days[0].calls, g.days[1].calls), (1, 1, 0));
        let agents: Vec<(&str, i64)> = g
            .agents
            .iter()
            .map(|a| (a.agent.as_str(), a.calls))
            .collect();
        assert_eq!(
            agents,
            [("claude", 2), ("goose", 1)],
            "the agent filter does not hide the other agents"
        );
    }
}
