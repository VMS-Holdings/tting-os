//! 가져온 결과를 종류마다 센다.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::db_err;
use tting_task_manager_db::rusqlite::Transaction;

use crate::{Batch, Kind, Mode};

/// 하나하나 적어 주는 문제의 수. 개수는 `counts` 에 모두 들어간다.
const PROBLEMS_MAX: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Created,
    Updated,
    Unchanged,
    /// 이 컴퓨터의 것과 달라서 그대로 두었다.
    Conflict(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub conflicts: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// 종류를 알 수 없는 줄이면 `unknown`.
    pub record: String,
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tally {
    pub counts: BTreeMap<Kind, Counts>,
    /// 형식에 맞지 않아 읽지 않은 줄.
    pub invalid: usize,
    pub problems: Vec<Problem>,
    /// 넣기는 하지만 고쳐야 할 줄(다른 날짜 폴더에 든 레코드).
    #[serde(default)]
    pub warned: usize,
    #[serde(default)]
    pub warnings: Vec<Problem>,
}

impl Tally {
    /// 레코드 하나의 결과를 센다.
    pub fn add(&mut self, kind: Kind, id: &str, r: AppResult<Outcome>) {
        let c = self.counts.entry(kind).or_default();
        let reason = match r {
            Ok(Outcome::Created) => return c.created += 1,
            Ok(Outcome::Updated) => return c.updated += 1,
            Ok(Outcome::Unchanged) => return c.unchanged += 1,
            Ok(Outcome::Conflict(why)) => {
                c.conflicts += 1;
                why
            }
            Err(e) => {
                c.failed += 1;
                e.text().to_string()
            }
        };
        self.note(kind.name(), id, reason);
    }

    /// 읽을 수 없는 줄 하나. `at` 은 `파일:줄`.
    pub fn reject(&mut self, record: &str, at: &str, reason: String) {
        self.invalid += 1;
        self.note(record, at, reason);
    }

    pub fn warn(&mut self, record: &str, at: &str, reason: String) {
        self.warned += 1;
        if self.warnings.len() < PROBLEMS_MAX {
            let p = Problem {
                record: record.into(),
                id: at.into(),
                reason,
            };
            self.warnings.push(p);
        }
    }

    fn note(&mut self, record: &str, id: &str, reason: String) {
        if self.problems.len() < PROBLEMS_MAX {
            self.problems.push(Problem {
                record: record.into(),
                id: id.into(),
                reason,
            });
        }
    }

    pub fn merge(&mut self, other: Tally) {
        for (k, o) in other.counts {
            let c = self.counts.entry(k).or_default();
            c.created += o.created;
            c.updated += o.updated;
            c.unchanged += o.unchanged;
            c.conflicts += o.conflicts;
            c.failed += o.failed;
        }
        self.invalid += other.invalid;
        let room = PROBLEMS_MAX.saturating_sub(self.problems.len());
        self.problems.extend(other.problems.into_iter().take(room));
        self.warned += other.warned;
        let room = PROBLEMS_MAX.saturating_sub(self.warnings.len());
        self.warnings.extend(other.warnings.into_iter().take(room));
    }

    pub fn total(&self, f: fn(&Counts) -> usize) -> usize {
        self.counts.values().map(f).sum()
    }
}

/// 겹치는 줄을 고칠지. `None` 이면 고친다.
pub fn newer(
    mode: Mode,
    theirs: Option<DateTime<Utc>>,
    ours: Option<DateTime<Utc>>,
) -> Option<Outcome> {
    match (mode, theirs, ours) {
        (Mode::Overwrite, ..) => None,
        (Mode::AddOnly, ..) => Some(Outcome::Unchanged),
        (Mode::Merge, Some(t), Some(o)) if t > o => None,
        (Mode::Merge, Some(_), Some(_)) => Some(Outcome::Unchanged),
        (Mode::Merge, Some(_), None) => None,
        (Mode::Merge, None, _) => Some(Outcome::Conflict(
            "differs from the copy here and has no time of change".into(),
        )),
    }
}

/// `dry_run` 이면 `f` 가 바꾼 것을 모두 되돌린다.
pub fn trying<T>(
    tx: &Transaction<'_>,
    dry_run: bool,
    f: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    if !dry_run {
        return f();
    }
    tx.execute_batch("SAVEPOINT import_all").map_err(db_err)?;
    let out = f();
    tx.execute_batch("ROLLBACK TO import_all; RELEASE import_all")
        .map_err(db_err)?;
    out
}

/// 묶음에서 한 종류를 차례로 넣는다. 실패한 레코드는 그것만 되돌리고 세어 둔다.
/// 저장소를 쓸 수 없는 오류(디스크 부족 등)는 전체를 멈춘다.
pub fn import_rows(
    tx: &Transaction<'_>,
    batch: &Batch,
    kind: Kind,
    tally: &mut Tally,
    mut f: impl FnMut(&Value) -> AppResult<Outcome>,
) -> AppResult<()> {
    batch.each(kind, |v| import_one(tx, kind, &v, tally, &mut f))
}

/// [`import_rows`] 와 같다. 넣는 순서를 정해야 하는 종류에 쓴다.
pub fn import_list(
    tx: &Transaction<'_>,
    list: &[Value],
    kind: Kind,
    tally: &mut Tally,
    mut f: impl FnMut(&Value) -> AppResult<Outcome>,
) -> AppResult<()> {
    list.iter()
        .try_for_each(|v| import_one(tx, kind, v, tally, &mut f))
}

fn import_one(
    tx: &Transaction<'_>,
    kind: Kind,
    v: &Value,
    tally: &mut Tally,
    f: &mut impl FnMut(&Value) -> AppResult<Outcome>,
) -> AppResult<()> {
    let sql = |s: &str| tx.execute_batch(s).map_err(db_err);
    sql("SAVEPOINT import_one")?;
    let r = f(v);
    match r {
        Err(e @ AppError::Unavailable(_)) => return Err(e),
        Err(_) => sql("ROLLBACK TO import_one; RELEASE import_one")?,
        Ok(_) => sql("RELEASE import_one")?,
    }
    tally.add(kind, &record_id(v), r);
    Ok(())
}

/// 결과에 적을 이름.
pub(crate) fn record_id(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    if !s("id").is_empty() {
        return s("id").into();
    }
    if !s("source_id").is_empty() {
        return format!("{}:{}", s("source"), s("source_id"));
    }
    if !s("source_event_id").is_empty() {
        return format!("{}:{}", s("source"), s("source_event_id"));
    }
    if !s("from").is_empty() {
        return format!("{} {} {}", s("from"), s("rel"), s("to"));
    }
    match (s("vault"), s("path"), s("subject"), s("a")) {
        ("", "", "", a) => format!("{a} {}", s("b")),
        ("", "", subject, _) => subject.into(),
        ("", path, ..) => path.into(),
        (vault, path, ..) => format!("{vault}/{path}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_copy_wins_only_in_merge() {
        let (a, b) = (
            DateTime::from_timestamp(1, 0),
            DateTime::from_timestamp(2, 0),
        );
        assert_eq!(newer(Mode::Merge, b, a), None);
        assert_eq!(newer(Mode::Merge, a, b), Some(Outcome::Unchanged));
        assert_eq!(newer(Mode::Merge, b, None), None);
        assert!(matches!(
            newer(Mode::Merge, None, a),
            Some(Outcome::Conflict(_))
        ));
        assert_eq!(newer(Mode::AddOnly, b, a), Some(Outcome::Unchanged));
        assert_eq!(newer(Mode::Overwrite, a, b), None);
    }
}
