//! `lab_benches` · `lab_runs`.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, Store, all, exec, first};

use crate::bench::{Candidate, Case, Patch, Shot};

/// 사용자가 바꾼 것만 담는다. 없는 칸은 기본값이다.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    pub target: Option<i64>,
    pub models: Option<Vec<String>>,
    pub candidates: Vec<Candidate>,
    pub cases: Option<Vec<Case>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Run {
    pub mark: String,
    pub model: String,
    pub turn: u32,
    pub score: Option<i64>,
    pub error: Option<String>,
    pub at: DateTime<Utc>,
}

/// 답 하나의 글.
#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Answer {
    pub score: Option<i64>,
    pub reason: String,
    pub output: String,
    pub error: Option<String>,
}

pub(crate) async fn load(db: &Store, bench: &str) -> AppResult<(Saved, Vec<Run>)> {
    let id = bench.to_owned();
    db.read(move |c| {
        let saved = first(
            c,
            "SELECT body FROM lab_benches WHERE id = ?1",
            [&id],
            |r| Ok(r.get::<_, Json<Saved>>(0)?.0),
        )?;
        let runs = all(
            c,
            "SELECT mark, model, turn, score, error, at FROM lab_runs WHERE bench = ?1",
            [&id],
            |r| {
                Ok(Run {
                    mark: r.get(0)?,
                    model: r.get(1)?,
                    turn: r.get(2)?,
                    score: r.get(3)?,
                    error: r.get(4)?,
                    at: r.get::<_, Ms>(5)?.0,
                })
            },
        )?;
        Ok((saved.unwrap_or_default(), runs))
    })
    .await
}

pub(crate) async fn patch(db: &Store, bench: &str, p: Patch) -> AppResult<()> {
    let id = bench.to_owned();
    db.write(move |tx| {
        let mut s = first(
            tx,
            "SELECT body FROM lab_benches WHERE id = ?1",
            [&id],
            |r| Ok(r.get::<_, Json<Saved>>(0)?.0),
        )?
        .unwrap_or_default();
        s.target = p.target.or(s.target);
        s.models = p.models.or(s.models);
        s.candidates = p.candidates.unwrap_or(s.candidates);
        s.cases = p.cases.or(s.cases);
        exec(
            tx,
            "INSERT INTO lab_benches (id, body) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET body = excluded.body",
            params![id, Json(s)],
        )
    })
    .await?;
    Ok(())
}

fn key(bench: &str, s: &Shot) -> (String, String, String, u32) {
    (bench.to_owned(), s.mark.clone(), s.model.clone(), s.turn)
}

pub(crate) async fn put(db: &Store, bench: &str, shot: &Shot, a: Answer) -> AppResult<()> {
    let (bench, mark, model, turn) = key(bench, shot);
    db.write(move |tx| {
        exec(
            tx,
            "INSERT OR REPLACE INTO lab_runs (bench, mark, model, turn, score, reason, output, error, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![bench, mark, model, turn, a.score, a.reason, a.output, a.error, Ms::now()],
        )
    })
    .await?;
    Ok(())
}

pub(crate) async fn answer(db: &Store, bench: &str, shot: &Shot) -> AppResult<Option<Answer>> {
    let (bench, mark, model, turn) = key(bench, shot);
    db.read(move |c| {
        first(
            c,
            "SELECT score, reason, output, error FROM lab_runs
             WHERE bench = ?1 AND mark = ?2 AND model = ?3 AND turn = ?4",
            params![bench, mark, model, turn],
            |r| {
                Ok(Answer {
                    score: r.get(0)?,
                    reason: r.get(1)?,
                    output: r.get(2)?,
                    error: r.get(3)?,
                })
            },
        )
    })
    .await
}

/// `marks` 에 없는 옛 글의 답을 지운다. 비우면 모두 지운다.
pub(crate) async fn keep_only(db: &Store, bench: &str, marks: BTreeSet<String>) -> AppResult<()> {
    let bench = bench.to_owned();
    db.write(move |tx| {
        let old = all(
            tx,
            "SELECT DISTINCT mark FROM lab_runs WHERE bench = ?1",
            [&bench],
            |r| r.get::<_, String>(0),
        )?;
        for mark in old.iter().filter(|m| !marks.contains(*m)) {
            exec(
                tx,
                "DELETE FROM lab_runs WHERE bench = ?1 AND mark = ?2",
                params![bench, mark],
            )?;
        }
        Ok(())
    })
    .await
}
