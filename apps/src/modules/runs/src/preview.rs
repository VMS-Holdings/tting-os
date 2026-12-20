//! 결과물(문서 · HTML · PDF · 그림) 미리 보기와 코멘트. Run 과 할 일 대화가 만든 파일을 모아 보이고, 코멘트를 그 Run · 할 일 대화로 보낸다.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::refs::{parse_ref, to_ref};
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Connection, Row, params};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first, scalar};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::slots;

use crate::model::{self, Run};
use crate::service::service;

const DOC_MAX: u64 = 5 * 1024 * 1024;
const FILE_MAX: u64 = 64 * 1024 * 1024;
const FOUND_MAX: usize = 200;
const SCAN_EVERY: Duration = Duration::from_secs(3);
const BODY_MAX: usize = 4000;
const NOTE_MAX: usize = 2000;
/// 파일을 쓰는 도구. 경로는 `input.file_path`, 입력이 크면 줄 글(`이름: 경로`)에만 남는다.
const WRITE_TOOLS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
const SKIP_DIRS: [&str; 4] = ["node_modules", ".git", "target", ".venv"];

pub(crate) fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "md" | "markdown" | "txt" => "doc",
        "html" | "htm" => "html",
        "pdf" => "pdf",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "image",
        "docx" | "doc" | "pptx" | "ppt" | "xlsx" | "xls" | "key" | "pages" | "numbers" | "csv" => {
            "other"
        }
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

// ---------- 결과물 ----------

#[derive(Debug, Clone)]
pub(crate) struct Preview {
    pub id: String,
    pub task_id: String,
    pub run_id: Option<String>,
    pub session_id: Option<String>,
    pub path: String,
    pub kind: String,
    pub origin: String,
    pub seq: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const P_COLS: &str =
    "id, task_id, run_id, session_id, path, kind, origin, seq, created_at, updated_at";

impl Preview {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            task_id: r.get("task_id")?,
            run_id: r.get("run_id")?,
            session_id: r.get("session_id")?,
            path: r.get("path")?,
            kind: r.get("kind")?,
            origin: r.get("origin")?,
            seq: r.get("seq")?,
            created_at: r.time("created_at")?,
            updated_at: r.time("updated_at")?,
        })
    }

    fn name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.clone())
    }

    pub(crate) fn to_json(&self) -> Value {
        let meta = std::fs::metadata(&self.path).ok().filter(|m| m.is_file());
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|t| DateTime::<Utc>::from(t).to_rfc3339());
        json!({
            "id": self.id,
            "task": to_ref(&self.task_id),
            "run_id": self.run_id,
            "session_id": self.session_id,
            "path": self.path,
            "name": self.name(),
            "kind": self.kind,
            "origin": self.origin,
            "size": meta.as_ref().map(|m| m.len()),
            "mtime": mtime,
            "exists": meta.is_some(),
            "seq": self.seq,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
    }
}

fn get_in(c: &Connection, id: &str) -> AppResult<Preview> {
    first(
        c,
        &format!("SELECT {P_COLS} FROM previews WHERE id = ?1"),
        [id],
        Preview::from_row,
    )?
    .ok_or_else(|| AppError::not_found(format!("output {id}")))
}

async fn get(ctx: &Arc<Ctx>, id: &str) -> AppResult<Preview> {
    let id = id.to_owned();
    ctx.app_sqlite()?.read(move |c| get_in(c, &id)).await
}

/// 결과물로 넣을 파일인지 본다: 절대 경로 · 있는 파일 · 아는 종류.
pub(crate) fn check_output(p: &str) -> AppResult<(PathBuf, &'static str)> {
    let path = PathBuf::from(p.trim());
    if !path.is_absolute() {
        return Err(AppError::invalid(format!(
            "output must be an absolute path: {p}"
        )));
    }
    if !path.is_file() {
        return Err(AppError::invalid(format!("output file not found: {p}")));
    }
    let kind = kind_of(&path).ok_or_else(|| {
        AppError::invalid(format!(
            "unsupported output type: {p} (doc · html · pdf · image · office files)"
        ))
    })?;
    Ok((path, kind))
}

pub(crate) struct Source<'a> {
    pub task_id: &'a str,
    pub run_id: Option<&'a str>,
    pub session_id: Option<&'a str>,
    pub seq: Option<i64>,
}

/// AI 가 넘긴 결과물을 넣는다. 같은 할 일에 같은 경로가 있으면 그 줄을 쓴다.
pub(crate) async fn hand(ctx: &Arc<Ctx>, src: Source<'_>, path: &str) -> AppResult<Preview> {
    let (path, kind) = check_output(path)?;
    let args = (
        new_id(),
        src.task_id.to_owned(),
        src.run_id.map(str::to_owned),
        src.session_id.map(str::to_owned),
        path.to_string_lossy().to_string(),
        kind,
        src.seq,
        Ms::now(),
    );
    let p = ctx
        .app_sqlite()?
        .write(move |tx| {
            let (id, task, run, session, path, kind, seq, now) = args;
            first(
                tx,
                &format!(
                    "INSERT INTO previews (id, task_id, run_id, session_id, path, kind, origin, seq, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'handed', ?7, ?8, ?8)
                     ON CONFLICT (task_id, path) DO UPDATE SET origin = 'handed', updated_at = excluded.updated_at,
                       run_id = COALESCE(previews.run_id, excluded.run_id),
                       session_id = COALESCE(previews.session_id, excluded.session_id),
                       seq = COALESCE(previews.seq, excluded.seq)
                     RETURNING {P_COLS}"
                ),
                params![id, task, run, session, path, kind, seq, now],
                Preview::from_row,
            )?
            .ok_or_else(|| AppError::internal("insert returned no row"))
        })
        .await?;
    ctx.events.changed("previews");
    Ok(p)
}

/// 세션의 마지막 메시지 순번 (결과물 카드를 그 답 아래에 그린다).
pub(crate) async fn last_seq(ctx: &Arc<Ctx>, session: Option<&str>) -> AppResult<Option<i64>> {
    let Some(s) = session.map(str::to_owned) else {
        return Ok(None);
    };
    ctx.app_sqlite()?
        .read(move |c| {
            scalar(
                c,
                "SELECT max(seq) FROM chat_messages WHERE session_id = ?1",
                [&s],
            )
        })
        .await
}

// ---------- 찾기 ----------

struct Found {
    path: String,
    kind: &'static str,
    run_id: Option<String>,
    session_id: Option<String>,
    seq: Option<i64>,
}

static SCANNED: LazyLock<Mutex<HashMap<String, Instant>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn due(task_id: &str) -> bool {
    let mut m = SCANNED.lock().expect("scan lock");
    let now = Instant::now();
    match m.get(task_id) {
        Some(at) if now.duration_since(*at) < SCAN_EVERY => false,
        _ => {
            m.insert(task_id.to_owned(), now);
            true
        }
    }
}

fn skipped(p: &Path) -> bool {
    p.components()
        .any(|c| SKIP_DIRS.iter().any(|s| c.as_os_str() == *s))
}

/// 도구 줄의 경로: 입력의 `file_path`, 없으면 줄 글 `이름: 경로`.
fn tool_path(name: &str, text: Option<&str>, input_path: Option<&str>) -> Option<String> {
    if let Some(p) = input_path.filter(|p| !p.is_empty()) {
        return Some(p.to_owned());
    }
    let rest = text?.strip_prefix(name)?.strip_prefix(": ")?;
    Some(rest.trim().to_owned()).filter(|p| !p.is_empty())
}

type ToolRow = (String, i64, String, Option<String>, Option<String>);

fn tool_rows(c: &Connection, sessions: &[String]) -> AppResult<Vec<ToolRow>> {
    all(
        c,
        "SELECT session_id, seq, meta ->> '$.tool.name', text, meta ->> '$.tool.input.file_path'
         FROM chat_messages
         WHERE role = 'tool' AND session_id IN (SELECT value FROM json_each(?1))
           AND meta ->> '$.tool.name' IN ('Write', 'Edit', 'MultiEdit', 'NotebookEdit')
           AND COALESCE(meta ->> '$.tool.isError', 0) IN (0, 'false')
         ORDER BY seq",
        [Json(sessions)],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )
}

async fn git_changed(ctx: &Arc<Ctx>, run: &Run, wt: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok((true, st)) = crate::workspace::git(
        wt,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .await
    {
        let mut parts = st.split('\0');
        while let Some(e) = parts.next() {
            if e.len() < 4 {
                continue;
            }
            let (code, rel) = e.split_at(3);
            if code.starts_with('R') || code.starts_with('C') {
                parts.next();
            }
            if !code.contains('D') {
                out.push(wt.join(rel));
            }
        }
    }
    let cfg = ctx.config();
    if let Some((w, p)) = run.project.as_deref().and_then(|r| cfg.project(r)) {
        let main = ctx.paths.project_git_main(&w.name, &p.name);
        let base = crate::workspace::default_branch(&main, p).await;
        for from in [format!("origin/{base}"), base] {
            let range = format!("{from}...HEAD");
            if let Ok((true, diff)) =
                crate::workspace::git(wt, &["diff", "--name-only", "--no-renames", &range]).await
            {
                out.extend(diff.lines().filter(|l| !l.is_empty()).map(|l| wt.join(l)));
                break;
            }
        }
    }
    out
}

/// 그 할 일의 세션들이 쓴 파일과 Run 작업 폴더의 git 변경을 결과물로 넣는다. 새로 넣은 것이 있으면 알린다.
pub(crate) async fn scan(ctx: &Arc<Ctx>, task_id: &str) -> AppResult<()> {
    if !due(task_id) {
        return Ok(());
    }
    let pool = ctx.app_sqlite()?;
    let runs = model::list(
        pool,
        &model::ListFilter {
            task: Some(task_id.to_owned()),
            state: None,
            limit: Some(500),
        },
    )
    .await?;
    let run_of: HashMap<String, String> = runs
        .iter()
        .filter_map(|r| Some((r.session_id.clone()?, r.id.clone())))
        .collect();
    let rooms = tting_task_manager_chat::store::list(
        pool,
        &tting_task_manager_chat::store::RoomFilter {
            task: Some(task_id.to_owned()),
            kind: Some("all".into()),
            limit: Some(200),
            ..Default::default()
        },
    )
    .await?;
    let mut sessions: Vec<String> = rooms.into_iter().map(|s| s.id).collect();
    sessions.extend(run_of.keys().cloned());
    sessions.sort();
    sessions.dedup();

    let mut found: Vec<Found> = Vec::new();
    let rows = pool.read(move |c| tool_rows(c, &sessions)).await?;
    for (sid, seq, name, text, input) in rows {
        if !WRITE_TOOLS.contains(&name.as_str()) {
            continue;
        }
        let Some(p) = tool_path(&name, text.as_deref(), input.as_deref()) else {
            continue;
        };
        let path = PathBuf::from(&p);
        let Some(kind) = kind_of(&path) else { continue };
        if !path.is_absolute() || skipped(&path) || !path.is_file() {
            continue;
        }
        let run_id = run_of.get(&sid).cloned();
        found.push(Found {
            path: p,
            kind,
            session_id: run_id.is_none().then_some(sid),
            run_id,
            seq: Some(seq),
        });
    }
    for r in &runs {
        let Some(wt) = r.worktree.as_deref().map(PathBuf::from) else {
            continue;
        };
        if !wt.join(".git").exists() {
            continue;
        }
        for path in git_changed(ctx, r, &wt).await {
            let Some(kind) = kind_of(&path) else { continue };
            if skipped(path.strip_prefix(&wt).unwrap_or(&path)) || !path.is_file() {
                continue;
            }
            found.push(Found {
                path: path.to_string_lossy().to_string(),
                kind,
                run_id: Some(r.id.clone()),
                session_id: None,
                seq: None,
            });
        }
    }
    let mut seen = HashSet::new();
    found.retain(|f| seen.insert(f.path.clone()));
    found.truncate(FOUND_MAX);
    if found.is_empty() {
        return Ok(());
    }
    let task = task_id.to_owned();
    let added = pool
        .write(move |tx| {
            let now = Ms::now();
            let mut n = 0;
            for f in &found {
                n += exec(
                    tx,
                    "INSERT OR IGNORE INTO previews (id, task_id, run_id, session_id, path, kind, origin, seq, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'found', ?7, ?8, ?8)",
                    params![new_id(), task, f.run_id, f.session_id, f.path, f.kind, f.seq, now],
                )?;
            }
            Ok(n)
        })
        .await?;
    if added > 0 {
        ctx.events.changed("previews");
    }
    Ok(())
}

pub(crate) async fn list(ctx: &Arc<Ctx>, task: &str) -> AppResult<Value> {
    let task_id = parse_ref(task)?;
    scan(ctx, &task_id).await?;
    let items = ctx
        .app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {P_COLS} FROM previews WHERE task_id = ?1 ORDER BY created_at, id"
                ),
                [&task_id],
                Preview::from_row,
            )
        })
        .await?;
    Ok(json!({"items": items.iter().map(Preview::to_json).collect::<Vec<_>>()}))
}

fn addressed_in(html: &str) -> Vec<String> {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"data-addressed\s*=\s*["']([^"']+)["']"#).expect("re")
    });
    let mut out: Vec<String> = RE
        .captures_iter(html)
        .flat_map(|c| {
            c[1].split([' ', ','])
                .filter(|s| s.starts_with('c') && s[1..].parse::<u32>().is_ok())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    out.dedup();
    out
}

fn read_capped(p: &Path, max: u64) -> AppResult<Vec<u8>> {
    let meta = std::fs::metadata(p)
        .map_err(|e| AppError::not_found(format!("output file {}: {e}", p.display())))?;
    if meta.len() > max {
        return Err(AppError::invalid(format!(
            "output file is too large to show ({} bytes)",
            meta.len()
        )));
    }
    std::fs::read(p).map_err(|e| AppError::not_found(format!("output file {}: {e}", p.display())))
}

pub(crate) async fn content(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let p = get(ctx, id).await?;
    let path = PathBuf::from(&p.path);
    let mut v = json!({"preview": p.to_json()});
    match p.kind.as_str() {
        "doc" => {
            let b = read_capped(&path, DOC_MAX)?;
            v["text"] = json!(String::from_utf8_lossy(&b));
        }
        "html" => {
            let b = read_capped(&path, DOC_MAX)?;
            let raw = String::from_utf8_lossy(&b);
            v["addressed"] = json!(addressed_in(&raw));
            v["html"] = json!(crate::rules::strip_scripts(&raw));
        }
        _ => {}
    }
    Ok(v)
}

pub(crate) async fn file(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let p = get(ctx, id).await?;
    if !matches!(p.kind.as_str(), "pdf" | "image") {
        return Err(AppError::invalid(format!(
            "no file view for a {} output",
            p.kind
        )));
    }
    let path = PathBuf::from(&p.path);
    let b = read_capped(&path, FILE_MAX)?;
    Ok(json!({"url": format!("data:{};base64,{}", mime_of(&path), STANDARD.encode(b))}))
}

pub(crate) async fn path(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let p = get(ctx, id).await?;
    if !Path::new(&p.path).is_file() {
        return Err(AppError::not_found(format!("output file {}", p.path)));
    }
    Ok(json!({"path": p.path}))
}

// ---------- 코멘트 ----------

#[derive(Debug, Clone)]
pub(crate) struct Comment {
    pub id: String,
    pub task_id: String,
    pub n: i64,
    pub preview_id: Option<String>,
    pub run_id: Option<String>,
    pub anchor: Option<String>,
    pub quote: Option<String>,
    pub page: Option<i64>,
    pub rect: Option<Vec<f64>>,
    pub mark: Option<String>,
    pub body: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub sent_to: Option<String>,
    pub answer_state: Option<String>,
    pub answer: Option<String>,
    pub answered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const C_COLS: &str = "id, task_id, n, preview_id, run_id, anchor, quote, page, rect, mark, body, sent_at, sent_to, answer_state, answer, answered_at, created_at";

impl Comment {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            task_id: r.get("task_id")?,
            n: r.get("n")?,
            preview_id: r.get("preview_id")?,
            run_id: r.get("run_id")?,
            anchor: r.get("anchor")?,
            quote: r.get("quote")?,
            page: r.get("page")?,
            rect: r.json_opt("rect")?,
            mark: r.get("mark")?,
            body: r.get("body")?,
            sent_at: r.time_opt("sent_at")?,
            sent_to: r.get("sent_to")?,
            answer_state: r.get("answer_state")?,
            answer: r.get("answer")?,
            answered_at: r.time_opt("answered_at")?,
            created_at: r.time("created_at")?,
        })
    }

    fn to_json(&self, addressed: bool) -> Value {
        json!({
            "id": self.id,
            "n": self.n,
            "task": to_ref(&self.task_id),
            "preview_id": self.preview_id,
            "run_id": self.run_id,
            "anchor": self.anchor,
            "quote": self.quote,
            "page": self.page,
            "rect": self.rect,
            "mark": self.mark,
            "body": self.body,
            "sent_at": self.sent_at,
            "sent_to": self.sent_to,
            "answer_state": self.answer_state,
            "answer": self.answer,
            "answered_at": self.answered_at,
            "addressed": addressed,
            "created_at": self.created_at,
        })
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct CommentsArgs {
    pub task: Option<String>,
    pub preview: Option<String>,
    pub run: Option<String>,
}

pub(crate) async fn comments_of(ctx: &Arc<Ctx>, a: &CommentsArgs) -> AppResult<Vec<Comment>> {
    let (sql, key) = if let Some(t) = &a.task {
        ("task_id = ?1", parse_ref(t)?)
    } else if let Some(p) = &a.preview {
        ("preview_id = ?1", p.clone())
    } else if let Some(r) = &a.run {
        (
            "(run_id = ?1 OR preview_id IN (SELECT id FROM previews WHERE run_id = ?1))",
            r.clone(),
        )
    } else {
        return Err(AppError::invalid("task, preview or run is required"));
    };
    ctx.app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!("SELECT {C_COLS} FROM preview_comments WHERE {sql} ORDER BY n"),
                [&key],
                Comment::from_row,
            )
        })
        .await
}

/// 코멘트 목록. 옛 HTML 시안의 `data-addressed="c{n}"` 도 반영으로 본다.
pub(crate) async fn comments(ctx: &Arc<Ctx>, a: &CommentsArgs) -> AppResult<Value> {
    let items = comments_of(ctx, a).await?;
    let ids: HashSet<String> = items.iter().filter_map(|c| c.preview_id.clone()).collect();
    let mut addressed: HashSet<(String, String)> = HashSet::new();
    for id in ids {
        let Ok(p) = get(ctx, &id).await else { continue };
        if p.kind != "html" {
            continue;
        }
        if let Ok(b) = read_capped(Path::new(&p.path), DOC_MAX) {
            for c in addressed_in(&String::from_utf8_lossy(&b)) {
                addressed.insert((id.clone(), c));
            }
        }
    }
    let out: Vec<Value> = items
        .iter()
        .map(|c| {
            let hit = c
                .preview_id
                .as_ref()
                .is_some_and(|p| addressed.contains(&(p.clone(), format!("c{}", c.n))));
            c.to_json(hit)
        })
        .collect();
    Ok(json!({"items": out}))
}

#[derive(Debug, Deserialize)]
pub(crate) struct AddArgs {
    pub preview: Option<String>,
    pub run: Option<String>,
    pub anchor: Option<String>,
    pub quote: Option<String>,
    pub page: Option<i64>,
    pub rect: Option<Vec<f64>>,
    pub mark: Option<String>,
    pub body: String,
}

fn clean(s: Option<&str>, max: usize) -> Option<String> {
    s.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(max).collect())
}

fn check_rect(r: Option<Vec<f64>>) -> AppResult<Option<Vec<f64>>> {
    let Some(r) = r else { return Ok(None) };
    if r.len() != 4 || r.iter().any(|v| !v.is_finite()) {
        return Err(AppError::invalid(
            "rect must be [x, y, w, h] between 0 and 1",
        ));
    }
    Ok(Some(
        r.iter()
            .map(|v| (v.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0)
            .collect(),
    ))
}

/// 옛 `{ run }` 코멘트: 그 Run 의 시안 HTML 결과물.
async fn preview_of_run(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Preview> {
    let run = model::get(ctx.app_sqlite()?, run_id).await?;
    if let Some(p) = run.preview.as_deref().filter(|p| !p.is_empty()) {
        return hand(
            ctx,
            Source {
                task_id: &run.task_id,
                run_id: Some(&run.id),
                session_id: None,
                seq: None,
            },
            p,
        )
        .await;
    }
    let id = run.id.clone();
    ctx.app_sqlite()?
        .read(move |c| {
            first(
                c,
                &format!("SELECT {P_COLS} FROM previews WHERE run_id = ?1 AND kind = 'html' ORDER BY created_at LIMIT 1"),
                [&id],
                Preview::from_row,
            )
        })
        .await?
        .ok_or_else(|| AppError::not_found("this run has no preview"))
}

pub(crate) async fn add(ctx: &Arc<Ctx>, a: AddArgs) -> AppResult<Value> {
    let body = a.body.trim();
    if body.is_empty() {
        return Err(AppError::invalid("comment is empty"));
    }
    let p = match (&a.preview, &a.run) {
        (Some(id), _) => get(ctx, id).await?,
        (None, Some(run)) => preview_of_run(ctx, run).await?,
        _ => return Err(AppError::invalid("preview is required")),
    };
    let mark = a.mark.filter(|m| !m.is_empty());
    if let Some(m) = &mark
        && !["pin", "rect", "text"].contains(&m.as_str())
    {
        return Err(AppError::invalid(format!("unknown mark: {m}")));
    }
    if a.page.is_some_and(|n| n < 1) {
        return Err(AppError::invalid("page starts at 1"));
    }
    let args = (
        p,
        clean(a.anchor.as_deref(), 500),
        clean(a.quote.as_deref(), 500),
        a.page,
        check_rect(a.rect)?,
        mark,
        tting_task_manager_scrub::scrub(&body.chars().take(BODY_MAX).collect::<String>()),
    );
    let c = ctx
        .app_sqlite()?
        .write(move |tx| {
            let (p, anchor, quote, page, rect, mark, body) = args;
            first(
                tx,
                &format!(
                    "INSERT INTO preview_comments (id, task_id, n, preview_id, run_id, anchor, quote, page, rect, mark, body, created_at)
                     VALUES (?1, ?2, (SELECT COALESCE(max(n),0)+1 FROM preview_comments WHERE task_id = ?2), ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     RETURNING {C_COLS}"
                ),
                params![new_id(), p.task_id, p.id, p.run_id, anchor, quote, page, rect.map(Json), mark, body, Ms::now()],
                Comment::from_row,
            )?
            .ok_or_else(|| AppError::internal("insert returned no row"))
        })
        .await?;
    ctx.events.changed("previews");
    Ok(c.to_json(false))
}

async fn unsent_one(ctx: &Arc<Ctx>, id: &str) -> AppResult<Comment> {
    let id = id.to_owned();
    let c = ctx
        .app_sqlite()?
        .read(move |c| {
            first(
                c,
                &format!("SELECT {C_COLS} FROM preview_comments WHERE id = ?1"),
                [&id],
                Comment::from_row,
            )
        })
        .await?
        .ok_or_else(|| AppError::not_found("comment"))?;
    if c.sent_at.is_some() {
        return Err(AppError::conflict("a sent comment cannot change"));
    }
    Ok(c)
}

pub(crate) async fn edit(ctx: &Arc<Ctx>, id: &str, body: &str) -> AppResult<Value> {
    let c = unsent_one(ctx, id).await?;
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::invalid("comment is empty"));
    }
    let args = (
        c.id.clone(),
        tting_task_manager_scrub::scrub(&body.chars().take(BODY_MAX).collect::<String>()),
    );
    let c = ctx
        .app_sqlite()?
        .write(move |tx| {
            first(
                tx,
                &format!("UPDATE preview_comments SET body = ?2 WHERE id = ?1 AND sent_at IS NULL RETURNING {C_COLS}"),
                params![args.0, args.1],
                Comment::from_row,
            )?
            .ok_or_else(|| AppError::conflict("a sent comment cannot change"))
        })
        .await?;
    ctx.events.changed("previews");
    Ok(c.to_json(false))
}

pub(crate) async fn remove(ctx: &Arc<Ctx>, id: &str) -> AppResult<Value> {
    let c = unsent_one(ctx, id).await?;
    ctx.app_sqlite()?
        .write(move |tx| {
            exec(
                tx,
                "DELETE FROM preview_comments WHERE id = ?1 AND sent_at IS NULL",
                [&c.id],
            )
        })
        .await?;
    ctx.events.changed("previews");
    Ok(json!({"ok": true}))
}

// ---------- 보내기 ----------

#[derive(Debug, Deserialize)]
pub(crate) struct Shot {
    pub comment: String,
    pub file: String,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SendArgs {
    pub task: Option<String>,
    /// 옛 형태: 그 Run 의 보내기 전 코멘트를 그 Run 에
    pub run: Option<String>,
    pub to: Option<String>,
    pub ids: Option<Vec<String>>,
    pub text: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub shots: Vec<Shot>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Dest {
    Run(String),
    Chat,
}

fn round2(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// 사람이 읽는 코멘트 위치 (영어): `p2 region (x, y, w, h)` · `"quote"` · `L12` · `[data-anchor="x"]`.
fn target(c: &Comment, kind: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(p) = c.page {
        parts.push(format!("p{p}"));
    }
    if let Some(a) = &c.anchor {
        let css = a.chars().any(|ch| " >.#:[".contains(ch));
        parts.push(if kind == "doc" {
            a.clone()
        } else if css {
            format!("element `{a}`")
        } else {
            format!("[data-anchor=\"{a}\"]")
        });
    }
    if let Some(r) = &c.rect {
        let at = |i: usize| round2(r.get(i).copied().unwrap_or(0.0));
        parts.push(match c.mark.as_deref() {
            Some("text") => format!("text on image at ({}, {})", at(0), at(1)),
            Some("pin") => format!("point ({}, {})", at(0), at(1)),
            _ => format!("region ({}, {}, {}, {})", at(0), at(1), at(2), at(3)),
        });
    }
    if let Some(q) = &c.quote {
        parts.push(format!("\"{q}\""));
    }
    parts.join(" ")
}

async fn previews_of(ctx: &Arc<Ctx>, task_id: &str) -> AppResult<HashMap<String, Preview>> {
    let task = task_id.to_owned();
    let rows = ctx
        .app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!("SELECT {P_COLS} FROM previews WHERE task_id = ?1"),
                [&task],
                Preview::from_row,
            )
        })
        .await?;
    Ok(rows.into_iter().map(|p| (p.id.clone(), p)).collect())
}

pub(crate) async fn send(ctx: &Arc<Ctx>, a: SendArgs) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let (task_id, to, legacy_run) = match (&a.task, &a.run) {
        (Some(t), _) => (
            parse_ref(t)?,
            a.to.clone().unwrap_or_else(|| "maker".into()),
            None,
        ),
        (None, Some(r)) => {
            let run = model::get(pool, r).await?;
            (run.task_id.clone(), format!("run:{}", run.id), Some(run.id))
        }
        _ => return Err(AppError::invalid("task is required")),
    };
    let mut unsent: Vec<Comment> = comments_of(
        ctx,
        &CommentsArgs {
            task: Some(task_id.clone()),
            ..Default::default()
        },
    )
    .await?
    .into_iter()
    .filter(|c| c.sent_at.is_none())
    .collect();
    let previews = previews_of(ctx, &task_id).await?;
    if let Some(r) = &legacy_run {
        unsent.retain(|c| {
            c.run_id.as_ref() == Some(r)
                || c.preview_id
                    .as_ref()
                    .and_then(|p| previews.get(p))
                    .is_some_and(|p| p.run_id.as_ref() == Some(r))
        });
    }
    if let Some(ids) = &a.ids {
        let want: HashSet<&String> = ids.iter().collect();
        unsent.retain(|c| want.contains(&c.id));
        if unsent.len() != want.len() {
            return Err(AppError::invalid(
                "some comments are not unsent comments of this task",
            ));
        }
    }
    if unsent.is_empty() {
        return Err(AppError::invalid("no comments to send"));
    }
    let fixed = match to.as_str() {
        "maker" => None,
        "chat" => Some(Dest::Chat),
        t => {
            let id = t
                .strip_prefix("run:")
                .ok_or_else(|| AppError::invalid(format!("unknown destination: {t}")))?;
            let run = model::get(pool, id).await?;
            if run.task_id != task_id {
                return Err(AppError::invalid("that run belongs to another task"));
            }
            Some(Dest::Run(run.id))
        }
    };
    let mut groups: BTreeMap<Dest, Vec<Comment>> = BTreeMap::new();
    for c in unsent {
        let made_by = c
            .preview_id
            .as_ref()
            .and_then(|p| previews.get(p))
            .and_then(|p| p.run_id.clone())
            .or_else(|| c.run_id.clone());
        let d = fixed.clone().unwrap_or(match made_by {
            Some(r) => Dest::Run(r),
            None => Dest::Chat,
        });
        groups.entry(d).or_default().push(c);
    }
    if !a.files.is_empty() && groups.len() > 1 {
        return Err(AppError::invalid(
            "attachments go with comments to one destination only",
        ));
    }
    let said = a
        .text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let shots: HashMap<&str, &str> = a
        .shots
        .iter()
        .map(|s| (s.comment.as_str(), s.file.as_str()))
        .collect();
    let mut sent = 0;
    let mut dests = Vec::new();
    for (dest, list) in groups {
        let mut lines: Vec<String> = Vec::new();
        let mut meta_items: Vec<Value> = Vec::new();
        let mut files: Vec<String> = if dests.is_empty() {
            a.files.clone()
        } else {
            Vec::new()
        };
        // 파일은 그 안의 가장 앞 번호 순서로: 받는 쪽이 c1, c2 … 순서대로 읽는다
        let mut list = list;
        list.sort_by_key(|c| c.n);
        let mut by_file: Vec<(String, Vec<&Comment>)> = Vec::new();
        for c in &list {
            let key = c
                .preview_id
                .as_ref()
                .and_then(|p| previews.get(p))
                .map(|p| p.path.clone())
                .unwrap_or_else(|| "(file unknown)".into());
            match by_file.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(c),
                None => by_file.push((key, vec![c])),
            }
        }
        for (path, cs) in &by_file {
            lines.push(path.clone());
            let kind = cs
                .first()
                .and_then(|c| c.preview_id.as_ref())
                .and_then(|p| previews.get(p))
                .map(|p| p.kind.as_str())
                .unwrap_or("other");
            for c in cs {
                let mut t = target(c, kind);
                if let Some(f) = shots.get(c.id.as_str()) {
                    files.push((*f).to_owned());
                    t.push_str(" [image attached]");
                }
                lines.push(if t.is_empty() {
                    format!("- c{}: {}", c.n, c.body)
                } else {
                    format!("- c{} {}: {}", c.n, t, c.body)
                });
                let name = Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                meta_items.push(json!({"n": c.n, "file": name, "target": t, "body": c.body}));
            }
        }
        let skill = match dest {
            Dest::Run(_) => "delegated-runs/preview-comments-message",
            Dest::Chat => "app-sessions/preview-comments-message",
        };
        let msg = ctx.skills.get().render(
            skill,
            "message",
            &slots! {"comments" => lines.join("\n"), "said" => said.clone()},
        )?;
        let mut meta = json!({"comments": meta_items, "said": said});
        let to_key = match &dest {
            Dest::Run(r) => {
                service(ctx).reply_meta(r, &msg, &files, meta).await?;
                format!("run:{r}")
            }
            Dest::Chat => {
                let s = tting_task_manager_chat::create_room(
                    ctx,
                    Some(&to_ref(&task_id)),
                    None,
                    None,
                    None,
                )
                .await?;
                meta["task"] = json!(to_ref(&task_id));
                service(ctx)
                    .driver()
                    .send_with(&s.id, &msg, meta, &files)
                    .await?;
                format!("chat:{}", s.id)
            }
        };
        let ids: Vec<String> = list.iter().map(|c| c.id.clone()).collect();
        sent += ids.len();
        let args = (Json(ids), to_key.clone(), Ms::now());
        pool.write(move |tx| {
            exec(
                tx,
                "UPDATE preview_comments SET sent_at = ?3, sent_to = ?2 WHERE id IN (SELECT value FROM json_each(?1))",
                args,
            )
        })
        .await?;
        dests.push(to_key);
    }
    ctx.events.changed("previews");
    Ok(json!({"sent": sent, "to": dests}))
}

// ---------- AI 의 답 ----------

#[derive(Debug, Deserialize)]
pub(crate) struct Answer {
    pub n: i64,
    pub state: String,
    pub note: String,
}

/// 세션이 일하는 할 일: 그 세션의 할 일, 아니면 그 세션을 쓰는 Run 의 할 일.
pub(crate) async fn task_of_session(ctx: &Arc<Ctx>, session: &str) -> AppResult<Option<String>> {
    let pool = ctx.app_sqlite()?;
    if let Ok(s) = tting_task_manager_chat::store::get(pool, session).await
        && let Some(t) = s.task_id
    {
        return Ok(Some(t));
    }
    let sid = session.to_owned();
    pool.read(move |c| {
        scalar(
            c,
            "SELECT task_id FROM runs WHERE session_id = ?1 ORDER BY started_at DESC LIMIT 1",
            [&sid],
        )
    })
    .await
    .or(Ok(None))
}

pub(crate) async fn run_of_session(ctx: &Arc<Ctx>, session: &str) -> AppResult<Option<String>> {
    let sid = session.to_owned();
    ctx.app_sqlite()?
        .read(move |c| {
            first(
                c,
                "SELECT id FROM runs WHERE session_id = ?1 ORDER BY started_at DESC LIMIT 1",
                [&sid],
                |r| r.get::<_, String>(0),
            )
        })
        .await
}

pub(crate) async fn answer(ctx: &Arc<Ctx>, task_id: &str, items: Vec<Answer>) -> AppResult<Value> {
    if items.is_empty() {
        return Err(AppError::invalid("items is empty"));
    }
    for i in &items {
        if !["addressed", "declined"].contains(&i.state.as_str()) {
            return Err(AppError::invalid(format!(
                "state must be addressed or declined: {}",
                i.state
            )));
        }
        if i.note.trim().is_empty() {
            return Err(AppError::invalid(format!("c{}: note is empty", i.n)));
        }
    }
    let task = task_id.to_owned();
    let rows: Vec<(i64, String, String)> = items
        .into_iter()
        .map(|i| {
            (
                i.n,
                i.state,
                tting_task_manager_scrub::scrub(
                    &i.note.trim().chars().take(NOTE_MAX).collect::<String>(),
                ),
            )
        })
        .collect();
    let (done, missing) = ctx
        .app_sqlite()?
        .write(move |tx| {
            let now = Ms::now();
            let mut done = Vec::new();
            let mut missing = Vec::new();
            for (n, state, note) in &rows {
                let k = exec(
                    tx,
                    "UPDATE preview_comments SET answer_state = ?3, answer = ?4, answered_at = ?5 WHERE task_id = ?1 AND n = ?2",
                    params![task, n, state, note, now],
                )?;
                if k > 0 {
                    done.push(*n);
                } else {
                    missing.push(*n);
                }
            }
            Ok((done, missing))
        })
        .await?;
    if done.is_empty() {
        return Err(AppError::not_found(format!(
            "no such comments in this task: {missing:?}"
        )));
    }
    ctx.events.changed("previews");
    Ok(json!({"answered": done, "missing": missing}))
}

/// 옛 시안 HTML (스크립트 제거본) + 반영된 코멘트(`data-addressed="c{n}"`).
pub(crate) async fn html(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Value> {
    let p = preview_of_run(ctx, run_id).await?;
    let v = content(ctx, &p.id).await?;
    Ok(json!({"html": v["html"], "path": p.path, "addressed": v["addressed"]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_of(Path::new("/a/b.MD")), Some("doc"));
        assert_eq!(kind_of(Path::new("/a/b.htm")), Some("html"));
        assert_eq!(kind_of(Path::new("/a/b.pdf")), Some("pdf"));
        assert_eq!(kind_of(Path::new("/a/b.svg")), Some("image"));
        assert_eq!(kind_of(Path::new("/a/b.xlsx")), Some("other"));
        assert_eq!(kind_of(Path::new("/a/b.rs")), None);
        assert_eq!(kind_of(Path::new("/a/Makefile")), None);
    }

    #[test]
    fn tool_paths_from_input_or_line() {
        assert_eq!(
            tool_path("Write", Some("Write: /x/a.md"), None).as_deref(),
            Some("/x/a.md")
        );
        assert_eq!(
            tool_path("Edit", Some("Edit: ignored"), Some("/y/b.html")).as_deref(),
            Some("/y/b.html")
        );
        assert_eq!(tool_path("Write", Some("Bash: ls"), None), None);
    }

    #[test]
    fn addressed_marks() {
        assert_eq!(
            addressed_in(r#"<a data-addressed="c1 c3"></a><b data-addressed='c2'>"#),
            vec!["c1", "c3", "c2"]
        );
    }

    fn c(
        anchor: Option<&str>,
        quote: Option<&str>,
        page: Option<i64>,
        rect: Option<Vec<f64>>,
        mark: Option<&str>,
    ) -> Comment {
        Comment {
            id: "x".into(),
            task_id: "T".into(),
            n: 1,
            preview_id: None,
            run_id: None,
            anchor: anchor.map(String::from),
            quote: quote.map(String::from),
            page,
            rect,
            mark: mark.map(String::from),
            body: "b".into(),
            sent_at: None,
            sent_to: None,
            answer_state: None,
            answer: None,
            answered_at: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn targets_read_in_english() {
        assert_eq!(
            target(&c(Some("L12"), Some("pp"), None, None, None), "doc"),
            "L12 \"pp\""
        );
        assert_eq!(
            target(&c(Some("cvr-card"), None, None, None, None), "html"),
            "[data-anchor=\"cvr-card\"]"
        );
        assert_eq!(
            target(
                &c(Some("body > div:nth-of-type(2)"), None, None, None, None),
                "html"
            ),
            "element `body > div:nth-of-type(2)`"
        );
        assert_eq!(
            target(
                &c(None, None, Some(2), Some(vec![0.08, 0.2, 0.84, 0.4]), None),
                "pdf"
            ),
            "p2 region (0.08, 0.2, 0.84, 0.4)"
        );
        assert_eq!(
            target(
                &c(
                    None,
                    None,
                    None,
                    Some(vec![0.5, 0.25, 0.0, 0.0]),
                    Some("text")
                ),
                "image"
            ),
            "text on image at (0.5, 0.25)"
        );
    }
}
