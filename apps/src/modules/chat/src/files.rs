//! 할 일 · 대화에 붙인 파일. 줄은 `files` 표, 내용은 `data/files/{id}/{이름}` 에 사본으로 둔다.
//! 화면은 파일을 조각(base64)으로 나눠 보낸다: 크기에 상한이 없고 큰 영상도 메모리에 다 올리지 않는다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Row, params};
use tting_task_manager_db::{Ms, Store, all, exec, first};
use tting_task_manager_runtime::Ctx;

const NAME_MAX: usize = 200;
pub(crate) const DEFAULT_MIME: &str = "application/octet-stream";
/// 모델에게 그림 그대로 보내는 크기. base64 로 5MB 를 넘으면 API 가 거절한다.
const INLINE_MAX: i64 = 3_750_000;
/// 이보다 긴 변이 있는 그림도 거절한다.
const INLINE_SIDE: usize = 8000;
/// 화면에 미리 그림으로 주는 크기
const SHOWN_MAX: i64 = 30 * 1024 * 1024;
/// 보내지 않은 첨부를 두는 시간
const UNSENT_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize)]
pub struct File {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    #[serde(skip)]
    pub task_id: Option<String>,
    #[serde(skip)]
    pub session_id: Option<String>,
}

pub(crate) const COLS: &str = "id, name, mime, size, task_id, session_id";

impl File {
    pub(crate) fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            name: r.get("name")?,
            mime: r.get("mime")?,
            size: r.get("size")?,
            task_id: r.get("task_id")?,
            session_id: r.get("session_id")?,
        })
    }
    fn sent(&self) -> bool {
        self.task_id.is_some() || self.session_id.is_some()
    }
}

pub fn path_of(ctx: &Ctx, f: &File) -> PathBuf {
    ctx.paths.files_dir().join(&f.id).join(&f.name)
}

fn missing(id: &str) -> AppError {
    AppError::not_found(format!("attached file {id}"))
        .with_key("server.error.file_gone", Default::default())
}

/// 파일 이름 한 칸만 남긴다. 경로 구분자 · 제어 문자 · 앞뒤 점은 쓰지 않는다.
pub(crate) fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| if c.is_control() || c == ':' { '_' } else { c })
        .collect();
    let clean = clean.trim().trim_matches('.');
    if clean.is_empty() {
        return "file".into();
    }
    // 긴 이름은 확장자를 남기고 자른다
    let n = clean.chars().count();
    if n <= NAME_MAX {
        return clean.to_string();
    }
    let ext = clean
        .rsplit_once('.')
        .map(|(_, e)| format!(".{e}"))
        .filter(|e| e.chars().count() <= 16)
        .unwrap_or_default();
    let head: String = clean.chars().take(NAME_MAX - ext.chars().count()).collect();
    format!("{head}{ext}")
}

pub async fn get(db: &Store, id: &str) -> AppResult<File> {
    let key = id.to_owned();
    db.read(move |c| {
        first(
            c,
            &format!("SELECT {COLS} FROM files WHERE id = ?1"),
            [&key],
            File::from_row,
        )
    })
    .await?
    .ok_or_else(|| missing(id))
}

#[derive(Debug, Deserialize)]
pub struct PutArgs {
    /// 이어 보내는 조각이면 앞 조각이 돌려준 id
    id: Option<String>,
    name: Option<String>,
    mime: Option<String>,
    #[serde(default)]
    offset: i64,
    data: String,
}

/// 조각 하나를 받는다. 첫 조각이 파일을 만든다.
pub async fn put(ctx: &Arc<Ctx>, a: PutArgs) -> AppResult<File> {
    let db = ctx.app_sqlite()?;
    let bytes = STANDARD
        .decode(a.data.as_bytes())
        .map_err(|_| AppError::invalid("bad file data"))?;
    let mut f = match &a.id {
        Some(id) => get(db, id).await?,
        None => File {
            id: new_id(),
            name: safe_name(a.name.as_deref().unwrap_or_default()),
            mime: a
                .mime
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_MIME.into()),
            size: 0,
            task_id: None,
            session_id: None,
        },
    };
    if f.sent() || a.offset != f.size {
        return Err(AppError::conflict(format!(
            "file {}: offset {} is not {}",
            f.id, a.offset, f.size
        )));
    }
    let path = path_of(ctx, &f);
    if let Some(d) = path.parent() {
        tokio::fs::create_dir_all(d)
            .await
            .map_err(AppError::internal)?;
    }
    let mut out = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .map_err(AppError::internal)?;
    out.write_all(&bytes).await.map_err(AppError::internal)?;
    out.flush().await.map_err(AppError::internal)?;
    f.size += bytes.len() as i64;
    let row = f.clone();
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO files (id, name, mime, size, created_at) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT (id) DO UPDATE SET size = excluded.size",
            params![row.id, row.name, row.mime, row.size, Ms::now()],
        )?;
        Ok(())
    })
    .await?;
    Ok(f)
}

/// 보내는 첨부를 이 대화(와 그 할 일)에 묶는다. 다른 대화 · 할 일에 묶인 것은 받지 않는다.
pub(crate) async fn claim(
    db: &Store,
    ids: &[String],
    session: Option<&str>,
    task: Option<&str>,
) -> AppResult<Vec<File>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let (ids, session, task) = (
        ids.to_vec(),
        session.map(String::from),
        task.map(String::from),
    );
    db.write(move |tx| {
        let mut out = Vec::new();
        for id in &ids {
            let f = first(tx, &format!("SELECT {COLS} FROM files WHERE id = ?1"), [id], File::from_row)?
                .ok_or_else(|| missing(id))?;
            let free = |mine: &Option<String>, want: &Option<String>| mine.is_none() || mine == want;
            if !free(&f.task_id, &task) || !(session.is_none() || free(&f.session_id, &session)) {
                return Err(AppError::conflict(format!("file {id} belongs to another chat")));
            }
            exec(
                tx,
                "UPDATE files SET task_id = COALESCE(task_id, ?2), session_id = COALESCE(session_id, ?3) WHERE id = ?1",
                params![id, task, session],
            )?;
            out.push(f);
        }
        Ok(out)
    })
    .await
}

#[derive(Debug, Deserialize)]
pub struct AttachArgs {
    task: String,
    files: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListArgs {
    task: Option<String>,
    session: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IdArgs {
    id: String,
}

/// 할 일의 첨부(그 할 일 대화에 붙인 것까지), 또는 대화 하나의 첨부. 붙인 차례대로.
pub async fn of(db: &Store, task: Option<&str>, session: Option<&str>) -> AppResult<Vec<File>> {
    let (task, session) = (task.map(String::from), session.map(String::from));
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {COLS} FROM files
                 WHERE task_id = ?1 OR session_id = ?2 OR session_id IN (SELECT id FROM chat_sessions WHERE task_id = ?1)
                 ORDER BY created_at, rowid"
            ),
            params![task, session],
            File::from_row,
        )
    })
    .await
}

/// 할 일의 첨부 경로 목록 (`- <경로> (<종류>, <크기>)`). 없으면 `None`.
pub async fn paths_of_task(ctx: &Ctx, task: &str) -> AppResult<Option<String>> {
    let files = of(ctx.app_sqlite()?, Some(task), None).await?;
    Ok((!files.is_empty()).then(|| listing(ctx, &files, &[])))
}

async fn forget(ctx: &Ctx, ids: Vec<String>) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let gone = ids.clone();
    ctx.app_sqlite()?
        .write(move |tx| {
            gone.iter()
                .try_for_each(|id| exec(tx, "DELETE FROM files WHERE id = ?1", [id]).map(|_| ()))
        })
        .await?;
    for id in ids {
        let _ = tokio::fs::remove_dir_all(ctx.paths.files_dir().join(id)).await;
    }
    ctx.events.changed("files");
    Ok(())
}

/// 대화를 지웠을 때: 할 일에 묶이지 않은 그 대화의 첨부도 지운다.
pub(crate) async fn drop_session(ctx: &Ctx, session: &str) -> AppResult<()> {
    let key = session.to_owned();
    let ids = ctx
        .app_sqlite()?
        .read(move |c| {
            all(
                c,
                "SELECT id FROM files WHERE session_id = ?1 AND task_id IS NULL",
                [&key],
                |r| r.get(0),
            )
        })
        .await?;
    forget(ctx, ids).await
}

/// 보내지 않고 하루가 지났거나 할 일도 대화도 지워진 첨부, 표에 없는 폴더를 치운다.
pub(crate) async fn sweep(ctx: &Ctx) -> AppResult<()> {
    let before = tting_task_manager_db::to_ms(Ms::now().0) - UNSENT_MS;
    let (ids, known): (Vec<String>, Vec<String>) = ctx
        .app_sqlite()?
        .read(move |c| {
            let ids = all(
                c,
                "SELECT id FROM files WHERE task_id IS NULL AND created_at < ?1
                   AND (session_id IS NULL OR session_id IN (SELECT id FROM chat_sessions WHERE deleted_at IS NOT NULL))",
                [before],
                |r| r.get(0),
            )?;
            Ok((ids, all(c, "SELECT id FROM files", [], |r| r.get(0))?))
        })
        .await?;
    forget(ctx, ids).await?;
    let Ok(dir) = std::fs::read_dir(ctx.paths.files_dir()) else {
        return Ok(());
    };
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // 막 만든 폴더는 줄을 넣는 중일 수 있다
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_millis() as i64 > UNSENT_MS);
        if old && !known.contains(&name) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    Ok(())
}

/// 모델에게 그림 그대로 보낼 것. 종류는 파일 내용으로 정한다 (이름 · MIME 이 틀리면 API 가 거절한다).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Image {
    pub mime: String,
    pub data: String,
}

fn image_kind(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

pub(crate) fn inline(path: &Path, size: i64) -> Option<Image> {
    if size > INLINE_MAX {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mime = image_kind(&bytes)?;
    let side = imagesize::blob_size(&bytes).ok()?;
    (side.width.max(side.height) <= INLINE_SIDE).then(|| Image {
        mime: mime.into(),
        data: STANDARD.encode(bytes),
    })
}

/// 메시지 `meta.files` 에 적힌 첨부
pub(crate) fn in_message(meta: &Value) -> Vec<File> {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    meta["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| File {
            id: text(v, "id"),
            name: text(v, "name"),
            mime: text(v, "mime"),
            size: v["size"].as_i64().unwrap_or(0),
            task_id: None,
            session_id: None,
        })
        .collect()
}

fn human(size: i64) -> String {
    let n = size as f64;
    match n {
        n if n < 1024.0 => format!("{size} B"),
        n if n < 1024.0 * 1024.0 => format!("{:.0} KB", n / 1024.0),
        n if n < 1024.0 * 1024.0 * 1024.0 => format!("{:.1} MB", n / 1024.0 / 1024.0),
        n => format!("{:.1} GB", n / 1024.0 / 1024.0 / 1024.0),
    }
}

/// `shown`: 그림 그대로도 보낸 파일의 id
pub(crate) fn listing(ctx: &Ctx, files: &[File], shown: &[String]) -> String {
    files
        .iter()
        .map(|f| {
            let seen = if shown.contains(&f.id) {
                ", shown above"
            } else {
                ""
            };
            format!(
                "- {} ({}, {}{seen})",
                path_of(ctx, f).display(),
                f.mime,
                human(f.size)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 화면에 그릴 그림 (`data:` 주소).
async fn image(ctx: &Ctx, id: &str) -> AppResult<Value> {
    let f = get(ctx.app_sqlite()?, id).await?;
    if !f.mime.starts_with("image/") || f.size > SHOWN_MAX {
        return Err(AppError::invalid(format!("no picture for {}", f.name)));
    }
    let b = tokio::fs::read(path_of(ctx, &f))
        .await
        .map_err(|_| missing(id))?;
    Ok(json!({"url": format!("data:{};base64,{}", f.mime, STANDARD.encode(b))}))
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut tting_task_manager_server_kit::Rpc) {
    r.handle(
        ctx,
        "files.put",
        |c, a: PutArgs| async move { put(&c, a).await },
    );
    r.handle(ctx, "files.attach", |c, a: AttachArgs| async move {
        let task = parse_ref(&a.task)?;
        let items = claim(c.app_sqlite()?, &a.files, None, Some(&task)).await?;
        c.events.changed("files");
        Ok(json!({"items": items}))
    });
    r.handle(ctx, "files.list", |c, a: ListArgs| async move {
        let task = a.task.as_deref().map(parse_ref).transpose()?;
        let items = of(c.app_sqlite()?, task.as_deref(), a.session.as_deref()).await?;
        Ok(json!({"items": items}))
    });
    r.handle(ctx, "files.image", |c, a: IdArgs| async move {
        image(&c, &a.id).await
    });
    r.handle(ctx, "files.path", |c, a: IdArgs| async move {
        let f = get(c.app_sqlite()?, &a.id).await?;
        let p = path_of(&c, &f);
        if !p.is_file() {
            return Err(missing(&a.id));
        }
        Ok(json!({"path": p}))
    });
    r.handle(ctx, "files.remove", |c, a: IdArgs| async move {
        let f = get(c.app_sqlite()?, &a.id).await?;
        forget(&c, vec![f.id]).await?;
        Ok(json!({"ok": true}))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_one_segment_and_their_extension() {
        assert_eq!(safe_name("화면 2026-12-16.png"), "화면 2026-12-16.png");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("a:b\n.txt"), "a_b_.txt");
        assert_eq!(safe_name(".."), "file");
        let long = safe_name(&format!("{}.xlsx", "가".repeat(400)));
        assert_eq!(long.chars().count(), NAME_MAX);
        assert!(long.ends_with(".xlsx"));
    }

    /// 1×1 PNG
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    #[test]
    fn only_readable_pictures_go_inline_whatever_their_name_says() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("shot.txt");
        std::fs::write(&p, STANDARD.decode(PNG).unwrap()).unwrap();
        assert_eq!(inline(&p, 70).unwrap().mime, "image/png");
        assert!(inline(&p, INLINE_MAX + 1).is_none());
        let t = d.path().join("fake.png");
        std::fs::write(&t, "not a picture").unwrap();
        assert!(inline(&t, 13).is_none());
    }

    #[test]
    fn sizes_read_like_the_screen() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(88_064), "86 KB");
        assert_eq!(human(50_331_648), "48.0 MB");
    }
}
