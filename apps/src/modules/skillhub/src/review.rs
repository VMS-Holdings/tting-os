//! 모델 평가: `SKILL.md` 와 파일 목록을 판정 모델에 보내 점수와 고칠 점을 받는다 (`skillhub_reviews`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, Ms, Store, exec, first};

use crate::folder::{Info, SKILL_FILE};
use crate::schema::{POINTS_MAX, SCORE_MAX};

pub(crate) const SKILL: &str = "skillhub/skill-review";
const TEXT_CHARS: usize = 30_000;
const FILES_MAX: usize = 200;
const POINT_CHARS: usize = 600;
const SUMMARY_CHARS: usize = 2_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Verdict {
    pub score: i64,
    pub summary: String,
    pub strengths: Vec<String>,
    pub improvements: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Review {
    pub at: DateTime<Utc>,
    pub model: String,
    /// 평가한 뒤 스킬이 바뀌었으면 false.
    pub current: bool,
    #[serde(flatten)]
    verdict: Verdict,
}

/// 평가가 어느 내용을 본 것인지 가리는 값. 폴더가 너무 커 해시가 없으면 `SKILL.md` 만으로 가린다.
pub(crate) fn fingerprint(info: &Info, text: &str) -> String {
    match info.hash() {
        Some(h) => h.to_string(),
        None => format!("md:{}", tting_task_manager_base::hash::sha256_hex(text)),
    }
}

pub(crate) fn input(folder: &str, info: &Info, text: &str) -> String {
    let files: Vec<String> = info
        .listing
        .files
        .iter()
        .take(FILES_MAX)
        .map(|f| format!("{} ({} bytes)", f.rel, f.bytes))
        .collect();
    format!(
        "Folder name: {folder}\n\n<skill_md>\n{}\n</skill_md>\n\n<files>\n{}\n</files>",
        clip(&tting_task_manager_scrub::scrub(text), TEXT_CHARS),
        files.join("\n")
    )
}

fn points(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| clip(s.trim(), POINT_CHARS))
        .filter(|s| !s.is_empty())
        .take(POINTS_MAX)
        .collect()
}

pub(crate) fn verdict(answer: &Value) -> AppResult<Verdict> {
    let score = answer["score"]
        .as_i64()
        .or_else(|| answer["score"].as_f64().map(|f| f.round() as i64))
        .ok_or_else(|| AppError::unavailable("the review model returned no score"))?;
    Ok(Verdict {
        score: score.clamp(0, SCORE_MAX),
        summary: clip(
            answer["summary"].as_str().unwrap_or_default().trim(),
            SUMMARY_CHARS,
        ),
        strengths: points(&answer["strengths"]),
        improvements: points(&answer["improvements"]),
    })
}

pub(crate) fn missing_file(key: &str) -> AppError {
    AppError::not_found(format!("{key} has no {SKILL_FILE}"))
}

pub(crate) async fn put(
    db: &Store,
    key: &str,
    hash: &str,
    model: &str,
    verdict: Verdict,
) -> AppResult<Review> {
    // 저장하는 정밀도(밀리초)로 맞춰, 다시 읽은 값과 같게 한다.
    let now = Utc::now();
    let at = tting_task_manager_db::from_ms(tting_task_manager_db::to_ms(now)).unwrap_or(now);
    let (k, h, m, v) = (
        key.to_owned(),
        hash.to_owned(),
        model.to_owned(),
        verdict.clone(),
    );
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO skillhub_reviews (key, hash, model, at, result) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (key) DO UPDATE SET hash = excluded.hash, model = excluded.model, at = excluded.at, result = excluded.result",
            params![k, h, m, Ms(at), Json(v)],
        )
    })
    .await?;
    Ok(Review {
        at,
        model: model.to_owned(),
        current: true,
        verdict,
    })
}

/// 저장된 평가. `hash` 는 지금 내용의 값이고, 다르면 `current` 가 false 다.
pub(crate) async fn get(db: &Store, key: &str, hash: Option<String>) -> AppResult<Option<Review>> {
    let key = key.to_owned();
    db.read(move |c| {
        first(
            c,
            "SELECT hash, model, at, result FROM skillhub_reviews WHERE key = ?1",
            [&key],
            |r| {
                Ok(Review {
                    current: hash.as_deref() == Some(r.get::<_, String>(0)?.as_str()),
                    model: r.get(1)?,
                    at: r.get::<_, Ms>(2)?.0,
                    verdict: r.get::<_, Json<Verdict>>(3)?.0,
                })
            },
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn answers_are_clamped_and_trimmed() {
        let v = verdict(&json!({
            "score": 140, "summary": "  fine  ",
            "strengths": ["a", "", 3, "b", "c", "d", "e", "f"], "improvements": "none"
        }))
        .unwrap();
        assert_eq!((v.score, v.summary.as_str()), (100, "fine"));
        assert_eq!(v.strengths, ["a", "b", "c", "d", "e"]);
        assert!(v.improvements.is_empty());
        assert_eq!(verdict(&json!({"score": -3.6})).unwrap().score, 0);
        assert_eq!(
            verdict(&json!({"summary": "x"})).unwrap_err().code(),
            "unavailable"
        );
    }
}
