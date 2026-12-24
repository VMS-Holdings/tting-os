//! 「해결 시도하기」(`chat.error_help`): 화면에 뜬 오류와 이어진 로그를 골라 가린 뒤, 새 일반 대화와 함께 돌려준다.
//! 글은 화면이 앱 언어로 채워 두고, 사용자가 보낼 때까지 AI 는 시작하지 않는다.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_scrub::{scrub, scrub_personal};
use tting_task_manager_skills::slots;

use crate::store;

/// 오류 줄의 앞뒤로 담는 줄 수.
const AROUND: usize = 10;
const FILES_MAX: usize = 3;
const FAILURES_MAX: usize = 3;
/// 파일마다 끝에서부터 이만큼만 읽는다.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;
const LINE_CHARS: usize = 400;
const TEXT_CHARS: usize = 2_000;
/// 이보다 짧은 오류 문구는 아무 줄에나 들어 있어 찾는 데 쓰지 않는다.
const NEEDLE_CHARS: usize = 8;
/// 실패한 요청의 시각 앞뒤로 경고 · 오류 줄을 찾는 폭.
const BEFORE: Duration = Duration::seconds(30);
const AFTER: Duration = Duration::seconds(5);

#[derive(Deserialize)]
pub struct Args {
    /// 화면에 보인 오류 글
    text: String,
    #[serde(default)]
    failures: Vec<Failure>,
    workspace: Option<String>,
}

/// 화면이 기억해 둔 실패한 요청. `message` 는 번역하기 전의 서버 글이다.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Failure {
    method: String,
    message: String,
    at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Excerpt {
    file: String,
    lines: Vec<String>,
}

pub async fn open(ctx: &Arc<Ctx>, a: Args) -> AppResult<Value> {
    let text = a.text.trim().to_string();
    if text.is_empty() {
        return Err(AppError::invalid("the error text is empty"));
    }
    let failures: Vec<Failure> = a.failures.into_iter().take(FAILURES_MAX).collect();
    let dir = ctx.paths.logs_dir();
    let clue = Clue::new(&text, &failures);
    let found = {
        let dir = dir.clone();
        tokio::task::spawn_blocking(move || excerpts(&dir, &clue))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
    };
    let home = tting_task_manager_platform::home_dir();
    let hide = |s: &str, max: usize| clip(&scrub_personal(s, &home.to_string_lossy()), max);
    let log: Vec<Excerpt> = found
        .into_iter()
        .map(|x| Excerpt {
            file: x.file,
            lines: x.lines.iter().map(|l| hide(l, LINE_CHARS)).collect(),
        })
        .collect();
    let failures: Vec<Failure> = failures
        .into_iter()
        .map(|f| Failure {
            message: hide(&f.message, LINE_CHARS),
            ..f
        })
        .collect();
    let rules = ctx.skills.get().render(
        "app-sessions/error-help",
        "message",
        &slots! {"logs" => dir.to_string_lossy().as_ref()},
    )?;

    let s = crate::create_room(ctx, None, None, None, a.workspace.as_deref()).await?;
    store::set_tell_next(ctx.app_sqlite()?, &s.id, Some(&rules)).await?;
    Ok(json!({
        "session": crate::session_json(ctx, &s),
        "text": hide(&text, TEXT_CHARS),
        "failures": failures,
        "log": log,
    }))
}

/// 로그에서 그 오류의 줄을 알아볼 실마리.
struct Clue {
    needles: Vec<String>,
    methods: Vec<String>,
    times: Vec<DateTime<Utc>>,
}

impl Clue {
    /// 로그 파일에는 비밀을 가린 줄만 있어, 찾을 글도 똑같이 가린다.
    fn new(text: &str, failures: &[Failure]) -> Self {
        let mut needles: Vec<String> = failures
            .iter()
            .map(|f| f.message.as_str())
            .chain([text])
            .chain(text.lines())
            .map(|s| scrub(s.trim()))
            .filter(|s| s.chars().count() >= NEEDLE_CHARS)
            .collect();
        needles.dedup();
        Self {
            needles,
            methods: failures.iter().map(|f| f.method.clone()).collect(),
            times: failures.iter().map(|f| f.at).collect(),
        }
    }

    /// 0 이면 이어지지 않은 줄이다. 같은 글이 든 경고 · 오류 줄이 가장 높다.
    fn score(&self, line: &str) -> u8 {
        let loud = level(line).is_some_and(|l| matches!(l, "WARN" | "ERROR"));
        if self.needles.iter().any(|n| line.contains(n.as_str())) {
            return 3 + u8::from(loud);
        }
        if !loud {
            return 0;
        }
        let near = stamp(line).is_some_and(|t| {
            self.times
                .iter()
                .any(|at| t >= *at - BEFORE && t <= *at + AFTER)
        });
        match (near, self.methods.iter().any(|m| line.contains(m.as_str()))) {
            (true, true) => 2,
            (true, false) => 1,
            _ => 0,
        }
    }
}

/// `2026-12-24T18:02:53.040561Z  WARN …`
fn stamp(line: &str) -> Option<DateTime<Utc>> {
    let t = DateTime::parse_from_rfc3339(line.split_whitespace().next()?).ok()?;
    Some(t.with_timezone(&Utc))
}

fn level(line: &str) -> Option<&str> {
    stamp(line)?;
    line.split_whitespace().nth(1)
}

/// 파일마다 가장 그럴듯한 줄(같으면 나중 것) 하나와 그 앞뒤. 시각만 맞는 것은 더 나은 것이 없을 때만 담는다.
fn excerpts(dir: &Path, clue: &Clue) -> Vec<Excerpt> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<(u8, Excerpt)> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            if !file.ends_with(".log") {
                return None;
            }
            let body = tail(&e.path()).ok()?;
            let lines: Vec<&str> = body.lines().collect();
            let (score, at) = lines
                .iter()
                .enumerate()
                .map(|(i, l)| (clue.score(l), i))
                .filter(|(n, _)| *n > 0)
                .max()?;
            let to = (at + AROUND + 1).min(lines.len());
            let lines = lines[at.saturating_sub(AROUND)..to]
                .iter()
                .map(|l| (*l).to_string())
                .collect();
            Some((score, Excerpt { file, lines }))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.file.cmp(&b.1.file)));
    if found.first().is_some_and(|(n, _)| *n > 1) {
        found.retain(|(n, _)| *n > 1);
    }
    found.into_iter().take(FILES_MAX).map(|(_, x)| x).collect()
}

fn tail(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let skip = f.metadata()?.len().saturating_sub(TAIL_BYTES);
    f.seek(SeekFrom::Start(skip))?;
    let mut buf = Vec::new();
    f.take(TAIL_BYTES).read_to_end(&mut buf)?;
    let s = String::from_utf8_lossy(&buf).into_owned();
    // 가운데부터 읽었으면 첫 줄은 잘린 줄이다
    Ok(match (skip, s.split_once('\n')) {
        (1.., Some((_, rest))) => rest.to_string(),
        _ => s,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(method: &str, message: &str, at: &str) -> Failure {
        Failure {
            method: method.into(),
            message: message.into(),
            at: at.parse().unwrap(),
        }
    }

    fn info(n: usize) -> String {
        format!("2026-12-24T10:00:{n:02}Z  INFO tick n={n}")
    }

    fn write(dir: &Path, name: &str, lines: &[String]) {
        std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn takes_ten_lines_on_each_side_of_the_line_that_says_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut lines: Vec<String> = (0..40).map(info).collect();
        lines[5] =
            "2026-12-24T10:00:05Z  WARN sync failed error=unavailable: mail box is locked".into();
        lines[25] =
            "2026-12-24T10:00:25Z  WARN sync failed error=unavailable: mail box is locked".into();
        write(dir.path(), "server.log", &lines);
        write(dir.path(), "other.log", &[info(1)]);
        write(dir.path(), "note.txt", &["mail box is locked".into()]);

        let clue = Clue::new(
            "문제가 생겼어요: 연결할 수 없어요",
            &[failure(
                "mail.sync",
                "mail box is locked",
                "2026-12-24T10:00:25Z",
            )],
        );
        let got = excerpts(dir.path(), &clue);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].file, "server.log");
        assert_eq!(got[0].lines, lines[15..=35]);
    }

    #[test]
    fn a_warning_that_only_shares_the_time_is_used_when_nothing_better_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let near = "2026-12-24T10:00:20Z  WARN token refresh failed".to_string();
        let named =
            "2026-12-24T10:00:21Z ERROR rpc failed method=\"mail.sync\" error=boom".to_string();
        write(dir.path(), "a.log", &[info(1), near.clone()]);
        let fail = [failure(
            "mail.sync",
            "Internal error",
            "2026-12-24T10:00:22Z",
        )];
        assert_eq!(
            excerpts(dir.path(), &Clue::new("Error", &fail))[0].lines,
            [info(1), near]
        );

        write(dir.path(), "b.log", std::slice::from_ref(&named));
        let got = excerpts(dir.path(), &Clue::new("Error", &fail));
        assert_eq!(
            got,
            [Excerpt {
                file: "b.log".into(),
                lines: vec![named]
            }]
        );
    }

    #[test]
    fn an_error_the_log_does_not_know_brings_no_lines() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "a.log",
            &["2026-12-24T09:00:00Z  WARN something else".into()],
        );
        assert!(excerpts(dir.path(), &Clue::new("파일을 읽지 못했어요", &[])).is_empty());
        assert!(
            excerpts(
                &dir.path().join("none"),
                &Clue::new("파일을 읽지 못했어요", &[])
            )
            .is_empty()
        );
    }
}
