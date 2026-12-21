//! 테스트 하나: 목표 · 모델 · 후보 · 문제와, 지금 글에 맞는 점수.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;

use crate::store::{Run, Saved};
use crate::subject::{Subject, TEST};

/// 후보 × 모델 × 문제마다 되풀이하는 횟수.
pub(crate) const TURNS: u32 = 4;
const TARGET: i64 = 90;
const SCORE_MAX: i64 = 100;
/// 저장하지 않은, 지금 쓰는 프롬프트.
const CURRENT_ID: &str = "now";
/// 처음 여는 테스트에 넣어 두는 문제 수. 영역 · 기본 역할에만 있다 (`lab.case.<이름>_<n>.*`).
const SAMPLE_CASES: usize = 3;

const CANDIDATES_MAX: usize = 10;
const MODELS_MAX: usize = 6;
const CASES_MAX: usize = 20;
const NAME_CHARS: usize = 80;
const PROMPT_CHARS: usize = 60_000;
const CASE_CHARS: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Case {
    pub id: String,
    pub title: String,
    pub input: String,
    pub expect: String,
}

/// 답 하나를 받을 자리.
#[derive(Debug, Clone)]
pub(crate) struct Shot {
    pub candidate: Candidate,
    pub model: String,
    pub case: Case,
    pub turn: u32,
    pub mark: String,
}

/// 점수를 정하는 글 가운데 후보와 문제가 아닌 것. 바뀌면 옛 점수와 견줄 수 없다.
struct Fixed(Value);

impl Fixed {
    fn read(ctx: &Ctx, subject: &Subject) -> AppResult<Self> {
        let cfg = ctx.config();
        let skills = ctx.skills.get();
        Ok(Self(json!([
            subject.around(ctx)?,
            skills.require_section(TEST, "judge")?,
            cfg.models.judge,
            subject.effort(&cfg),
        ])))
    }

    fn mark(&self, candidate: &Candidate, case: &Case) -> String {
        sha256_hex(json!([self.0, candidate.text.trim(), case.input, case.expect]).to_string())
    }
}

pub(crate) struct Bench {
    subject: Subject,
    judge: String,
    effort: String,
    in_use: String,
    target: i64,
    pub models: Vec<String>,
    candidates: Vec<Candidate>,
    /// 지금 쓰는 글과 같은 후보
    current: String,
    pub cases: Vec<Case>,
    shots: Vec<Shot>,
    runs: BTreeMap<(String, String, u32), Run>,
}

/// 후보 하나와 모델 하나의 점수.
struct Cell<'a> {
    candidate: &'a Candidate,
    model: &'a str,
    runs: Vec<(&'a Shot, &'a Run)>,
    /// 모든 문제를 네 번씩 채점했을 때의 평균
    score: Option<f64>,
}

impl Cell<'_> {
    /// 한 번에 문제를 모두 푼 점수들의 가장 큰 차이. 작을수록 고르다.
    fn spread(&self) -> f64 {
        let turns: Vec<f64> = (0..TURNS)
            .filter_map(|t| {
                mean(
                    self.runs
                        .iter()
                        .filter(|(s, _)| s.turn == t)
                        .map(|(_, r)| r.score),
                )
            })
            .collect();
        turns.iter().copied().fold(f64::MIN, f64::max)
            - turns.iter().copied().fold(f64::MAX, f64::min)
    }
}

/// 하나라도 점수가 없거나 비었으면 없다.
fn mean(scores: impl Iterator<Item = Option<i64>>) -> Option<f64> {
    let all: Vec<i64> = scores.collect::<Option<_>>()?;
    (!all.is_empty()).then(|| all.iter().sum::<i64>() as f64 / all.len() as f64)
}

fn sample_cases(ctx: &Ctx, subject: &Subject) -> Vec<Case> {
    let text = |key: String| {
        let t = ctx.t(&key, &Default::default());
        (t != key).then_some(t)
    };
    (1..=SAMPLE_CASES)
        .filter_map(|n| {
            let key = |part: &str| format!("lab.case.{}_{n}.{part}", subject.name());
            Some(Case {
                id: format!("sample-{n}"),
                title: text(key("title"))?,
                input: text(key("input"))?,
                expect: text(key("expect"))?,
            })
        })
        .collect()
}

impl Bench {
    pub fn build(ctx: &Ctx, subject: Subject, saved: Saved, rows: Vec<Run>) -> AppResult<Self> {
        let cfg = ctx.config();
        let now = subject.now.clone();
        let mut candidates = saved.candidates;
        let current = match candidates.iter().find(|c| c.text.trim() == now) {
            Some(c) => c.id.clone(),
            None => {
                let c = Candidate {
                    id: CURRENT_ID.into(),
                    name: String::new(),
                    text: now,
                };
                candidates.insert(0, c);
                CURRENT_ID.into()
            }
        };
        let in_use = tting_task_manager_model::catalog::resolve(&subject.model(&cfg));
        let models = saved.models.unwrap_or_else(|| vec![in_use.clone()]);
        let cases = saved.cases.unwrap_or_else(|| sample_cases(ctx, &subject));
        let fixed = Fixed::read(ctx, &subject)?;
        let mut shots = Vec::new();
        for candidate in &candidates {
            let marks: Vec<String> = cases.iter().map(|c| fixed.mark(candidate, c)).collect();
            for model in &models {
                for (case, mark) in cases.iter().zip(&marks) {
                    shots.extend((0..TURNS).map(|turn| Shot {
                        candidate: candidate.clone(),
                        model: model.clone(),
                        case: case.clone(),
                        turn,
                        mark: mark.clone(),
                    }));
                }
            }
        }
        Ok(Self {
            judge: tting_task_manager_model::catalog::resolve(&cfg.models.judge),
            effort: subject.effort(&cfg),
            in_use,
            target: saved.target.unwrap_or(TARGET),
            models,
            candidates,
            current,
            cases,
            shots,
            runs: rows
                .into_iter()
                .map(|r| ((r.mark.clone(), r.model.clone(), r.turn), r))
                .collect(),
            subject,
        })
    }

    fn run_of(&self, s: &Shot) -> Option<&Run> {
        self.runs.get(&(s.mark.clone(), s.model.clone(), s.turn))
    }

    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    /// 바꾸기 전에, 지금 쓰는 글이 후보에 없으면 `name` 으로 남겨 되돌릴 수 있게 한다.
    pub fn keeping_current(&self, name: String) -> Vec<Candidate> {
        let keep = |c: &Candidate| match c.id.as_str() {
            CURRENT_ID => Candidate {
                id: format!("was-{}", &sha256_hex(&c.text)[..12]),
                name: name.clone(),
                text: c.text.clone(),
            },
            _ => c.clone(),
        };
        self.candidates.iter().map(keep).collect()
    }

    /// 아직 점수가 없는 자리. 실패한 것도 다시 돌린다.
    pub fn missing(&self) -> Vec<Shot> {
        self.shots
            .iter()
            .filter(|s| self.run_of(s).is_none_or(|r| r.score.is_none()))
            .cloned()
            .collect()
    }

    pub fn shot(&self, candidate: &str, model: &str, case: &str, turn: u32) -> Option<&Shot> {
        self.shots.iter().find(|s| {
            s.candidate.id == candidate && s.model == model && s.case.id == case && s.turn == turn
        })
    }

    fn cells(&self) -> Vec<Cell<'_>> {
        let mut out = Vec::new();
        for candidate in &self.candidates {
            for model in &self.models {
                let planned: Vec<&Shot> = self
                    .shots
                    .iter()
                    .filter(|s| s.candidate.id == candidate.id && &s.model == model)
                    .collect();
                let scores = planned.iter().map(|s| self.run_of(s).and_then(|r| r.score));
                out.push(Cell {
                    candidate,
                    model,
                    score: mean(scores),
                    runs: planned
                        .iter()
                        .filter_map(|s| Some((*s, self.run_of(s)?)))
                        .collect(),
                });
            }
        }
        out
    }

    /// 목표에 가장 가까운 칸. 거리가 같으면 네 번의 차이가 작은 쪽.
    fn best<'a>(&self, cells: &'a [Cell<'a>]) -> Option<(&'a Cell<'a>, f64)> {
        let off = |score: f64| (score - self.target as f64).abs();
        cells
            .iter()
            .filter_map(|c| Some((c, c.score?)))
            .min_by(|(a, x), (b, y)| {
                off(*x)
                    .total_cmp(&off(*y))
                    .then(a.spread().total_cmp(&b.spread()))
            })
    }

    fn run_at(&self, cells: &[Cell<'_>]) -> Option<DateTime<Utc>> {
        cells.iter().flat_map(|c| &c.runs).map(|(_, r)| r.at).max()
    }

    /// 목록의 한 줄.
    pub fn summary(&self) -> Value {
        let cells = self.cells();
        let now = cells
            .iter()
            .find(|c| c.candidate.id == self.current && c.model == self.in_use)
            .and_then(|c| c.score);
        let best = self.best(&cells).map(|(c, score)| {
            json!({
                "candidate": c.candidate.id,
                "name": c.candidate.name,
                "model": c.model,
                "score": score.round() as i64,
            })
        });
        json!({
            "id": self.subject.id(),
            "kind": self.subject.kind(),
            "name": self.subject.name(),
            "path": self.subject.path(),
            "target": self.target,
            "current": now.map(|s| s.round() as i64),
            "best": best,
            "run_at": self.run_at(&cells),
        })
    }

    pub fn view(&self, running: Option<(usize, usize)>) -> Value {
        let cells = self.cells();
        let error = cells
            .iter()
            .flat_map(|c| &c.runs)
            .filter_map(|(_, r)| Some((r.at, r.error.as_deref()?)))
            .max()
            .map(|(_, e)| e);
        let candidates: Vec<Value> = self
            .candidates
            .iter()
            .map(|c| json!({"id": c.id, "name": c.name, "text": c.text, "current": c.id == self.current}))
            .collect();
        let cells_out: Vec<Value> = cells
            .iter()
            .filter(|c| !c.runs.is_empty())
            .map(|c| {
                let runs: Vec<Value> = c
                    .runs
                    .iter()
                    .map(|(s, r)| json!({"case": s.case.id, "turn": s.turn, "score": r.score}))
                    .collect();
                json!({
                    "candidate": c.candidate.id,
                    "model": c.model,
                    "score": c.score.map(|s| s.round() as i64),
                    "runs": runs,
                })
            })
            .collect();
        let mut v = self.summary();
        let more = json!({
            "judge": self.judge,
            "effort": self.effort,
            "models": self.models,
            "candidates": candidates,
            "cases": self.cases,
            "cells": cells_out,
            "total": self.shots.len(),
            "missing": self.missing().len(),
            "running": running.map(|(done, total)| json!({"done": done, "total": total})),
            "error": error,
        });
        if let (Value::Object(v), Value::Object(more)) = (&mut v, more) {
            v.extend(more);
        }
        v
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Patch {
    pub target: Option<i64>,
    pub models: Option<Vec<String>>,
    pub candidates: Option<Vec<Candidate>>,
    pub cases: Option<Vec<Case>>,
}

fn within(what: &str, text: &str, max: usize) -> AppResult<String> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(AppError::invalid(format!(
            "{what} must be 1–{max} characters"
        )));
    }
    Ok(t.to_string())
}

fn count(what: &str, n: usize, max: usize) -> AppResult<()> {
    if n > max {
        return Err(AppError::invalid(format!("at most {max} {what}")));
    }
    Ok(())
}

fn unique<'a>(what: &str, keys: impl Iterator<Item = &'a str>) -> AppResult<()> {
    let mut seen = std::collections::BTreeSet::new();
    for k in keys {
        if k.is_empty() || !seen.insert(k) {
            return Err(AppError::invalid(format!(
                "{what}: empty or repeated `{k}`"
            )));
        }
    }
    Ok(())
}

impl Patch {
    /// 다듬고 확인한다. 지금 쓰는 프롬프트는 저장하지 않고 열 때마다 읽는다.
    pub(crate) fn checked(mut self, ctx: &Ctx, subject: &Subject) -> AppResult<Self> {
        if let Some(t) = self.target
            && !(0..=SCORE_MAX).contains(&t)
        {
            return Err(AppError::invalid(format!(
                "target must be 0–{SCORE_MAX}: {t}"
            )));
        }
        if let Some(models) = &self.models {
            count("models", models.len(), MODELS_MAX)?;
            unique("models", models.iter().map(String::as_str))?;
            if let Some(bad) = models
                .iter()
                .find(|m| !tting_task_manager_base::chat_models::is_valid_model_setting(m))
            {
                return Err(AppError::invalid(format!("invalid model: {bad}")));
            }
        }
        if let Some(list) = &mut self.candidates {
            list.retain(|c| c.id != CURRENT_ID);
            count("candidates", list.len(), CANDIDATES_MAX)?;
            unique("candidates", list.iter().map(|c| c.id.as_str()))?;
            for c in list {
                c.name = within("candidate name", &c.name, NAME_CHARS)?;
                c.text = within("candidate text", &c.text, PROMPT_CHARS)?;
                subject.check(ctx, &c.text)?;
            }
        }
        if let Some(list) = &mut self.cases {
            count("tests", list.len(), CASES_MAX)?;
            unique("tests", list.iter().map(|c| c.id.as_str()))?;
            for c in list {
                c.title = within("test name", &c.title, NAME_CHARS)?;
                c.input = within("test message", &c.input, CASE_CHARS)?;
                c.expect = within("expected answer", &c.expect, CASE_CHARS)?;
            }
        }
        Ok(self)
    }
}
