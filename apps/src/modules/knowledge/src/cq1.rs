//! CQ-1 `check_duplicate_work` — LLMEA 3채널 깔때기 + OntoEA CCM.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip;
use tting_task_manager_db::rusqlite::Row;
use tting_task_manager_db::{Json, Ms, Store, db_err};
use tting_task_manager_index::Indexes;
use tting_task_manager_search::trgm::{similarity as trigram_similarity, word_similarity};

use crate::embed::cosine;
use crate::ontology::TBox;

const CHANNEL_TOP: usize = 5;
const CHANNEL_MIN: f64 = 0.2;
const MATCH_MIN: f64 = 0.42;
const SUBTASK_MIN: f64 = 0.42;
const AMBIGUOUS_MIN: f64 = 0.55;
const DUPLICATE_MIN: f64 = 0.82;
const PENALTY_OTHER_REPO: f64 = 0.28;
const PENALTY_OLD_DONE: f64 = 0.20;
const OLD_DONE_DAYS: i64 = 180;
pub const EMBED_TOP: usize = 24;

static ISSUE_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[A-Z][A-Z0-9]+-\d+\b").unwrap());

pub fn issue_keys(text: &str) -> Vec<String> {
    let mut v: Vec<String> = ISSUE_KEY
        .find_iter(text)
        .map(|m| m.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkDraft {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub person: Option<String>,
    #[serde(default)]
    pub origin_urls: Vec<String>,
}

impl WorkDraft {
    pub fn keys(&self) -> Vec<String> {
        issue_keys(&format!(
            "{} {} {}",
            self.title,
            self.description.as_deref().unwrap_or(""),
            self.origin_urls.join(" ")
        ))
    }
    pub fn text(&self) -> String {
        format!(
            "[work_item] {} | {}",
            self.title,
            clip(self.description.as_deref().unwrap_or(""), 240)
        )
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WorkCand {
    pub id: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub done: bool,
    pub done_at: Option<DateTime<Utc>>,
    pub repo: Option<String>,
    pub topic: Option<String>,
    pub person: Option<String>,
    pub urls: Vec<String>,
    /// TBox 타입 (할 일은 work_item)
    pub typ: String,
    pub source: String,
}

impl WorkCand {
    pub fn text(&self) -> String {
        format!("[{}] {} | {}", self.typ, self.title, clip(&self.body, 240))
    }
}

fn norm_url(u: &str) -> String {
    u.trim().trim_end_matches('/').to_lowercase()
}

/// 채널 1: URL 일치 = 1.0 · 이슈키 = max(0.92, trgm) · 그 외 trgm. (점수, 정확일치, 근거)
pub fn lexical(d: &WorkDraft, c: &WorkCand) -> (f64, bool, String) {
    let du: BTreeSet<String> = d.origin_urls.iter().map(|u| norm_url(u)).collect();
    if c.urls.iter().any(|u| du.contains(&norm_url(u))) {
        return (1.0, true, "같은 출처 URL".into());
    }
    let trgm = trigram_similarity(&d.title, &c.title).max(
        trigram_similarity(
            &format!("{} {}", d.title, d.description.as_deref().unwrap_or("")),
            &format!("{} {}", c.title, c.body),
        ) * 0.9,
    );
    let ck = issue_keys(&format!("{} {} {}", c.title, c.body, c.urls.join(" ")));
    if let Some(k) = d.keys().iter().find(|k| ck.contains(k)) {
        return (trgm.max(0.92), true, format!("같은 이슈 키 {k}"));
    }
    (trgm, false, format!("제목 유사도 {trgm:.2}"))
}

/// 채널 3: {repo, topic, person} 겹침 비율 (초안에 있는 차원 기준).
fn structural(d: &WorkDraft, c: &WorkCand) -> f64 {
    let dims = [
        (&d.repo, &c.repo),
        (&d.topic, &c.topic),
        (&d.person, &c.person),
    ];
    let asked: Vec<_> = dims
        .iter()
        .filter(|(a, _)| a.as_deref().is_some_and(|s| !s.is_empty()))
        .collect();
    if asked.is_empty() {
        return 0.0;
    }
    let hit = asked
        .iter()
        .filter(|(a, b)| a.as_deref().map(str::to_lowercase) == b.as_deref().map(str::to_lowercase))
        .count();
    hit as f64 / asked.len() as f64
}

/// CCM: 일(episode) 이 아니거나 상호배타 타입이면 None(제외). 아니면 감점 합.
pub fn ccm_penalty(
    d: &WorkDraft,
    c: &WorkCand,
    exact: bool,
    now: DateTime<Utc>,
    tbox: &TBox,
) -> Option<f64> {
    if !tbox.is_episode(&c.typ) || tbox.is_disjoint("work_item", &c.typ) {
        return None;
    }
    let mut p = 0.0;
    if let (Some(a), Some(b)) = (
        d.repo.as_deref().filter(|s| !s.is_empty()),
        c.repo.as_deref().filter(|s| !s.is_empty()),
    ) && !a.eq_ignore_ascii_case(b)
        && !exact
    {
        p += PENALTY_OTHER_REPO;
    }
    if c.done
        && c.done_at
            .is_some_and(|t| now - t > Duration::days(OLD_DONE_DAYS))
    {
        p += PENALTY_OLD_DONE;
    }
    Some(p)
}

/// 결합 점수 (감점 전).
fn combine(lex: f64, sem: Option<f64>, st: f64, exact: bool) -> f64 {
    match (exact, sem) {
        (true, s) => lex.max(s.unwrap_or(0.0)),
        (false, Some(s)) => 0.42 * lex + 0.43 * s + 0.15 * st,
        (false, None) => 0.78 * lex + 0.22 * st,
    }
}

fn final_score(raw: f64, penalty: f64) -> f64 {
    (raw - penalty).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Duplicate,
    FollowUp,
    Ambiguous,
    Subtask,
    New,
}

/// (판정, needsLlmJudge)
pub fn verdict(best: Option<(f64, bool)>) -> (Verdict, bool) {
    match best {
        Some((s, done)) if s >= DUPLICATE_MIN => (
            if done {
                Verdict::FollowUp
            } else {
                Verdict::Duplicate
            },
            false,
        ),
        Some((s, done)) if s >= AMBIGUOUS_MIN => (
            if done {
                Verdict::FollowUp
            } else {
                Verdict::Ambiguous
            },
            true,
        ),
        Some((s, false)) if s >= SUBTASK_MIN => (Verdict::Subtask, false),
        _ => (Verdict::New, false),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub id: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub status: String,
    pub score: f64,
    pub channels: BTreeMap<&'static str, f64>,
    #[serde(rename = "ccmPenalty")]
    pub ccm_penalty: f64,
    pub reason: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DupResult {
    pub verdict: Verdict,
    #[serde(rename = "needsLlmJudge")]
    pub needs_llm_judge: bool,
    pub matches: Vec<Match>,
    pub semantic: bool,
}

/// 순수 판정: 후보 + (선택) 벡터.
pub fn rank(
    d: &WorkDraft,
    cands: &[WorkCand],
    vecs: Option<(&[f32], &BTreeMap<String, Vec<f32>>)>,
    now: DateTime<Utc>,
    tbox: &TBox,
) -> DupResult {
    struct Ch {
        lex: f64,
        exact: bool,
        reason: String,
        sem: Option<f64>,
        st: f64,
    }
    let chs: Vec<Ch> = cands
        .iter()
        .map(|c| {
            let (lex, exact, reason) = lexical(d, c);
            let sem = vecs.and_then(|(dv, m)| m.get(&c.id).map(|v| cosine(dv, v).max(0.0)));
            Ch {
                lex,
                exact,
                reason,
                sem,
                st: structural(d, c),
            }
        })
        .collect();
    // 채널별 Top-5 & > 0.2 → 합집합
    let mut pool: BTreeSet<usize> = BTreeSet::new();
    let top = |f: &dyn Fn(&Ch) -> Option<f64>| -> Vec<usize> {
        let mut v: Vec<(usize, f64)> = chs
            .iter()
            .enumerate()
            .filter_map(|(i, c)| f(c).filter(|s| *s > CHANNEL_MIN).map(|s| (i, s)))
            .collect();
        v.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        });
        v.into_iter().take(CHANNEL_TOP).map(|x| x.0).collect()
    };
    pool.extend(top(&|c| Some(c.lex)));
    pool.extend(top(&|c| c.sem));
    pool.extend(top(&|c| Some(c.st)));
    let mut matches = Vec::new();
    for i in pool {
        let (c, ch) = (&cands[i], &chs[i]);
        let Some(pen) = ccm_penalty(d, c, ch.exact, now, tbox) else {
            continue;
        };
        let raw = combine(ch.lex, ch.sem, ch.st, ch.exact);
        let score = final_score(raw, pen);
        if score < MATCH_MIN {
            continue;
        }
        let mut channels = BTreeMap::new();
        channels.insert("lexical", round(ch.lex));
        if let Some(s) = ch.sem {
            channels.insert("semantic", round(s));
        }
        channels.insert("structural", round(ch.st));
        let mut reason = ch.reason.clone();
        if pen > 0.0 {
            reason.push_str(&format!(" · 감점 {pen:.2}"));
        }
        matches.push((
            c.done,
            Match {
                id: c.id.clone(),
                reference: c.reference.clone(),
                title: c.title.clone(),
                status: c.status.clone(),
                score: round(score),
                channels,
                ccm_penalty: round(pen),
                reason,
                source: c.source.clone(),
            },
        ));
    }
    matches.sort_by(|a, b| {
        b.1.score
            .partial_cmp(&a.1.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.id.cmp(&b.1.id))
    });
    let best = matches.first().map(|(done, m)| (m.score, *done));
    let (v, needs) = verdict(best);
    DupResult {
        verdict: v,
        needs_llm_judge: needs,
        matches: matches.into_iter().map(|x| x.1).take(10).collect(),
        semantic: vecs.is_some(),
    }
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// 할 일 · kg 후보 수 상한 (제목 유사도 순).
const CANDIDATES_MAX: usize = 80;
const TITLE_SIMILAR: f64 = 0.1;
const WORD_SIMILAR: f64 = 0.3;

fn title_close(d: &WorkDraft, title: &str) -> bool {
    trigram_similarity(title, &d.title) > TITLE_SIMILAR
        || word_similarity(&d.title, title) > WORD_SIMILAR
}

fn keys_in(keys: &[String], text: &str) -> bool {
    let up = text.to_uppercase();
    keys.iter().any(|k| up.contains(k.as_str()))
}

fn top_by_title<T>(mut v: Vec<(f64, T)>) -> Vec<T> {
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().take(CANDIDATES_MAX).map(|x| x.1).collect()
}

struct ItemRow {
    id: String,
    title: Option<String>,
    body: Option<String>,
    status: Option<String>,
    url: Option<String>,
    meta: Value,
    done_at: Option<DateTime<Utc>>,
}

fn item_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<ItemRow> {
    Ok(ItemRow {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        status: r.get(3)?,
        url: r.get(4)?,
        meta: r.get::<_, Json<Value>>(5)?.0,
        done_at: r.get::<_, Option<Ms>>(6)?.map(|m| m.0),
    })
}

async fn task_rows(app: &Store) -> AppResult<Vec<ItemRow>> {
    app.read(|c| {
        let mut st = c
            .prepare_cached(
                "SELECT id, title, body, status, url, meta, done_at FROM items WHERE kind = 'task' AND invalid_at IS NULL",
            )
            .map_err(db_err)?;
        let rows = st.query_map([], item_row).map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    })
    .await
}

/// app 할 일 후보 (표가 없으면 빈 목록).
pub async fn task_candidates(app: &Store, d: &WorkDraft) -> Vec<WorkCand> {
    let rows = task_rows(app).await.unwrap_or_else(|e| {
        tracing::debug!(error = %e, "cq-1 task candidates skipped");
        Vec::new()
    });
    let keys = d.keys();
    let urls: BTreeSet<String> = d.origin_urls.iter().map(|u| norm_url(u)).collect();
    let picked: Vec<(f64, ItemRow)> = rows
        .into_iter()
        .filter(|r| {
            let title = r.title.as_deref().unwrap_or_default();
            let ms = |k: &str| r.meta.get(k).and_then(Value::as_str);
            title_close(d, title)
                || r.url
                    .as_deref()
                    .is_some_and(|u| urls.contains(&norm_url(u)))
                || keys_in(
                    &keys,
                    &format!(
                        "{title} {} {}",
                        r.body.as_deref().unwrap_or_default(),
                        r.url.as_deref().unwrap_or_default()
                    ),
                )
                || d.repo.as_deref().is_some_and(|x| ms("repo") == Some(x))
                || d.topic.as_deref().is_some_and(|x| ms("topic") == Some(x))
        })
        .map(|r| {
            (
                trigram_similarity(r.title.as_deref().unwrap_or_default(), &d.title),
                r,
            )
        })
        .collect();
    top_by_title(picked)
        .into_iter()
        .map(|r| {
            let status = r.status.unwrap_or_default();
            let ms = |k: &str| r.meta.get(k).and_then(Value::as_str).map(str::to_string);
            let mut urls: Vec<String> = r.url.into_iter().collect();
            if let Some(a) = r.meta.get("origin_urls").and_then(Value::as_array) {
                urls.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string)));
            }
            WorkCand {
                reference: format!("#{}", r.id),
                id: r.id,
                title: r.title.unwrap_or_default(),
                body: clip(r.body.as_deref().unwrap_or_default(), 400),
                done: status == "done",
                status,
                done_at: r.done_at,
                repo: ms("repo"),
                topic: ms("topic"),
                person: ms("person").or_else(|| ms("assignee")),
                urls,
                typ: "work_item".into(),
                source: "task".into(),
            }
        })
        .collect()
}

/// kg 의 일화·작업 노드 후보 (Linear · PR · Slack 요청이 vault 로 들어온 것).
pub fn kg_candidates(
    idx: &Indexes,
    d: &WorkDraft,
    vaults: Option<&[String]>,
) -> AppResult<Vec<WorkCand>> {
    let keys = d.keys();
    let draft_urls: BTreeSet<String> = d.origin_urls.iter().map(|u| norm_url(u)).collect();
    let mut sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in crate::nodes::edges(&idx.graph, &["source"])? {
        if let Some(u) = e.dst.strip_prefix("url:") {
            sources
                .entry(e.src.clone())
                .or_default()
                .push(u.to_string());
        }
    }
    let picked: Vec<(f64, crate::nodes::KgNode)> = crate::nodes::of_kind(&idx.graph, "concept")?
        .into_iter()
        .filter(|n| {
            matches!(n.typ.as_deref(), Some("episode" | "work_item" | "issue"))
                && n.in_vaults(vaults)
        })
        .filter(|n| {
            let title = n.title.as_deref().unwrap_or_default();
            let q = |k: &str| n.qualifiers.get(k).and_then(Value::as_str);
            title_close(d, title)
                || sources
                    .get(&n.key)
                    .is_some_and(|us| us.iter().any(|u| draft_urls.contains(&norm_url(u))))
                || keys_in(
                    &keys,
                    &format!("{title} {}", n.description.as_deref().unwrap_or_default()),
                )
                || d.repo.as_deref().is_some_and(|x| q("repo") == Some(x))
                || d.topic.as_deref().is_some_and(|x| q("scope") == Some(x))
        })
        .map(|n| {
            (
                trigram_similarity(n.title.as_deref().unwrap_or_default(), &d.title),
                n,
            )
        })
        .collect();
    Ok(top_by_title(picked)
        .into_iter()
        .map(|n| {
            let state = n
                .frontmatter
                .get("state")
                .and_then(Value::as_str)
                .map(str::to_string);
            let done = crate::index::is_done(n.status.as_deref(), state.as_deref());
            let q = |k: &str| {
                n.qualifiers
                    .get(k)
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            WorkCand {
                id: n.key.clone(),
                reference: n.key.clone(),
                title: n.title.clone().unwrap_or_default(),
                body: n.description.clone().unwrap_or_default(),
                // 작업 상태 (OKF status 가 아니라 진행 여부 — 판정 모델 · 배너가 읽는다)
                status: state.unwrap_or_else(|| if done { "done" } else { "open" }.into()),
                done,
                done_at: if done { n.ts() } else { None },
                repo: q("repo"),
                topic: q("scope"),
                person: n
                    .frontmatter
                    .get("person")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                urls: sources.remove(&n.key).unwrap_or_default(),
                typ: n.typ.clone().unwrap_or_else(|| "work_item".into()),
                source: "kg".into(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::repo_tbox;
    use proptest::prelude::*;

    #[test]
    fn trigram_matches_pg() {
        // 기준 값: similarity('word','words') = 0.5714286
        assert!((trigram_similarity("word", "words") - 4.0 / 7.0).abs() < 1e-6);
        assert_eq!(trigram_similarity("", "x"), 0.0);
        assert!((trigram_similarity("광고 캐시", "광고 캐시") - 1.0).abs() < 1e-9);
    }

    fn cand(id: &str, title: &str) -> WorkCand {
        WorkCand {
            id: id.into(),
            reference: format!("#{id}"),
            title: title.into(),
            status: "todo".into(),
            typ: "work_item".into(),
            source: "task".into(),
            ..Default::default()
        }
    }

    #[test]
    fn url_and_issue_key_exact() {
        let now = Utc::now();
        let tb = repo_tbox();
        let d = WorkDraft {
            title: "ADSDATA-830 캐시 TTL 조정".into(),
            origin_urls: vec!["https://linear.app/x/issue/ADSDATA-830/".into()],
            ..Default::default()
        };
        let mut a = cand("a", "완전히 다른 제목");
        a.urls = vec!["https://linear.app/x/issue/ADSDATA-830".into()];
        let b = cand("b", "ADSDATA-830 관련");
        let r = rank(&d, &[a, b], None, now, &tb);
        assert_eq!(r.verdict, Verdict::Duplicate);
        assert_eq!(r.matches[0].id, "a");
        assert_eq!(r.matches[0].score, 1.0);
        assert!(r.matches[1].score >= 0.92);
    }

    #[test]
    fn ccm_penalties() {
        let now: DateTime<Utc> = "2026-12-12T00:00:00Z".parse().unwrap();
        let tb = repo_tbox();
        let d = WorkDraft {
            title: "x".into(),
            repo: Some("a".into()),
            ..Default::default()
        };
        let mut c = cand("c", "x");
        c.repo = Some("b".into());
        c.done = true;
        c.done_at = Some(now - Duration::days(200));
        assert!((ccm_penalty(&d, &c, false, now, &tb).unwrap() - 0.48).abs() < 1e-9);
        assert!((ccm_penalty(&d, &c, true, now, &tb).unwrap() - 0.20).abs() < 1e-9);
        c.typ = "person".into();
        assert!(ccm_penalty(&d, &c, false, now, &tb).is_none());
    }

    #[test]
    fn verdict_table() {
        assert_eq!(verdict(Some((0.9, false))), (Verdict::Duplicate, false));
        assert_eq!(verdict(Some((0.9, true))), (Verdict::FollowUp, false));
        assert_eq!(verdict(Some((0.6, false))), (Verdict::Ambiguous, true));
        assert_eq!(verdict(Some((0.6, true))), (Verdict::FollowUp, true));
        assert_eq!(verdict(Some((0.5, false))), (Verdict::Subtask, false));
        assert_eq!(verdict(Some((0.5, true))), (Verdict::New, false));
        assert_eq!(verdict(Some((0.3, false))), (Verdict::New, false));
        assert_eq!(verdict(None), (Verdict::New, false));
    }

    proptest! {
        #[test]
        fn combine_formulas(lex in 0.0f64..1.0, sem in 0.0f64..1.0, st in 0.0f64..1.0, pen in 0.0f64..0.5) {
            prop_assert!((combine(lex, Some(sem), st, false) - (0.42*lex + 0.43*sem + 0.15*st)).abs() < 1e-12);
            prop_assert!((combine(lex, None, st, false) - (0.78*lex + 0.22*st)).abs() < 1e-12);
            prop_assert_eq!(combine(lex, Some(sem), st, true), lex.max(sem));
            let f = final_score(combine(lex, Some(sem), st, false), pen);
            prop_assert!((0.0..=1.0).contains(&f));
            prop_assert!(f <= combine(lex, Some(sem), st, false) + 1e-12);
        }

        #[test]
        fn verdict_thresholds(s in 0.0f64..1.0, done in proptest::bool::ANY) {
            let (v, needs) = verdict(Some((s, done)));
            if s >= DUPLICATE_MIN { prop_assert_eq!(v, if done { Verdict::FollowUp } else { Verdict::Duplicate }); prop_assert!(!needs); }
            else if s >= AMBIGUOUS_MIN { prop_assert!(needs); prop_assert_eq!(v, if done { Verdict::FollowUp } else { Verdict::Ambiguous }); }
            else if s >= SUBTASK_MIN { prop_assert_eq!(v, if done { Verdict::New } else { Verdict::Subtask }); }
            else { prop_assert_eq!(v, Verdict::New); }
        }

        #[test]
        fn matches_respect_min_and_order(titles in proptest::collection::vec("[a-c ]{1,12}", 0..20), q in "[a-c ]{1,12}") {
            let tb = repo_tbox();
            let cands: Vec<WorkCand> = titles.iter().enumerate().map(|(i, t)| cand(&format!("{i}"), t)).collect();
            let r = rank(&WorkDraft { title: q, ..Default::default() }, &cands, None, Utc::now(), &tb);
            for m in &r.matches { prop_assert!(m.score >= MATCH_MIN - 1e-9); }
            for w in r.matches.windows(2) { prop_assert!(w[0].score >= w[1].score); }
            if r.matches.is_empty() { prop_assert_eq!(r.verdict, Verdict::New); }
        }
    }
}
