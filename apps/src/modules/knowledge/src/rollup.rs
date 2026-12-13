//! 시간 해상도 압축 (Temporal Roll-up).
//!
//! episodic 생성 문서(머리말 `type` 있음)를 나이에 따라 기간 요약으로 묶는다.
//! 31~90일 → 주간 `episodic/rollup/week/YYYY-Www.md`, 91~365일 → 월간 `month/YYYY-MM.md`,
//! 1년+ → 분기 `quarter/YYYY-Qn.md`. 원본은 지우지 않고 머리말에 `index_tier`(warm|cold) 와
//! `rolled_up_into` 를 단다 — kg sync 가 이 값을 색인 계층으로 쓴다.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::hash::urn_id;
use tting_os_vault::fm;

use crate::memory::Judge;

pub const SKILL: &str = "knowledge/knowledge-rollup";
const HOT_DAYS: i64 = 30;
const WEEK_DAYS: i64 = 90;
const MONTH_DAYS: i64 = 365;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Week,
    Month,
    Quarter,
}

impl Period {
    pub fn name(self) -> &'static str {
        match self {
            Period::Week => "week",
            Period::Month => "month",
            Period::Quarter => "quarter",
        }
    }
}

/// 나이 → 기간 (30일 이하는 그대로).
fn period_for(age_days: i64) -> Option<Period> {
    if age_days <= HOT_DAYS {
        None
    } else if age_days <= WEEK_DAYS {
        Some(Period::Week)
    } else if age_days <= MONTH_DAYS {
        Some(Period::Month)
    } else {
        Some(Period::Quarter)
    }
}

/// (기간 키, 시작일, 끝일).
pub fn bucket(p: Period, d: NaiveDate) -> (String, NaiveDate, NaiveDate) {
    match p {
        Period::Week => {
            let w = d.iso_week();
            let from = d - Duration::days(d.weekday().num_days_from_monday() as i64);
            (
                format!("{}-W{:02}", w.year(), w.week()),
                from,
                from + Duration::days(6),
            )
        }
        Period::Month => {
            let from = NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap();
            let next = if d.month() == 12 {
                NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
            }
            .unwrap();
            (
                format!("{}-{:02}", d.year(), d.month()),
                from,
                next - Duration::days(1),
            )
        }
        Period::Quarter => {
            let q = (d.month() - 1) / 3 + 1;
            let from = NaiveDate::from_ymd_opt(d.year(), (q - 1) * 3 + 1, 1).unwrap();
            let next = if q == 4 {
                NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(d.year(), q * 3 + 1, 1)
            }
            .unwrap();
            (format!("{}-Q{q}", d.year()), from, next - Duration::days(1))
        }
    }
}

/// 원본이 내려갈 계층: 주간 묶음은 warm, 그 뒤는 cold.
fn original_tier(p: Period) -> &'static str {
    match p {
        Period::Week => "warm",
        _ => "cold",
    }
}

/// 요약 문서 계층: 주간 요약은 hot, 월·분기 요약은 warm.
fn summary_tier(p: Period) -> &'static str {
    match p {
        Period::Week => "hot",
        _ => "warm",
    }
}

#[derive(Debug, Clone)]
struct Ep {
    rel: String,
    typ: String,
    title: String,
    description: Option<String>,
    at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RollupReport {
    pub scanned: usize,
    pub summaries: usize,
    pub written: usize,
    pub marked: usize,
    pub llm_calls: usize,
    pub by_period: BTreeMap<String, usize>,
}

fn scan(vdir: &Path) -> Vec<Ep> {
    let mut out = Vec::new();
    for rel in tting_os_vault::okf::bundle_md_files(vdir, "episodic") {
        if rel.starts_with("episodic/rollup/") || !tting_os_vault::okf::is_concept(&rel) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(vdir.join(&rel)) else {
            continue;
        };
        if !tting_os_vault::export::episodic_typed(&text) {
            continue;
        }
        let (f, _) = fm::split(&text);
        let Some(m) = f.map() else { continue };
        let at = fm::get_path_str(m, &["time", "phenomenon_at"])
            .or_else(|| fm::get_path_str(m, &["time", "result_at"]))
            .and_then(|s| tting_os_vault::okf::parse_time(&s));
        let Some(at) = at else { continue };
        out.push(Ep {
            typ: fm::get_str(m, "type").unwrap_or_else(|| "episode".into()),
            title: fm::get_str(m, "title").unwrap_or_else(|| rel.clone()),
            description: fm::get_str(m, "description"),
            at,
            rel,
        });
    }
    out
}

fn kst_date(t: DateTime<Utc>) -> NaiveDate {
    (t + Duration::hours(9)).date_naive()
}

/// vault 하나 롤업. `judge` 가 있으면 요약 문장을 모델로 (실패하면 결정적 요약).
pub async fn run_vault(
    vault_root: &Path,
    vault: &str,
    judge: Option<(&dyn Judge, &str)>,
    now: DateTime<Utc>,
) -> AppResult<RollupReport> {
    let vdir = vault_root.join(vault);
    let eps = scan(&vdir);
    let mut rep = RollupReport {
        scanned: eps.len(),
        ..Default::default()
    };
    let today = kst_date(now);
    let mut groups: BTreeMap<(Period, String), (NaiveDate, NaiveDate, Vec<Ep>)> = BTreeMap::new();
    for e in eps {
        let d = kst_date(e.at);
        let Some(p) = period_for((today - d).num_days()) else {
            continue;
        };
        let (k, from, to) = bucket(p, d);
        groups
            .entry((p, k))
            .or_insert((from, to, Vec::new()))
            .2
            .push(e);
    }
    for ((p, key), (from, to, mut members)) in groups {
        members.sort_by(|a, b| a.at.cmp(&b.at).then(a.rel.cmp(&b.rel)));
        let rel = format!("episodic/rollup/{}/{key}.md", p.name());
        *rep.by_period.entry(p.name().into()).or_default() += 1;
        rep.summaries += 1;
        let last = members.iter().map(|m| m.at).max().unwrap_or(now);
        let mut by_type: BTreeMap<&str, usize> = BTreeMap::new();
        for m in &members {
            *by_type.entry(m.typ.as_str()).or_default() += 1;
        }
        let counts = by_type
            .iter()
            .map(|(t, n)| format!("{t} {n}"))
            .collect::<Vec<_>>()
            .join(" · ");
        let mut summary = format!("{key} 기록 {}건 ({counts})", members.len());
        // 모델 요약은 내용이 바뀐 묶음만
        let existing = std::fs::read_to_string(vdir.join(&rel)).ok();
        let member_list: Vec<String> = members.iter().map(|m| m.rel.clone()).collect();
        let same_members = existing.as_deref().is_some_and(|t| {
            fm::split(t)
                .0
                .map()
                .and_then(|m| fm::get(m, "rollup").cloned())
                .and_then(|r| {
                    fm::get(r.as_mapping()?, "members")
                        .and_then(|x| x.as_sequence())
                        .map(|s| {
                            s.iter().filter_map(fm::scalar_str).collect::<Vec<_>>() == member_list
                        })
                })
                == Some(true)
        });
        if same_members && let Some(t) = &existing {
            // 같은 구성이면 기존 요약 문장 유지
            if let Some(d) = fm::split(t)
                .0
                .map()
                .and_then(|m| fm::get_str(m, "description"))
            {
                summary = d;
            }
        } else if let Some((j, sys)) = judge {
            let input = json!({"period": key, "from": from.to_string(), "to": to.to_string(),
                "items": members.iter().take(60).map(|m| json!({"type": m.typ, "title": m.title, "description": m.description})).collect::<Vec<_>>()});
            let schema = json!({"type": "object", "properties": {"summary": {"type": "string"}}, "required": ["summary"]});
            rep.llm_calls += 1;
            match j
                .judge(sys, &tting_os_scrub::scrub(&input.to_string()), &schema)
                .await
            {
                Ok(v) => {
                    if let Some(s) = v
                        .get("summary")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                    {
                        summary = s
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .chars()
                            .take(300)
                            .collect();
                    }
                }
                Err(e) => tracing::debug!(error = %e, "롤업 요약 모델 실패 → 결정적 요약"),
            }
        }
        let front = json!({
            "type": "episode",
            "id": format!("rollup-{}-{key}", p.name()),
            "urn_id": urn_id("episode", &format!("rollup:{vault}:{}:{key}", p.name())),
            "title": format!("{key} 일화 요약"),
            "description": summary,
            "status": "stable",
            "index_tier": summary_tier(p),
            "time": {"phenomenon_at": format!("{from}T00:00:00+09:00"), "result_at": tting_os_vault::kst_iso(last)},
            "rollup": {"period": p.name(), "from": from.to_string(), "to": to.to_string(), "count": members.len(), "members": member_list},
            "generated": {"by": tting_os_vault::generated_by(), "at": tting_os_vault::kst_iso(last)},
        });
        let mut body = format!("# {key} 일화 요약\n\n{summary}\n");
        let mut cur = "";
        for m in &members {
            if m.typ != cur {
                body.push_str(&format!("\n## {}\n\n", m.typ));
                cur = &m.typ;
            }
            let link = relative(&rel, &m.rel);
            body.push_str(&format!(
                "- {} [{}]({link})\n",
                kst_date(m.at),
                m.title.replace(['[', ']'], "")
            ));
        }
        let (_, changed) = tting_os_vault::write::upsert_doc(
            vault_root,
            vault,
            &rel,
            &fm::from_json(&front),
            &body,
        )?;
        if changed {
            rep.written += 1;
        }
        // 원본 표시 (warm|cold + 어디로 묶였는지)
        let tier = original_tier(p);
        for m in &members {
            if mark(&vdir, &m.rel, tier, &rel)? {
                rep.marked += 1;
            }
        }
    }
    Ok(rep)
}

/// `from` 문서에서 본 `to` 의 상대 경로 (둘 다 vault 기준).
fn relative(from: &str, to: &str) -> String {
    let fd: Vec<&str> = tting_os_vault::okf::parent_dir(from)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let tp: Vec<&str> = to.split('/').collect();
    let common = fd.iter().zip(tp.iter()).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_string(); fd.len() - common];
    parts.extend(tp[common..].iter().map(|s| s.to_string()));
    let s = parts.join("/");
    if s.starts_with("..") {
        s
    } else {
        format!("./{s}")
    }
}

fn mark(vdir: &Path, rel: &str, tier: &str, into: &str) -> AppResult<bool> {
    let p = vdir.join(rel);
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Ok(false);
    };
    let (f, body) = fm::split(&text);
    let Some(mut m) = f.map().cloned() else {
        return Ok(false);
    };
    let ys = |s: &str| serde_yaml::Value::String(s.into());
    if fm::get_str(&m, "index_tier").as_deref() == Some(tier)
        && fm::get_str(&m, "rolled_up_into").as_deref() == Some(into)
    {
        return Ok(false);
    }
    m.insert(ys("index_tier"), ys(tier));
    m.insert(ys("rolled_up_into"), ys(into));
    std::fs::write(&p, fm::render(&m, body)).map_err(tting_os_base::AppError::internal)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_and_buckets() {
        assert_eq!(period_for(10), None);
        assert_eq!(period_for(45), Some(Period::Week));
        assert_eq!(period_for(200), Some(Period::Month));
        assert_eq!(period_for(400), Some(Period::Quarter));
        let d = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap();
        assert_eq!(bucket(Period::Week, d).0, "2026-W41");
        assert_eq!(
            bucket(Period::Week, d).1,
            NaiveDate::from_ymd_opt(2026, 10, 5).unwrap()
        );
        assert_eq!(
            bucket(Period::Month, d).2,
            NaiveDate::from_ymd_opt(2026, 10, 31).unwrap()
        );
        assert_eq!(bucket(Period::Quarter, d).0, "2026-Q4");
        assert_eq!(
            bucket(
                Period::Quarter,
                NaiveDate::from_ymd_opt(2025, 2, 1).unwrap()
            )
            .2,
            NaiveDate::from_ymd_opt(2025, 3, 31).unwrap()
        );
        assert_eq!(
            relative("episodic/rollup/week/a.md", "episodic/task/alex/x.md"),
            "../../task/alex/x.md"
        );
        assert_eq!(relative("episodic/a.md", "episodic/b/c.md"), "./b/c.md");
    }
}
