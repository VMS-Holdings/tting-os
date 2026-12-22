//! 대화가 만든 파일 (`chat_files`). 일반 대화 · 할 일 대화 · Run 의 대화가 쓴 파일을 도구 줄에서 찾아 대화 아래에 둔다.
//! 명령이 만든 파일은 명령이 끝날 때 찾는다(`command_files`). Run 은 작업 폴더의 git 변경에서 찾으므로 뺀다.
//! 코멘트를 다는 할 일의 결과물(`previews`, runs)은 여기서 가져간다.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::command_files::Ran;
use crate::store;

/// 파일을 쓰는 도구. 경로는 `input.file_path`, 입력이 크면 줄 글(`이름: 경로`)에만 남는다.
pub const WRITE_TOOLS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
const SKIP_DIRS: [&str; 4] = ["node_modules", ".git", "target", ".venv"];
const TEXT_MAX: u64 = 5 * 1024 * 1024;
const FILE_MAX: u64 = 64 * 1024 * 1024;
const LIST_MAX: usize = 200;
const CODE: [&str; 44] = [
    "py", "ts", "tsx", "js", "jsx", "mjs", "cjs", "rs", "go", "java", "kt", "swift", "c", "h",
    "cc", "cpp", "hpp", "cs", "rb", "php", "sh", "bash", "zsh", "sql", "css", "scss", "json",
    "jsonl", "yaml", "yml", "toml", "ini", "xml", "lua", "r", "scala", "dart", "vue", "svelte",
    "graphql", "proto", "tf", "ps1", "ipynb",
];

pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "md" | "markdown" | "txt" => "doc",
        "html" | "htm" => "html",
        "pdf" => "pdf",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "image",
        "docx" | "doc" | "pptx" | "ppt" | "xlsx" | "xls" | "key" | "pages" | "numbers" | "csv" => {
            "other"
        }
        e if CODE.contains(&e) => "code",
        _ => return None,
    })
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// 의존성 · 빌드 폴더 안의 파일은 만든 파일로 치지 않는다.
pub fn skipped(p: &Path) -> bool {
    p.components()
        .any(|c| SKIP_DIRS.iter().any(|s| c.as_os_str() == *s))
}

/// 도구가 새 파일을 만들었는가. 있던 파일을 덮어쓴 Write 는 결과 글이 다르다.
pub(crate) fn created_by(tool: &str, result: &str) -> bool {
    tool == "Write" && result.trim_start().starts_with("File created")
}

/// 스크립트 · 바깥 문서 · 이벤트 속성을 뺀 HTML.
pub fn strip_scripts(html: &str) -> String {
    static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<script\b.*?</script\s*>|<script\b[^>]*/?>").expect("re")
    });
    static EMBED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<iframe\b.*?</iframe\s*>|<object\b.*?</object\s*>|<embed\b.*?</embed\s*>|</?(iframe|object|embed)\b[^>]*>").expect("re")
    });
    static ON_ATTR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("re")
    });
    static JS_URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(href|src|action)\s*=\s*(["']?)\s*javascript:[^"'\s>]*"#).expect("re")
    });
    let s = SCRIPT.replace_all(html, "");
    let s = EMBED.replace_all(&s, "");
    let s = ON_ATTR.replace_all(&s, "");
    JS_URL.replace_all(&s, "$1=$2#").into_owned()
}

fn read_capped(p: &Path, max: u64) -> AppResult<Vec<u8>> {
    let gone = |e: std::io::Error| AppError::not_found(format!("output file {}: {e}", p.display()));
    // 적어 둔 뒤에 파이프나 장치로 바뀌었으면 읽기가 끝나지 않는다
    if !std::fs::metadata(p).map_err(gone)?.is_file() {
        return Err(AppError::not_found(format!("output file {}", p.display())));
    }
    let mut out = Vec::new();
    let file = std::fs::File::open(p).map_err(gone)?;
    file.take(max + 1).read_to_end(&mut out).map_err(gone)?;
    if out.len() as u64 > max {
        return Err(AppError::invalid("output file is too large to show"));
    }
    Ok(out)
}

pub fn read_text(p: &Path) -> AppResult<String> {
    Ok(String::from_utf8_lossy(&read_capped(p, TEXT_MAX)?).into_owned())
}

/// PDF · 그림을 화면이 바로 여는 `data:` 주소로.
pub fn data_url(p: &Path, kind: &str) -> AppResult<String> {
    if !matches!(kind, "pdf" | "image") {
        return Err(AppError::invalid(format!(
            "no file view for a {kind} output"
        )));
    }
    let b = read_capped(p, FILE_MAX)?;
    Ok(format!("data:{};base64,{}", mime_of(p), STANDARD.encode(b)))
}

/// 이름 · 크기 · 바뀐 때 (화면의 파일 줄이 같이 쓴다).
pub fn file_facts(path: &str) -> Value {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok().filter(|m| m.is_file());
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .map(|t| DateTime::<Utc>::from(t).to_rfc3339());
    json!({
        "path": path,
        "name": p.file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned()),
        "size": meta.as_ref().map(|m| m.len()),
        "mtime": mtime,
        "exists": meta.is_some(),
    })
}

#[derive(Debug, Clone)]
pub struct MadeFile {
    pub id: String,
    pub session_id: String,
    pub path: String,
    pub kind: String,
    pub created: bool,
    pub seq: Option<i64>,
    pub created_at: DateTime<Utc>,
}

const COLS: &str = "id, session_id, path, kind, created, seq, created_at";

impl MadeFile {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            session_id: r.get("session_id")?,
            path: r.get("path")?,
            kind: r.get("kind")?,
            created: r.get("created")?,
            seq: r.get("seq")?,
            created_at: r.time("created_at")?,
        })
    }

    fn view(&self, writing: bool) -> Value {
        let mut v = file_facts(&self.path);
        v["id"] = json!(self.id);
        v["session_id"] = json!(self.session_id);
        v["kind"] = json!(self.kind);
        v["created"] = json!(self.created);
        v["seq"] = json!(self.seq);
        v["writing"] = json!(writing);
        v["created_at"] = json!(self.created_at);
        v
    }
}

struct ToolRow {
    session: String,
    seq: i64,
    tool_id: Option<String>,
    path: String,
    done: bool,
    created: bool,
    input: Value,
}

/// 도구 줄의 경로: 입력의 `file_path`, 없으면 줄 글 `이름: 경로`.
pub(crate) fn tool_path(name: &str, text: Option<&str>, input: &Value) -> Option<String> {
    if let Some(p) = input["file_path"].as_str().filter(|p| !p.is_empty()) {
        return Some(p.to_owned());
    }
    let rest = text?.strip_prefix(name)?.strip_prefix(": ")?;
    Some(rest.trim().to_owned()).filter(|p| !p.is_empty())
}

fn tool_rows(c: &Connection, sessions: &[String], after: i64) -> AppResult<Vec<ToolRow>> {
    let rows: Vec<(String, i64, Option<String>, Value)> = all(
        c,
        "SELECT session_id, seq, text, meta -> '$.tool' AS tool
         FROM chat_messages
         WHERE role = 'tool' AND session_id IN (SELECT value FROM json_each(?1)) AND seq > ?2
           AND meta ->> '$.tool.name' IN (SELECT value FROM json_each(?3))
           AND COALESCE(meta ->> '$.tool.isError', 0) IN (0, 'false')
         ORDER BY session_id, seq",
        params![Json(sessions), after, Json(WRITE_TOOLS)],
        |r| {
            Ok((
                r.get("session_id")?,
                r.get("seq")?,
                r.get("text")?,
                r.json("tool")?,
            ))
        },
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|(session, seq, text, tool)| {
            let name = tool["name"].as_str()?;
            Some(ToolRow {
                path: tool_path(name, text.as_deref(), &tool["input"])?,
                session,
                seq,
                tool_id: tool["id"].as_str().map(str::to_owned),
                done: tool["done"].as_bool().unwrap_or(false),
                created: tool["created"].as_bool().unwrap_or(false),
                input: tool["input"].clone(),
            })
        })
        .collect())
}

pub struct Found {
    pub session_id: String,
    pub path: String,
    pub created: bool,
}

fn insert(
    tx: &Transaction<'_>,
    session: &str,
    path: &str,
    created: bool,
    seq: Option<i64>,
) -> AppResult<usize> {
    let p = Path::new(path);
    let Some(kind) = kind_of(p) else { return Ok(0) };
    // git 에서 찾은 것(순번 없음)은 작업 폴더 안 경로로 이미 걸렀다
    if !p.is_absolute() || (seq.is_some() && skipped(p)) || !p.is_file() {
        return Ok(0);
    }
    exec(
        tx,
        "INSERT INTO chat_files (id, session_id, path, kind, created, seq, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT (session_id, path) DO NOTHING",
        params![new_id(), session, path, kind, created, seq, Ms::now()],
    )
}

/// 방금 끝난 도구가 파일을 썼으면 넣는다.
pub(crate) async fn record(
    ctx: &Arc<Ctx>,
    session: &str,
    tool_id: &str,
    name: &str,
    created: bool,
) -> AppResult<()> {
    if !WRITE_TOOLS.contains(&name) {
        return Ok(());
    }
    let (session, tool_id, name) = (session.to_owned(), tool_id.to_owned(), name.to_owned());
    let n = ctx
        .app_sqlite()?
        .write(move |tx| {
            let row: Option<(i64, Option<String>, Option<Value>)> = first(
                tx,
                "SELECT seq, text, meta -> '$.tool.input' AS input FROM chat_messages
                 WHERE session_id = ?1 AND role = 'tool' AND meta ->> '$.tool.id' = ?2",
                [&session, &tool_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.json_opt("input")?)),
            )?;
            let Some((seq, text, input)) = row else {
                return Ok(0);
            };
            match tool_path(&name, text.as_deref(), &input.unwrap_or_default()) {
                Some(path) => insert(tx, &session, &path, created, Some(seq)),
                None => Ok(0),
            }
        })
        .await?;
    if n > 0 {
        ctx.events.changed("chat_files");
    }
    Ok(())
}

/// 끝난 명령이 만들거나 고친 파일을 찾아 넣는다. 이미 넣은 파일과, 그 사이 다른 대화가 쓴 파일은 뺀다.
pub(crate) async fn record_ran(
    ctx: &Arc<Ctx>,
    session: &str,
    tool_id: &str,
    ran: Ran,
    output: String,
    scan: bool,
) -> AppResult<()> {
    let since = Ms(DateTime::<Utc>::from(ran.since()));
    let found = tokio::task::spawn_blocking(move || ran.files(&output, scan))
        .await
        .map_err(AppError::internal)?;
    if found.is_empty() {
        return Ok(());
    }
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let (session, tool_id) = (session.to_owned(), tool_id.to_owned());
    let n = ctx
        .app_sqlite()?
        .write(move |tx| {
            let seq: Option<i64> = first(
                tx,
                "SELECT seq FROM chat_messages WHERE session_id = ?1 AND role = 'tool' AND meta ->> '$.tool.id' = ?2",
                [&session, &tool_id],
                |r| r.get(0),
            )?;
            let known: Vec<String> = all(
                tx,
                "SELECT path FROM chat_files WHERE session_id = ?1 OR created_at >= ?2",
                params![session, since],
                |r| r.get(0),
            )?;
            let mut known: HashSet<PathBuf> = known.iter().map(|p| real(Path::new(p))).collect();
            let mut n = 0;
            for (path, created) in found {
                if known.insert(real(&path)) {
                    n += insert(tx, &session, &path.to_string_lossy(), created, seq)?;
                }
            }
            Ok(n)
        })
        .await?;
    if n > 0 {
        ctx.events.changed("chat_files");
    }
    Ok(())
}

/// 돌려줄 파일. `Outputs` 는 할 일의 결과물이 되는 것: 있던 코드를 고친 것은 뺀다.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Want {
    All,
    Outputs,
}

/// 대화들이 쓴 파일을 도구 줄과 `found` 에서 찾아 넣고, 그 대화들의 파일을 새것부터 `LIST_MAX` 개 골라 쓴 순서로 돌려준다.
pub async fn sync(
    ctx: &Arc<Ctx>,
    sessions: Vec<String>,
    found: Vec<Found>,
    want: Want,
) -> AppResult<Vec<MadeFile>> {
    if sessions.is_empty() {
        return Ok(Vec::new());
    }
    let pool = ctx.app_sqlite()?;
    let key = sessions.clone();
    let (rows, known): (Vec<ToolRow>, HashSet<(String, String)>) = pool
        .read(move |c| {
            let known = all(
                c,
                "SELECT session_id, path FROM chat_files WHERE session_id IN (SELECT value FROM json_each(?1))",
                [Json(&key)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok((tool_rows(c, &key, 0)?, known.into_iter().collect()))
        })
        .await?;
    let mut fresh: HashMap<(String, String), (bool, Option<i64>)> = HashMap::new();
    for r in rows.into_iter().filter(|r| r.done) {
        let at = fresh
            .entry((r.session, r.path))
            .or_insert((false, Some(r.seq)));
        at.0 |= r.created;
    }
    for f in found {
        fresh
            .entry((f.session_id, f.path))
            .or_insert((false, None))
            .0 |= f.created;
    }
    fresh.retain(|k, _| !known.contains(k));
    if !fresh.is_empty() {
        let n = pool
            .write(move |tx| {
                let mut n = 0;
                for ((session, path), (created, seq)) in &fresh {
                    n += insert(tx, session, path, *created, *seq)?;
                }
                Ok(n)
            })
            .await?;
        if n > 0 {
            ctx.events.changed("chat_files");
        }
    }
    pool.read(move |c| {
        all(
            c,
            &format!(
                "SELECT * FROM (
                   SELECT {COLS} FROM chat_files
                   WHERE session_id IN (SELECT value FROM json_each(?1)) AND (?2 OR kind <> 'code' OR created)
                   ORDER BY created_at DESC, seq DESC, path LIMIT {LIST_MAX})
                 ORDER BY COALESCE(seq, 9223372036854775807), created_at, path"
            ),
            params![Json(&sessions), want == Want::All],
            MadeFile::from_row,
        )
    })
    .await
}

/// 대화마다 마지막에 만든 파일의 이름 (작업 현황의 결과물).
pub fn latest_names(c: &Connection, sessions: &[String]) -> AppResult<HashMap<String, String>> {
    let rows: Vec<(String, String)> = all(
        c,
        "SELECT session_id, path FROM chat_files WHERE session_id IN (SELECT value FROM json_each(?1))
         ORDER BY created_at, COALESCE(seq, 0)",
        [Json(sessions)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(rows
        .into_iter()
        .map(|(s, p)| {
            let name = Path::new(&p).file_name().unwrap_or_default();
            (s, name.to_string_lossy().into_owned())
        })
        .collect())
}

async fn list(ctx: &Arc<Ctx>, session: &str) -> AppResult<Value> {
    let files = sync(ctx, vec![session.to_owned()], Vec::new(), Want::All).await?;
    let key = session.to_owned();
    let busy = crate::engine::engine(ctx).is_busy(session);
    let writing: HashSet<String> = if busy {
        ctx.app_sqlite()?
            .read(move |c| tool_rows(c, &[key], 0))
            .await?
            .into_iter()
            .filter(|r| !r.done)
            .map(|r| r.path)
            .collect()
    } else {
        HashSet::new()
    };
    let items: Vec<Value> = files
        .iter()
        .map(|f| f.view(writing.contains(&f.path)))
        .collect();
    Ok(json!({ "items": items }))
}

async fn get(ctx: &Arc<Ctx>, id: &str) -> AppResult<MadeFile> {
    let id = id.to_owned();
    ctx.app_sqlite()?
        .read(move |c| {
            first(
                c,
                &format!("SELECT {COLS} FROM chat_files WHERE id = ?1"),
                [&id],
                MadeFile::from_row,
            )?
            .ok_or_else(|| AppError::not_found(format!("file {id}")))
        })
        .await
}

/// 도구가 써 넣은 글들. 저장한 입력이 잘렸으면 엔진의 기록에서 읽는다.
fn written(input: &Value) -> Vec<String> {
    let one = |v: &Value| v["new_string"].as_str().map(str::to_owned);
    match input["edits"].as_array() {
        Some(list) => list.iter().filter_map(one).collect(),
        None => one(input).into_iter().collect(),
    }
}

/// 써 넣은 글이 지금 파일의 몇째 줄인지 (1부터, 양 끝 포함). 겹치거나 이어지면 합친다.
fn changed_lines(text: &str, written: &[String]) -> Vec<[usize; 2]> {
    let line_at = |byte: usize| text[..byte].matches('\n').count() + 1;
    let mut out: Vec<[usize; 2]> = written
        .iter()
        .filter(|w| !w.trim().is_empty())
        .filter_map(|w| {
            let at = text.find(w.as_str())?;
            let end = at + w.trim_end_matches('\n').len();
            Some([line_at(at), line_at(end)])
        })
        .collect();
    out.sort_unstable();
    let mut merged: Vec<[usize; 2]> = Vec::with_capacity(out.len());
    for r in out {
        match merged.last_mut() {
            Some(last) if r[0] <= last[1] + 1 => last[1] = last[1].max(r[1]),
            _ => merged.push(r),
        }
    }
    merged
}

/// 마지막으로 한 말 뒤에 이 대화가 고친 줄.
async fn changed(ctx: &Arc<Ctx>, f: &MadeFile, text: &str) -> AppResult<Vec<[usize; 2]>> {
    let pool = ctx.app_sqlite()?;
    let session = f.session_id.clone();
    let rows = pool
        .read(move |c| {
            let asked: i64 = first(
                c,
                "SELECT COALESCE(max(seq), 0) FROM chat_messages WHERE session_id = ?1 AND role = 'user'",
                [&session],
                |r| r.get(0),
            )?
            .unwrap_or(0);
            tool_rows(c, &[session], asked)
        })
        .await?;
    let mine: Vec<ToolRow> = rows.into_iter().filter(|r| r.path == f.path).collect();
    let is_cut = |r: &ToolRow| r.input["cut"] == true;
    let cut: Vec<&str> = mine
        .iter()
        .filter(|r| is_cut(r))
        .filter_map(|r| r.tool_id.as_deref())
        .collect();
    let mut whole = if cut.is_empty() {
        HashMap::new()
    } else {
        let engine_session = store::get(pool, &f.session_id).await?.claude_session_id;
        crate::trace::inputs_of(&crate::trace::projects_dir(), &engine_session, &cut)
    };
    let mut new = Vec::new();
    for r in mine {
        let kept = r.tool_id.as_deref().and_then(|id| whole.remove(id));
        new.extend(written(&kept.unwrap_or(r.input)));
    }
    Ok(changed_lines(text, &new))
}

async fn content(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let f = get(ctx, id).await?;
    let path = PathBuf::from(&f.path);
    let mut v = json!({"file": f.view(false)});
    match f.kind.as_str() {
        "doc" => v["text"] = json!(read_text(&path)?),
        "code" => {
            let text = read_text(&path)?;
            v["changed"] = json!(changed(ctx, &f, &text).await?);
            v["text"] = json!(text);
        }
        "html" => {
            let raw = read_text(&path)?;
            v["html"] = json!(strip_scripts(&raw));
            v["text"] = json!(raw);
        }
        _ => {}
    }
    Ok(v)
}

#[derive(Deserialize)]
struct SessionArgs {
    session: String,
}
#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "chat.files", |c, a: SessionArgs| async move {
        list(&c, &a.session).await
    });
    r.handle(ctx, "chat.file", |c, a: IdArgs| async move {
        content(&c, &a.id).await
    });
    r.handle(ctx, "chat.file_data", |c, a: IdArgs| async move {
        let f = get(&c, &a.id).await?;
        Ok(json!({"url": data_url(Path::new(&f.path), &f.kind)?}))
    });
    r.handle(ctx, "chat.file_path", |c, a: IdArgs| async move {
        let f = get(&c, &a.id).await?;
        if !Path::new(&f.path).is_file() {
            return Err(AppError::not_found(format!("output file {}", f.path)));
        }
        Ok(json!({"path": f.path}))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_extension() {
        let k = |p: &str| kind_of(Path::new(p));
        assert_eq!(k("/a/b.MD"), Some("doc"));
        assert_eq!(k("/a/b.htm"), Some("html"));
        assert_eq!(k("/a/b.pdf"), Some("pdf"));
        assert_eq!(k("/a/b.svg"), Some("image"));
        assert_eq!(k("/a/b.xlsx"), Some("other"));
        assert_eq!(k("/a/b.rs"), Some("code"));
        assert_eq!(k("/a/Makefile"), None);
    }

    #[test]
    fn only_a_write_that_makes_a_file_counts_as_new() {
        assert!(created_by("Write", "File created successfully at: /a/b.py"));
        assert!(!created_by("Write", "The file /a/b.py has been updated"));
        assert!(!created_by("Edit", "File created successfully at: /a/b.py"));
    }

    #[test]
    fn changed_lines_are_found_in_the_file_as_it_is_now() {
        let text = "a\nb\nc\nd\ne\nf\n";
        let w = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(changed_lines(text, &w(&["b\nc", "d"])), vec![[2, 4]]);
        assert_eq!(changed_lines(text, &w(&["f\n", "a"])), vec![[1, 1], [6, 6]]);
        // 뒤에 다시 고쳐 사라진 글은 표시하지 않는다
        assert!(changed_lines(text, &w(&["zz", ""])).is_empty());
    }

    #[test]
    fn scripts_are_stripped_from_html() {
        let s = strip_scripts(
            r#"<p onclick="x()">a</p><script>1</script><iframe src="x"></iframe><a href="javascript:x">b</a>"#,
        );
        assert_eq!(s, r##"<p>a</p><a href="#">b</a>"##);
    }
}
