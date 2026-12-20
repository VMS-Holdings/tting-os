//! 설정 → 명령줄의 콘솔. 함께 묶인 `tting-task-manager` 만 셸 없이 돌리고 나온 줄을 앱 창으로 보낸다.
//! 명령 · stdin · 출력은 로그에 남기지 않는다.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Runtime, State};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tting_task_manager_base::{AppError, AppResult};

const EVENT: &str = "tting-task-manager://cli";
const PROGRAM: &str = "tting-task-manager";
/// 값을 따로 받는 옵션. 명령 낱말로 세지 않는다.
const VALUE_OPTIONS: [&str; 3] = ["--lang", "--path", "--resource"];
const STOP_GRACE: Duration = Duration::from_secs(2);
/// 명령은 끝났는데 남은 자식이 출력을 쥐고 있을 때 더 기다리는 시간.
const DRAIN: Duration = Duration::from_secs(1);

/// 되돌리기 어려운 명령. 화면과 같은 파일을 읽는다. `*` 는 아무 낱말이나, `delete` 는 `delete_secret` 도 맞는다.
static DANGER: LazyLock<Vec<Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/shell/cli-danger.json")).expect("cli-danger.json")
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CliEvent {
    Line {
        id: String,
        stream: &'static str,
        text: String,
    },
    Exit {
        id: String,
        code: Option<i32>,
        cancelled: bool,
    },
}

struct Run {
    pid: u32,
    cancelled: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
pub(crate) struct Runs(Arc<Mutex<HashMap<String, Run>>>);

/// 따옴표 · 역슬래시를 아는 낱말 나누기. 닫히지 않았으면 `None`.
fn split_line(line: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') if c == '\\' => word.get_or_insert_default().push(chars.next()?),
            Some(_) => word.get_or_insert_default().push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c == '\\' => word.get_or_insert_default().push(chars.next()?),
            None if c.is_whitespace() => out.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    quote.is_none().then_some(out)
}

/// 명령 줄 → 인자. 앞의 `tting-task-manager`(이름이 바뀌기 전의 이름도)는 뗀다. 비었거나 따옴표가 닫히지 않았으면 `None`.
fn parse_command(line: &str) -> Option<Vec<String>> {
    let mut args = split_line(line)?;
    let named = |a: &String| a == PROGRAM || a == tting_task_manager_base::legacy::NAME;
    if args.first().is_some_and(named) {
        args.remove(0);
    }
    (!args.is_empty()).then_some(args)
}

/// 위험 목록과 견줄 낱말: 옵션은 빼고, RPC 이름은 나누고, JSON 인자는 `action` 만 남긴다.
fn words(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if VALUE_OPTIONS.contains(&a.as_str()) {
            it.next();
        } else if a.starts_with('{') {
            let v: Value = serde_json::from_str(a).unwrap_or_default();
            out.extend(v["action"].as_str().map(str::to_string));
        } else if !a.starts_with('-') {
            out.extend(a.split('.').map(|w| w.replace('-', "_")));
        }
    }
    out
}

fn is_dangerous(args: &[String]) -> bool {
    let words = words(args);
    let hit = |w: &String, d: &String| {
        d == "*"
            || w.strip_prefix(d.as_str())
                .is_some_and(|r| r.is_empty() || r.starts_with('_'))
    };
    DANGER
        .iter()
        .any(|d| words.len() >= d.len() && words.iter().zip(d).all(|(w, d)| hit(w, d)))
}

async fn lines(out: impl AsyncRead + Unpin, mut each: impl FnMut(String)) {
    let mut r = BufReader::new(out);
    let mut buf = Vec::new();
    while r.read_until(b'\n', &mut buf).await.is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&buf);
        each(text.trim_end_matches(['\r', '\n']).to_string());
        buf.clear();
    }
}

impl Runs {
    /// 띄우고 바로 돌아온다. 줄과 끝은 `sink` 로 간다.
    fn start(
        &self,
        program: &Path,
        args: &[String],
        id: String,
        stdin: Option<String>,
        sink: impl Fn(CliEvent) + Clone + Send + Sync + 'static,
    ) -> AppResult<()> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(tting_task_manager_platform::user_home())
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        tting_task_manager_platform::prepare_tokio_command(&mut cmd);

        let mut runs = self.0.lock().expect("runs lock");
        if runs.contains_key(&id) {
            return Err(AppError::conflict("already running"));
        }
        let mut child = cmd.spawn().map_err(AppError::internal)?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let run = Run {
            pid: child.id().unwrap_or_default(),
            cancelled: cancelled.clone(),
        };
        runs.insert(id.clone(), run);
        drop(runs);

        if let (Some(mut pipe), Some(mut text)) = (child.stdin.take(), stdin) {
            // 한 줄씩 읽는 명령이 끝을 알게 한다.
            text.push('\n');
            tokio::spawn(async move {
                let _ = pipe.write_all(text.as_bytes()).await;
            });
        }
        let out = child.stdout.take().expect("piped stdout");
        let err = child.stderr.take().expect("piped stderr");
        let send = |stream: &'static str| {
            let (sink, id) = (sink.clone(), id.clone());
            move |text| {
                sink(CliEvent::Line {
                    id: id.clone(),
                    stream,
                    text,
                })
            }
        };
        let (on_out, on_err) = (send("out"), send("err"));
        let mut reading =
            tokio::spawn(async move { tokio::join!(lines(out, on_out), lines(err, on_err)) });
        let runs = self.0.clone();
        tokio::spawn(async move {
            let status = child.wait().await;
            if tokio::time::timeout(DRAIN, &mut reading).await.is_err() {
                reading.abort();
            }
            runs.lock().expect("runs lock").remove(&id);
            sink(CliEvent::Exit {
                id,
                code: status.ok().and_then(|s| s.code()),
                cancelled: cancelled.load(Ordering::SeqCst),
            });
        });
        Ok(())
    }

    fn cancel(&self, id: &str) {
        let pid = self.0.lock().expect("runs lock").get(id).map(|r| {
            r.cancelled.store(true, Ordering::SeqCst);
            r.pid
        });
        if let Some(pid) = pid.filter(|p| *p != 0) {
            let _ = tting_task_manager_platform::kill_tree(pid, STOP_GRACE);
        }
    }

    /// 앱을 끝낼 때 도는 명령을 모두 끝낸다.
    pub(crate) fn shutdown(&self) {
        let ids: Vec<String> = self.0.lock().expect("runs lock").keys().cloned().collect();
        for id in ids {
            self.cancel(&id);
        }
    }
}

#[tauri::command]
pub(crate) async fn cli_run<R: Runtime>(
    app: AppHandle<R>,
    runs: State<'_, Runs>,
    id: String,
    line: String,
    stdin: Option<String>,
    confirmed: Option<bool>,
) -> AppResult<()> {
    let args = parse_command(&line)
        .ok_or_else(|| AppError::invalid("the command is empty or has an unclosed quote"))?;
    if is_dangerous(&args) && confirmed != Some(true) {
        return Err(AppError::forbidden("this command needs confirmation"));
    }
    let program = crate::watchdog::find_binary(PROGRAM)
        .ok_or_else(|| AppError::unavailable("the bundled tting-task-manager was not found"))?;
    runs.start(&program, &args, id, stdin, move |e| {
        let _ = app.emit_to("main", EVENT, e);
    })
}

#[tauri::command]
pub(crate) async fn cli_cancel(runs: State<'_, Runs>, id: String) -> Result<(), ()> {
    let runs = runs.inner().clone();
    let _ = tokio::task::spawn_blocking(move || runs.cancel(&id)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use tokio::sync::mpsc;

    use super::*;

    /// 화면 쪽 시험(cli.test.ts)도 같은 파일을 읽는다.
    fn cases() -> Value {
        serde_json::from_str(include_str!("../../src/shell/cli-cases.json")).unwrap()
    }

    #[test]
    fn splits_like_the_screen() {
        for c in cases()["split"].as_array().unwrap() {
            let want: Option<Vec<String>> = serde_json::from_value(c[1].clone()).unwrap();
            assert_eq!(parse_command(c[0].as_str().unwrap()), want, "{}", c[0]);
        }
    }

    #[test]
    fn the_name_from_before_the_app_was_renamed_is_dropped_too() {
        let old = tting_task_manager_base::legacy::NAME;
        assert_eq!(
            parse_command(&format!("{old} kg rebuild")),
            parse_command("tting-task-manager kg rebuild")
        );
        assert_eq!(parse_command(old), None);
        let args = parse_command(&format!("{old} kg rebuild")).unwrap();
        assert!(is_dangerous(&args));
    }

    #[test]
    fn knows_the_same_dangerous_commands_as_the_screen() {
        for (kind, want) in [("danger", true), ("safe", false)] {
            for c in cases()[kind].as_array().unwrap() {
                let args = parse_command(c.as_str().unwrap()).unwrap_or_default();
                assert_eq!(is_dangerous(&args), want, "{c}");
            }
        }
    }

    fn script(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join("cmd.sh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        tting_task_manager_platform::set_executable(&p).unwrap();
        p
    }

    /// 돌리고 끝까지 나온 일을 모은다. `stop_at` 줄이 나오면 멈춘다.
    async fn run(
        body: &str,
        args: &[&str],
        stdin: Option<&str>,
        stop_at: Option<&str>,
    ) -> Vec<CliEvent> {
        let d = tempfile::tempdir().unwrap();
        let runs = Runs::default();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let path = script(d.path(), body);
        // 다른 시험이 막 fork 한 자식이 방금 쓴 스크립트를 아직 열고 있으면 Linux 는 실행을 거절한다 (ETXTBSY)
        let mut tries = 0;
        loop {
            let tx = tx.clone();
            let send = move |e| tx.send(e).unwrap();
            match runs.start(&path, &args, "r1".into(), stdin.map(String::from), send) {
                Err(e) if e.to_string().contains("os error 26") && tries < 50 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(20)).await
                }
                started => break started.unwrap(),
            }
        }
        drop(tx);
        let mut got = Vec::new();
        while let Some(e) = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("the command never ended")
        {
            if let CliEvent::Line { text, .. } = &e
                && Some(text.as_str()) == stop_at
            {
                let runs = runs.clone();
                tokio::task::spawn_blocking(move || runs.cancel("r1"));
            }
            got.push(e);
        }
        assert!(runs.0.lock().unwrap().is_empty());
        got
    }

    fn line(stream: &'static str, text: &str) -> CliEvent {
        CliEvent::Line {
            id: "r1".into(),
            stream,
            text: text.into(),
        }
    }

    fn exit(code: Option<i32>, cancelled: bool) -> CliEvent {
        CliEvent::Exit {
            id: "r1".into(),
            code,
            cancelled,
        }
    }

    #[tokio::test]
    async fn every_line_arrives_before_the_exit_code() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let got = run(
            "echo \"$1\"; read -r s; echo \"$s\"; printf last; exit 3",
            &["$(whoami); *"],
            Some("비밀"),
            None,
        )
        .await;
        // 셸을 거치지 않아 인자가 풀리지 않는다
        assert_eq!(
            got,
            [
                line("out", "$(whoami); *"),
                line("out", "비밀"),
                line("out", "last"),
                exit(Some(3), false)
            ]
        );
        let got = run("echo bad >&2", &[], None, None).await;
        assert_eq!(got, [line("err", "bad"), exit(Some(0), false)]);
    }

    #[tokio::test]
    async fn stopping_ends_the_command_and_its_children() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let t = Instant::now();
        let got = run(
            "sleep 60 & echo $!; echo ready; wait",
            &[],
            None,
            Some("ready"),
        )
        .await;
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_eq!(got.last(), Some(&exit(None, true)));
        let CliEvent::Line { text, .. } = &got[0] else {
            panic!("{got:?}");
        };
        // 자식이 출력을 닫은 뒤 실제로 사라지기까지 잠깐 걸린다 (Linux)
        let pid = text.parse().unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while tting_task_manager_platform::pid_alive(pid) && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            !tting_task_manager_platform::pid_alive(pid),
            "the child outlived the stop"
        );
    }

    #[tokio::test]
    async fn a_child_holding_the_output_does_not_hide_the_end() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let got = run("sleep 5 & echo done", &[], None, None).await;
        assert_eq!(got, [line("out", "done"), exit(Some(0), false)]);
    }

    #[test]
    fn events_have_the_shape_the_screen_reads() {
        assert_eq!(
            serde_json::to_value([line("out", "a"), exit(None, true)]).unwrap(),
            serde_json::json!([
                { "kind": "line", "id": "r1", "stream": "out", "text": "a" },
                { "kind": "exit", "id": "r1", "code": null, "cancelled": true }
            ])
        );
    }
}
