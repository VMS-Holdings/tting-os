//! 새 할 일 정리: 사용자가 적은 글로 만든 할 일(`meta.tidy`)의 제목과 본문을 뒤에서 모델로 다시 쓰고 레퍼런스를 붙인다.
//! 모델에는 읽기 도구만 주고, 레퍼런스는 도구가 실제로 돌려준 것만 남긴다.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::task::JoinSet;
use tting_task_manager_app::{links, tasks, tidy};
use tting_task_manager_base::chat_models::{Engine, engine_of_model};
use tting_task_manager_base::refs::{parse_ref, to_ref};
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::files;
use tting_task_manager_model::{ModelCall, catalog};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_scrub::{scrub, scrubbed_line};
use tting_task_manager_server_kit::ServerEvent;

use crate::jobs;
use crate::schema::TIDY;

const SKILL: &str = "batch/task-tidy";
const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// 앱이 켜진 뒤 도구 서버가 뜰 때까지 기다린다.
const BOOT_WAIT: Duration = Duration::from_secs(3);
const AT_ONCE: usize = 3;
const TITLE_MAX: usize = 80;
const LINE_MAX: usize = 300;
const TEXT_MAX: usize = 20_000;
const REFS_MAX: usize = 6;
const ERROR_MAX: usize = 200;
/// 모델에게 열어 보이는 첨부의 크기. 더 크면 이름만 준다.
const FILE_MAX: i64 = 10 * 1024 * 1024;

/// 지난 일과 자료를 찾아 읽는 도구. 쓰는 도구는 목록에 없어 거절된다.
const TOOLS: [&str; 11] = [
    "mcp__tting-task-manager__search_all",
    "mcp__tting-task-manager__list_tasks",
    "mcp__tting-task-manager__get_task",
    "mcp__tting-task-manager__get_run",
    "mcp__tting-task-manager__get_chat",
    "mcp__tting-task-manager__list_notes",
    "mcp__tting-task-manager__get_note",
    "mcp__tting-task-manager__search_knowledge",
    "mcp__tting-task-manager__get_knowledge",
    "mcp__tting-task-manager-memory",
    "WebSearch",
];

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub text: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Reference {
    #[serde(rename = "ref")]
    pub r: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub title: String,
    pub goal: String,
    pub todo: Vec<String>,
    pub done: Vec<String>,
    pub open: Vec<String>,
    pub references: Vec<Reference>,
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub draft: Draft,
    /// 도구가 돌려준 글 전부. 여기 없는 레퍼런스는 버린다.
    pub seen: String,
}

/// 모델을 부르는 자리. 시험은 가짜를 끼운다.
#[async_trait]
pub trait Tidier: Send + Sync {
    async fn tidy(&self, ctx: &Arc<Ctx>, job: &Job) -> AppResult<Answer>;
}

pub struct LiveTidier;

#[derive(Debug, Clone)]
pub struct Heads {
    pub goal: String,
    pub todo: String,
    pub done: String,
    pub open: String,
    pub references: String,
    pub original: String,
}

impl Heads {
    /// 메일 · 노트에서 온 글은 내가 쓴 것이 아닐 수 있다.
    fn of(ctx: &Ctx, quoted: bool) -> Self {
        let t = |key: &str| ctx.t(key, &Default::default());
        Self {
            goal: t("server.tidy.goal"),
            todo: t("server.tidy.todo"),
            done: t("server.tidy.done"),
            open: t("server.tidy.open"),
            references: t("server.tidy.references"),
            original: t(if quoted {
                "server.tidy.source"
            } else {
                "server.tidy.original"
            }),
        }
    }
}

fn key_of(url: &str) -> Option<String> {
    let found = links::extract(url).into_iter().next()?;
    Some(found.trim_end_matches('/').to_string())
}

/// 원문과 도구 결과에 나온 것. 레퍼런스가 지어낸 것인지 가린다.
struct Known {
    urls: HashSet<String>,
    seen: String,
    text: String,
}

impl Known {
    fn new(seen: &str, text: &str) -> Self {
        // JSON 안의 `\n` · `\"` 가 주소 끝에 붙어 읽히지 않게 한다
        let all = format!("{text}\n{seen}").replace('\\', " ");
        Self {
            urls: links::extract(&all)
                .iter()
                .filter_map(|u| key_of(u))
                .collect(),
            seen: seen.into(),
            text: text.into(),
        }
    }

    fn url(&self, u: &str) -> bool {
        key_of(u).is_some_and(|k| self.urls.contains(&k))
    }

    fn task(&self, r: &str) -> bool {
        let at_end = |s: &str| {
            s.match_indices(r).any(|(i, _)| {
                let next = s[i + r.len()..].chars().next();
                next.is_none_or(|c| !c.is_ascii_alphanumeric())
            })
        };
        at_end(&self.seen) || at_end(&self.text)
    }

    fn value(&self, v: &str) -> bool {
        !v.is_empty() && self.seen.contains(&json!(v).to_string())
    }

    fn line(&self, s: &str) -> String {
        let mut out = s.to_string();
        for u in links::extract(s) {
            if !self.url(&u) {
                out = out.replace(&u, "");
            }
        }
        clip_line(&scrub(&out), LINE_MAX)
    }
}

/// 레퍼런스 한 줄. `tasks` 는 실제로 있는 할 일의 id → 제목이다.
fn reference(
    r: &Reference,
    known: &Known,
    own: &str,
    tasks: &HashMap<String, String>,
) -> Option<String> {
    let at = r.r.trim();
    let title = known.line(&r.title);
    let name = if at.starts_with("http://") || at.starts_with("https://") {
        if !known.url(at) || at.contains(char::is_whitespace) {
            return None;
        }
        let label = title.replace(['[', ']'], "");
        match label.as_str() {
            "" => at.to_string(),
            l if at.contains(['(', ')']) => format!("[{l}](<{at}>)"),
            l => format!("[{l}]({at})"),
        }
    } else if at.starts_with('#') {
        let id = parse_ref(at).ok()?;
        let title = tasks.get(&id)?;
        if id == own || !known.task(&to_ref(&id)) {
            return None;
        }
        format!("{} {}", to_ref(&id), clip_line(title, LINE_MAX))
    } else if known.value(at) && !title.is_empty() {
        format!("{title} (`{}`)", at.replace('`', ""))
    } else {
        return None;
    };
    let why = known.line(&r.why);
    Some(match why.as_str() {
        "" => name,
        w => format!("{} — {w}", name.trim_end()),
    })
}

/// 제목과 본문. 본문은 늘 원문으로 끝난다.
pub fn compose(
    job: &Job,
    answer: &Answer,
    heads: &Heads,
    tasks: &HashMap<String, String>,
) -> AppResult<(String, String)> {
    let d = &answer.draft;
    let known = Known::new(&answer.seen, &job.text);
    let title = clip_line(&scrub(&d.title), TITLE_MAX);
    if title.is_empty() {
        return Err(AppError::unavailable("the model returned no title"));
    }
    let list = |items: &[String]| {
        let lines = items
            .iter()
            .map(|i| known.line(i))
            .filter(|i| !i.is_empty());
        lines
            .map(|i| format!("- {i}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut refs: Vec<String> = Vec::new();
    let mut met = HashSet::new();
    for r in &d.references {
        let at = key_of(&r.r).unwrap_or_else(|| r.r.trim().to_string());
        if refs.len() < REFS_MAX
            && let Some(line) = reference(r, &known, &job.id, tasks)
            && met.insert(at)
        {
            refs.push(format!("- {line}"));
        }
    }
    let parts = [
        (&heads.goal, known.line(&d.goal)),
        (&heads.todo, list(&d.todo)),
        (&heads.done, list(&d.done)),
        (&heads.open, list(&d.open)),
        (&heads.references, refs.join("\n")),
        (&heads.original, job.text.clone()),
    ];
    let body = parts
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(head, text)| format!("## {head}\n\n{text}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    Ok((title, body))
}

async fn one(ctx: &Arc<Ctx>, tidier: &dyn Tidier, id: &str) -> AppResult<()> {
    let db = ctx.app_sqlite()?;
    let item = match tasks::get(db, id).await {
        Ok(i) => i,
        Err(AppError::NotFound(_)) => return Ok(()),
        Err(e) => return Err(e),
    };
    let Some(mark) = tidy::of(&item).filter(|t| t.state == tidy::State::Waiting) else {
        return Ok(());
    };
    let job = Job {
        id: item.id.clone(),
        text: mark.text,
        files: mark.files,
    };
    let quoted = matches!(item.meta["origin"]["kind"].as_str(), Some("mail" | "note"));
    let made = async {
        let answer = tokio::time::timeout(TIMEOUT, tidier.tidy(ctx, &job))
            .await
            .map_err(|_| AppError::unavailable("did not finish within 5 minutes"))??;
        let ids = answer.draft.references.iter();
        let ids = ids.filter(|r| r.r.trim().starts_with('#'));
        let ids = ids.filter_map(|r| parse_ref(&r.r).ok()).collect();
        let briefs = tasks::briefs(db, ids).await?;
        let titles = briefs.into_iter().map(|(id, (t, _))| (id, t)).collect();
        compose(&job, &answer, &Heads::of(ctx, quoted), &titles)
    }
    .await;
    let saved = match made {
        Ok((title, body)) => tidy::settle(db, id, title, body).await.map(drop),
        Err(e) => Err(e),
    };
    if let Err(e) = saved {
        tracing::warn!(task = %id, error = %e, "tidy task failed");
        tidy::fail(db, id, &scrubbed_line(e.text(), ERROR_MAX)).await?;
    }
    ctx.events.changed("tasks");
    Ok(())
}

/// 기다리는 할 일을 모두 정리하고 그 수를 돌려준다 (시험용).
#[cfg(any(test, feature = "testing"))]
pub async fn drain(ctx: &Arc<Ctx>, tidier: &dyn Tidier) -> AppResult<usize> {
    let ids = tidy::waiting(ctx.app_sqlite()?).await?;
    for id in &ids {
        one(ctx, tidier, id).await?;
    }
    Ok(ids.len())
}

/// 할 일이 바뀌었다는 이벤트까지 기다린다. 버스가 닫히면 `false`.
async fn woken(rx: &mut Receiver<ServerEvent>) -> bool {
    loop {
        match rx.recv().await {
            Ok(e) if e.kind == "changed" && e.data["scope"] == "tasks" => return true,
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return true,
            Err(RecvError::Closed) => return false,
        }
    }
}

/// 만들어지는 대로 정리한다. 앱이 꺼져 끊긴 것은 `meta.tidy` 에 남아 있어 다음에 켤 때 이어진다.
pub async fn work(ctx: Arc<Ctx>, tidier: Arc<dyn Tidier>) {
    let mut rx = ctx.events.subscribe();
    let mut jobs = JoinSet::new();
    // 도는 중이거나, 결과를 적지 못해 이번에는 다시 하지 않을 할 일
    let mut taken: HashMap<String, Option<tokio::task::Id>> = HashMap::new();
    loop {
        let waiting = match ctx.app_sqlite() {
            Ok(db) => tidy::waiting(db).await,
            Err(e) => Err(e),
        };
        let waiting = waiting.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "read tasks to tidy failed");
            Vec::new()
        });
        for id in waiting {
            if jobs.len() >= AT_ONCE {
                break;
            }
            if taken.contains_key(&id) {
                continue;
            }
            let (c, t, task) = (ctx.clone(), tidier.clone(), id.clone());
            let h = jobs.spawn(async move { one(&c, t.as_ref(), &task).await });
            taken.insert(id, Some(h.id()));
        }
        tokio::select! {
            Some(end) = jobs.join_next_with_id(), if !jobs.is_empty() => {
                let (job, error) = match end {
                    Ok((job, r)) => (job, r.err().map(|e| e.to_string())),
                    Err(e) => (e.id(), Some(e.to_string())),
                };
                let id = taken.iter().find(|(_, j)| **j == Some(job)).map(|(id, _)| id.clone());
                let Some(id) = id else { continue };
                match error {
                    None => {
                        taken.remove(&id);
                    }
                    Some(e) => {
                        tracing::warn!(task = %id, error = %e, "save tidied task failed");
                        taken.insert(id, None);
                    }
                }
            }
            on = woken(&mut rx) => if !on { return },
        }
    }
}

pub(crate) fn spawn(ctx: Arc<Ctx>) {
    if tting_task_manager_runtime::loops_disabled() {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(BOOT_WAIT).await;
        work(ctx, Arc::new(LiveTidier)).await;
    });
}

fn system(ctx: &Ctx, tools: &str) -> AppResult<String> {
    let skills = ctx.skills.get();
    skills.render(
        SKILL,
        "system",
        &tting_task_manager_skills::slots! {
            "today" => tting_task_manager_base::time::today_kst().to_string(),
            "language" => ctx.lang_label(),
            "tools" => skills.require_section(SKILL, tools)?,
        },
    )
}

/// 첨부의 사본을 모델이 도는 폴더에 둔다. 모델은 그 폴더 밖의 파일을 열지 못한다.
async fn copy_files(ctx: &Ctx, ids: &[String], dir: &Path) -> AppResult<Vec<Value>> {
    let mut out = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        let Ok(f) = files::get(ctx.app_sqlite()?, id).await else {
            continue;
        };
        let mut v = json!({"name": f.name, "type": f.mime});
        if f.size <= FILE_MAX {
            let to = format!("{}-{}", i + 1, f.name);
            if tokio::fs::copy(files::path_of(ctx, &f), dir.join(&to))
                .await
                .is_ok()
            {
                v["path"] = json!(to);
            }
        }
        out.push(v);
    }
    Ok(out)
}

#[async_trait]
impl Tidier for LiveTidier {
    async fn tidy(&self, ctx: &Arc<Ctx>, job: &Job) -> AppResult<Answer> {
        let cfg = ctx.config();
        let model = catalog::resolve(&cfg.models.batch);
        let dir = tempfile::tempdir().map_err(AppError::internal)?;
        let files = copy_files(ctx, &job.files, dir.path()).await?;
        let input = json!({
            "text": clip(&job.text, TEXT_MAX), "task": to_ref(&job.id), "files": files,
        })
        .to_string();
        if engine_of_model(&model) == Engine::Agy {
            // agy 는 도구를 골라 허락할 수 없어 글만 보고 쓴다
            let out = tting_task_manager_model::run_json(ModelCall {
                model: &model,
                system: &system(ctx, "no-tools")?,
                input: &input,
                schema: &TIDY,
                timeout: TIMEOUT,
                language: "",
            })
            .await?;
            return Ok(Answer {
                draft: serde_json::from_value(out.value)?,
                seen: String::new(),
            });
        }
        let (servers, tools) = jobs::read_servers(&cfg, &TOOLS, &[]);
        let mcp = dir.path().join("mcp.json");
        std::fs::write(&mcp, servers.to_string()).map_err(AppError::internal)?;
        let builtin = if files.is_empty() {
            "WebSearch"
        } else {
            "WebSearch,Read"
        };
        let mut cmd =
            tokio::process::Command::new(tting_task_manager_chat::cli_bin(Engine::Claude));
        tting_task_manager_platform::prepare_tokio_command(&mut cmd);
        // `--restricted`: 사용자의 권한 설정과 훅을 읽지 않고, 파일은 이 폴더 안의 것만 연다
        cmd.args(["-p", "--output-format", "stream-json", "--verbose"])
            .args(["--restricted", "--no-session-persistence"])
            .args(["--strict-mcp-config", "--mcp-config"])
            .arg(&mcp)
            .args(["--tools", builtin, "--allowedTools", &tools.join(",")])
            .args(["--permission-prompts", "none"])
            .args(["--system-prompt", &system(ctx, "tools")?])
            .args(["--json-schema", &TIDY.to_string()])
            .args(tting_task_manager_model::claude_model_args(&model, ""))
            .current_dir(dir.path())
            .env(
                "PATH",
                tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref()),
            )
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::unavailable(format!("claude CLI failed to start: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            // 시작하자마자 끝난 CLI 의 이유는 출력에 있다
            let _ = stdin.write_all(input.as_bytes()).await;
        }
        let out = child.wait_with_output().await.map_err(AppError::internal)?;
        read_stream(
            &String::from_utf8_lossy(&out.stdout),
            &String::from_utf8_lossy(&out.stderr),
        )
    }
}

/// 도구 결과 블록의 글. 실패한 도구는 자료를 돌려준 것이 아니다.
fn tool_text(block: &Value) -> Option<String> {
    if block["type"] != "tool_result" || block["is_error"] == true {
        return None;
    }
    let c = &block["content"];
    c.as_str().map(str::to_string).or_else(|| {
        let parts = c.as_array()?.iter().filter_map(|p| p["text"].as_str());
        Some(parts.collect::<Vec<_>>().join("\n"))
    })
}

/// `--output-format stream-json` 한 판: 마지막 `result` 의 답과, 도중에 도구가 돌려준 글.
fn read_stream(stdout: &str, stderr: &str) -> AppResult<Answer> {
    let mut seen = String::new();
    let mut result = None;
    for v in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        match v["type"].as_str() {
            Some("user") => {
                let blocks = v["message"]["content"].as_array().into_iter().flatten();
                for text in blocks.filter_map(tool_text) {
                    seen.push_str(&text);
                    seen.push('\n');
                }
            }
            Some("result") => result = Some(v),
            _ => {}
        }
    }
    let Some(v) = result else {
        let why = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        return Err(AppError::unavailable(clip(why.trim(), 500)));
    };
    if v["is_error"] == true {
        let why = v["result"]
            .as_str()
            .unwrap_or("the model reported an error");
        return Err(AppError::unavailable(clip(why, 500)));
    }
    let draft = serde_json::from_value(v["structured_output"].clone())
        .map_err(|_| AppError::unavailable("the model returned no structured output"))?;
    Ok(Answer { draft, seen })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_gives_the_answer_and_what_the_tools_returned() {
        let out = [
            r##"{"type":"system","subtype":"init"}"##,
            r##"{"type":"user","message":{"content":[{"type":"tool_result","content":[{"type":"text","text":"{\"ref\":\"#T1\"}"}]}]}}"##,
            r##"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"https://denied.test/x"}]}}"##,
            r##"{"type":"user","message":{"content":[{"type":"tool_result","content":"Links: https://a.test/doc"}]}}"##,
            r##"{"type":"result","is_error":false,"structured_output":{"title":"제목","references":[{"ref":"#T1"}]}}"##,
        ];
        let a = read_stream(&out.join("\n"), "").unwrap();
        assert_eq!(
            (a.draft.title.as_str(), a.draft.references.len()),
            ("제목", 1)
        );
        assert!(a.seen.contains("#T1") && a.seen.contains("https://a.test/doc"));
        assert!(!a.seen.contains("denied"));

        let bad = r##"{"type":"result","is_error":true,"result":"Not logged in"}"##;
        assert_eq!(read_stream(bad, "").unwrap_err().text(), "Not logged in");
        assert_eq!(read_stream("", "boom").unwrap_err().text(), "boom");
        let empty = r##"{"type":"result","is_error":false}"##;
        assert!(read_stream(empty, "").is_err());
    }

    #[test]
    fn only_reading_tools_are_allowed() {
        for t in TOOLS {
            let name = t.rsplit("__").next().unwrap();
            let reads = ["get_", "list_", "search_"]
                .iter()
                .any(|p| name.starts_with(p));
            assert!(
                reads || name == "WebSearch" || name == "tting-task-manager-memory",
                "{t}"
            );
        }
    }
}
