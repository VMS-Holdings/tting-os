//! Note: vault `note/` 아래 페이지 트리. 페이지 하나 = 폴더 하나(`page.md` + 그 페이지 그림), 하위 페이지 = 하위 폴더.
//! 폴더 이름은 만들 때 한 번 정하고 제목을 바꿔도 그대로 둔다(다른 페이지의 상대 링크가 깨지지 않게).

use std::path::{Component, Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use serde_yaml::{Mapping, Value as Yaml};
use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;

use crate::{fm, index_json, now_kst, write::slugify};

pub(crate) const NOTE_DIR: &str = "note";
const PAGE_FILE: &str = "page.md";
pub(crate) const TRASH_DIR: &str = ".trash";
/// 휴지통에 옮긴 페이지 폴더 안에 두는 원래 위치 · 지운 시각.
const DELETED_FILE: &str = ".deleted.json";
/// 휴지통 폴더 이름 앞의 지운 시각 (UTC).
const TRASH_STAMP: &str = "%Y%m%d%H%M%S";
const SEGMENT_MAX: usize = 64;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const IMAGE_TYPES: [(&str, &str); 4] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];
const DEFAULT_SLUG: &str = "page";

#[derive(Debug, Serialize, PartialEq)]
pub struct PageNode {
    pub path: String,
    pub title: String,
    pub icon: Option<String>,
    pub children: Vec<PageNode>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub vault: String,
    pub path: String,
    pub title: String,
    pub icon: Option<String>,
    pub body: String,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub revision: String,
}

#[derive(Deserialize)]
pub(crate) struct TreeArgs {
    pub(crate) vault: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct PathArgs {
    pub(crate) vault: Option<String>,
    pub(crate) path: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct CreateArgs {
    pub(crate) vault: Option<String>,
    pub(crate) parent: Option<String>,
    pub(crate) title: String,
    pub(crate) body: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct SaveArgs {
    pub(crate) vault: Option<String>,
    pub(crate) path: String,
    pub(crate) title: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) body: Option<String>,
    pub(crate) revision: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct MoveArgs {
    pub(crate) vault: Option<String>,
    pub(crate) path: String,
    pub(crate) parent: Option<String>,
    pub(crate) before: Option<String>,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct TrashArgs {
    pub(crate) vault: Option<String>,
    pub(crate) id: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Debug, Serialize)]
pub struct TrashItem {
    pub id: String,
    pub title: String,
    pub icon: Option<String>,
    /// 지우기 전 경로. 모르면(예전에 지운 것) `None`.
    pub path: Option<String>,
    pub deleted_at: Option<String>,
    /// 자기와 하위 페이지 수.
    pub pages: usize,
}

#[derive(Serialize, Deserialize)]
struct Deleted {
    path: String,
    deleted_at: String,
}

/// 색인에 넣는 페이지 하나. `trail` 은 맨 위부터 부모까지의 제목.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteDoc {
    pub vault: String,
    pub path: String,
    pub title: String,
    pub trail: Vec<String>,
    pub body: String,
    pub updated: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct AddImageArgs {
    pub(crate) vault: Option<String>,
    pub(crate) path: String,
    pub(crate) mime: String,
    pub(crate) data: String,
    #[serde(default, rename = "_via")]
    pub(crate) via: tting_os_base::via::Via,
}

#[derive(Deserialize)]
pub(crate) struct ImageArgs {
    vault: Option<String>,
    path: String,
    src: String,
}

/// 기본 vault 또는 고른 vault 와 그 `note/` 폴더.
pub(crate) fn root(ctx: &Ctx, vault: Option<String>) -> AppResult<(String, PathBuf)> {
    let cfg = ctx.config();
    let name = match vault {
        Some(v) => v,
        None => cfg
            .default_vault()
            .map(str::to_string)
            .ok_or_else(|| crate::not_found(""))?,
    };
    crate::known(&cfg, &name)?;
    let dir = ctx.paths.vault_dir(&name).join(NOTE_DIR);
    Ok((name, dir))
}

fn bad_path(path: &str) -> AppError {
    AppError::invalid(format!("invalid note path: {path}")).keyed(
        "server.error.note_bad_path",
        "path",
        path,
    )
}

fn page_not_found(path: &str) -> AppError {
    AppError::not_found(format!("note page {path}")).keyed(
        "server.error.note_not_found",
        "path",
        path,
    )
}

fn valid_segment(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= SEGMENT_MAX
        && !s.starts_with(['.', '-', '_'])
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// `a/b` → 확인한 조각들. 빈 경로(트리 맨 위)는 빈 목록.
fn segments(path: &str) -> AppResult<Vec<&str>> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let segs: Vec<&str> = path.split('/').collect();
    if segs.iter().all(|s| valid_segment(s)) {
        Ok(segs)
    } else {
        Err(bad_path(path))
    }
}

fn page_dir(note: &Path, path: &str) -> AppResult<PathBuf> {
    let mut dir = note.to_path_buf();
    for s in segments(path)? {
        dir.push(s);
    }
    Ok(dir)
}

fn existing_page(note: &Path, path: &str) -> AppResult<PathBuf> {
    if path.is_empty() {
        return Err(bad_path(path));
    }
    let dir = page_dir(note, path)?;
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(page_not_found(path))
    }
}

fn revision(text: &str) -> String {
    tting_os_base::hash::sha256_hex(text)[..16].to_string()
}

struct PageFile {
    front: Mapping,
    body: String,
    text: String,
}

fn read_page(dir: &Path) -> AppResult<PageFile> {
    let text = match std::fs::read_to_string(dir.join(PAGE_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(AppError::internal(e)),
    };
    let (front, body) = fm::split(&text);
    Ok(PageFile {
        front: front.map().cloned().unwrap_or_default(),
        body: body.to_string(),
        text,
    })
}

/// 같은 폴더에 임시 파일로 쓴 뒤 바꿔 넣는다 (쓰다 끊겨도 반쪽 파일이 남지 않게).
fn write_page(dir: &Path, front: &Mapping, body: &str) -> AppResult<String> {
    let text = fm::render(front, body);
    let tmp = dir.join(format!(".{PAGE_FILE}.tmp"));
    std::fs::write(&tmp, &text).map_err(AppError::internal)?;
    std::fs::rename(&tmp, dir.join(PAGE_FILE)).map_err(AppError::internal)?;
    Ok(text)
}

fn set(front: &mut Mapping, key: &str, v: impl Into<Yaml>) {
    front.insert(Yaml::String(key.into()), v.into());
}

fn title_of(front: &Mapping, dir: &Path) -> String {
    fm::get_str(front, "title")
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn order_of(front: &Mapping) -> i64 {
    fm::get(front, "order")
        .and_then(Yaml::as_i64)
        .unwrap_or(i64::MAX)
}

/// 하위 페이지 폴더 (`.` 으로 시작하는 폴더 · 그림 파일은 뺀다), 순서대로.
fn children(dir: &Path) -> AppResult<Vec<(String, Mapping, PathBuf)>> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(AppError::internal(e)),
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || !valid_segment(&name) {
            continue;
        }
        let front = read_page(&e.path())?.front;
        out.push((name, front, e.path()));
    }
    out.sort_by(|a, b| {
        order_of(&a.1)
            .cmp(&order_of(&b.1))
            .then_with(|| title_of(&a.1, &a.2).cmp(&title_of(&b.1, &b.2)))
    });
    Ok(out)
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

fn nodes(dir: &Path, prefix: &str) -> AppResult<Vec<PageNode>> {
    children(dir)?
        .into_iter()
        .map(|(name, front, path)| {
            let p = join(prefix, &name);
            Ok(PageNode {
                title: title_of(&front, &path),
                icon: fm::get_str(&front, "icon"),
                children: nodes(&path, &p)?,
                path: p,
            })
        })
        .collect()
}

pub(crate) fn tree(ctx: &Ctx, a: TreeArgs) -> AppResult<Value> {
    let (vault, note) = root(ctx, a.vault)?;
    Ok(json!({"vault": vault, "items": nodes(&note, "")?}))
}

fn page(vault: String, path: &str, dir: &Path) -> AppResult<Page> {
    let f = read_page(dir)?;
    Ok(Page {
        vault,
        path: path.to_string(),
        title: title_of(&f.front, dir),
        icon: fm::get_str(&f.front, "icon"),
        created: fm::get_str(&f.front, "created"),
        updated: fm::get_str(&f.front, "updated"),
        revision: revision(&f.text),
        body: f.body.trim_start_matches('\n').to_string(),
    })
}

pub(crate) fn get(ctx: &Ctx, a: PathArgs) -> AppResult<Page> {
    let (vault, note) = root(ctx, a.vault)?;
    let dir = existing_page(&note, &a.path)?;
    page(vault, &a.path, &dir)
}

fn unique_child(parent: &Path, base: &str) -> String {
    let base = if base.is_empty() { DEFAULT_SLUG } else { base };
    (1..)
        .map(|n| {
            if n == 1 {
                base.to_string()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|c| !parent.join(c).exists())
        .unwrap_or_else(|| base.to_string())
}

fn next_order(parent: &Path) -> AppResult<i64> {
    Ok(children(parent)?
        .iter()
        .map(|(_, f, _)| order_of(f))
        .filter(|o| *o != i64::MAX)
        .max()
        .map_or(1, |m| m + 1))
}

/// `note/` 를 처음 만들면 vault `index.json` 의 분류에 넣는다.
fn ensure_note_dir(ctx: &Ctx, vault: &str, note: &Path) -> AppResult<()> {
    if note.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(note).map_err(AppError::internal)?;
    let vdir = ctx.paths.vault_dir(vault);
    index_json::write_json(
        &vdir.join("index.json"),
        &index_json::build_vault_index(&vdir, vault, None),
    )
    .map_err(AppError::internal)?;
    Ok(())
}

pub(crate) fn create(ctx: &Ctx, a: CreateArgs) -> AppResult<Page> {
    let (vault, note) = root(ctx, a.vault)?;
    ensure_note_dir(ctx, &vault, &note)?;
    let parent = a.parent.unwrap_or_default();
    let parent_dir = if parent.is_empty() {
        note.clone()
    } else {
        existing_page(&note, &parent)?
    };
    let title = a.title.trim();
    let name = unique_child(&parent_dir, &slugify(title));
    let dir = parent_dir.join(&name);
    let order = next_order(&parent_dir)?;
    std::fs::create_dir(&dir).map_err(AppError::internal)?;
    let now = now_kst();
    let mut front = Mapping::new();
    set(
        &mut front,
        "title",
        if title.is_empty() {
            name.as_str()
        } else {
            title
        },
    );
    set(&mut front, "created", now.as_str());
    set(&mut front, "updated", now.as_str());
    set(&mut front, "order", order);
    write_page(&dir, &front, a.body.as_deref().unwrap_or_default())?;
    ctx.events.changed("note");
    page(vault, &join(&parent, &name), &dir)
}

pub(crate) fn save(ctx: &Ctx, a: SaveArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let dir = existing_page(&note, &a.path)?;
    let f = read_page(&dir)?;
    if let Some(r) = &a.revision
        && *r != revision(&f.text)
    {
        return Err(
            AppError::conflict(format!("note page changed: {}", a.path)).keyed(
                "server.error.note_changed",
                "path",
                a.path.as_str(),
            ),
        );
    }
    let mut front = f.front;
    if let Some(t) = a.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        set(&mut front, "title", t);
    }
    match a.icon.as_deref().map(str::trim) {
        Some("") => {
            front.remove(Yaml::String("icon".into()));
        }
        Some(i) => set(&mut front, "icon", i),
        None => {}
    }
    let updated = now_kst();
    set(&mut front, "updated", updated.as_str());
    let body = a.body.unwrap_or(f.body);
    let text = write_page(&dir, &front, &body)?;
    ctx.events.changed("note");
    Ok(json!({"revision": revision(&text), "updated": updated}))
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

/// 다른 페이지 아래로 옮기거나 같은 부모 안에서 `before` 앞으로 순서를 바꾼다.
pub(crate) fn move_page(ctx: &Ctx, a: MoveArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let from = existing_page(&note, &a.path)?;
    let parent = a.parent.unwrap_or_default();
    if parent == a.path || parent.starts_with(&format!("{}/", a.path)) {
        return Err(
            AppError::invalid(format!("cannot move {} into itself", a.path)).keyed(
                "server.error.note_move_into_self",
                "path",
                a.path.as_str(),
            ),
        );
    }
    let parent_dir = if parent.is_empty() {
        note.clone()
    } else {
        existing_page(&note, &parent)?
    };
    let name = a.path.rsplit('/').next().unwrap_or_default().to_string();
    let name = if parent_of(&a.path) == parent {
        name
    } else {
        let n = unique_child(&parent_dir, &name);
        std::fs::rename(&from, parent_dir.join(&n)).map_err(AppError::internal)?;
        n
    };
    let before = a
        .before
        .as_deref()
        .map(|b| b.rsplit('/').next().unwrap_or(b));
    let mut order: Vec<(String, PathBuf)> = children(&parent_dir)?
        .into_iter()
        .filter(|(n, _, _)| *n != name)
        .map(|(n, _, p)| (n, p))
        .collect();
    let at = before
        .and_then(|b| order.iter().position(|(n, _)| n == b))
        .unwrap_or(order.len());
    order.insert(at, (name.clone(), parent_dir.join(&name)));
    for (i, (_, dir)) in order.iter().enumerate() {
        let f = read_page(dir)?;
        let want = i as i64 + 1;
        if order_of(&f.front) != want {
            let mut front = f.front;
            set(&mut front, "order", want);
            write_page(dir, &front, &f.body)?;
        }
    }
    ctx.events.changed("note");
    Ok(json!({"path": join(&parent, &name)}))
}

/// 지운 페이지는 `note/.trash/` 로 옮긴다 (하위 페이지 · 그림 포함). 되살릴 때 쓸 원래 경로를 폴더 안에 남긴다.
pub(crate) fn delete(ctx: &Ctx, a: PathArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let dir = existing_page(&note, &a.path)?;
    let trash = note.join(TRASH_DIR);
    std::fs::create_dir_all(&trash).map_err(AppError::internal)?;
    let stamp = chrono::Utc::now().format(TRASH_STAMP);
    let leaf = a.path.rsplit('/').next().unwrap_or_default();
    let target = trash.join(unique_child(&trash, &format!("{stamp}-{leaf}")));
    std::fs::rename(&dir, &target).map_err(AppError::internal)?;
    let meta = Deleted {
        path: a.path,
        deleted_at: now_kst(),
    };
    let raw = serde_json::to_vec(&meta).map_err(AppError::internal)?;
    std::fs::write(target.join(DELETED_FILE), raw).map_err(AppError::internal)?;
    ctx.events.changed("note");
    let id = target.file_name().map(|n| n.to_string_lossy().into_owned());
    Ok(json!({"ok": true, "id": id}))
}

/// 이 기능 전에 지운 폴더는 이름(`<UTC 시각>-<폴더>`)에서 지운 시각과 맨 위 경로를 읽는다.
fn deleted_of(dir: &Path, id: &str) -> Option<Deleted> {
    if let Ok(raw) = std::fs::read(dir.join(DELETED_FILE)) {
        match serde_json::from_slice(&raw) {
            Ok(d) => return Some(d),
            Err(e) => tracing::debug!(error = %e, id, "trash meta unreadable"),
        }
    }
    let (stamp, leaf) = id.split_once('-')?;
    let at = chrono::NaiveDateTime::parse_from_str(stamp, TRASH_STAMP).ok()?;
    Some(Deleted {
        path: leaf.to_string(),
        deleted_at: crate::kst_iso(at.and_utc()),
    })
}

fn count_pages(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && valid_segment(&e.file_name().to_string_lossy()))
        .map(|e| 1 + count_pages(&e.path()))
        .sum()
}

pub(crate) fn trash(ctx: &Ctx, a: TreeArgs) -> AppResult<Value> {
    let (vault, note) = root(ctx, a.vault)?;
    let mut items = Vec::new();
    for e in std::fs::read_dir(note.join(TRASH_DIR))
        .into_iter()
        .flatten()
        .flatten()
    {
        let id = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || !valid_segment(&id) {
            continue;
        }
        let dir = e.path();
        let front = read_page(&dir)?.front;
        let deleted = deleted_of(&dir, &id);
        items.push(TrashItem {
            title: title_of(&front, &dir),
            icon: fm::get_str(&front, "icon"),
            path: deleted.as_ref().map(|d| d.path.clone()),
            deleted_at: deleted.map(|d| d.deleted_at),
            pages: 1 + count_pages(&dir),
            id,
        });
    }
    items.sort_by(|a, b| {
        b.deleted_at
            .cmp(&a.deleted_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(json!({"vault": vault, "items": items}))
}

fn trashed(note: &Path, id: &str) -> AppResult<PathBuf> {
    let dir = note.join(TRASH_DIR).join(id);
    if valid_segment(id) && dir.is_dir() {
        Ok(dir)
    } else {
        Err(page_not_found(id))
    }
}

/// 원래 부모 아래 맨 끝으로 되살린다. 부모가 없어졌으면 맨 위로.
pub(crate) fn restore(ctx: &Ctx, a: TrashArgs) -> AppResult<Value> {
    let (vault, note) = root(ctx, a.vault)?;
    let from = trashed(&note, &a.id)?;
    let orig = deleted_of(&from, &a.id).map(|d| d.path);
    let wanted = orig.as_deref().map(parent_of).unwrap_or_default();
    let parent = if !wanted.is_empty() && existing_page(&note, wanted).is_ok() {
        wanted
    } else {
        ""
    };
    let parent_dir = page_dir(&note, parent)?;
    ensure_note_dir(ctx, &vault, &note)?;
    let leaf = orig
        .as_deref()
        .and_then(|p| p.rsplit('/').next())
        .filter(|l| valid_segment(l))
        .unwrap_or(DEFAULT_SLUG);
    let name = unique_child(&parent_dir, leaf);
    let order = next_order(&parent_dir)?;
    let dir = parent_dir.join(&name);
    std::fs::rename(&from, &dir).map_err(AppError::internal)?;
    if let Err(e) = std::fs::remove_file(dir.join(DELETED_FILE))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(AppError::internal(e));
    }
    let f = read_page(&dir)?;
    let mut front = f.front;
    set(&mut front, "order", order);
    write_page(&dir, &front, &f.body)?;
    ctx.events.changed("note");
    Ok(json!({
        "path": join(parent, &name),
        "to_top": parent.is_empty() && !wanted.is_empty(),
    }))
}

pub(crate) fn purge(ctx: &Ctx, a: TrashArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let dir = trashed(&note, &a.id)?;
    std::fs::remove_dir_all(dir).map_err(AppError::internal)?;
    ctx.events.changed("note");
    Ok(json!({"ok": true}))
}

pub(crate) fn empty_trash(ctx: &Ctx, a: TreeArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let trash = note.join(TRASH_DIR);
    let mut ids = Vec::new();
    for e in std::fs::read_dir(&trash).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            std::fs::remove_dir_all(&p).map_err(AppError::internal)?;
            ids.push(e.file_name().to_string_lossy().into_owned());
        } else {
            std::fs::remove_file(&p).map_err(AppError::internal)?;
        }
    }
    ctx.events.changed("note");
    Ok(json!({"removed": ids.len(), "ids": ids}))
}

fn file_stamp(path: &Path) -> String {
    let Ok(md) = std::fs::metadata(path) else {
        return "-".into();
    };
    let mt = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    format!("{}:{mt}", md.len())
}

fn walk_stamps(dir: &Path, prefix: &str, parent: &str, out: &mut Vec<(String, String)>) {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::debug!(error = %e, dir = %dir.display(), "note folder unreadable");
            }
            return;
        }
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || !valid_segment(&name) {
            continue;
        }
        let path = join(prefix, &name);
        let own = file_stamp(&e.path().join(PAGE_FILE));
        let stamp = tting_os_base::hash::sha256_hex(format!("{parent}|{own}"))[..16].to_string();
        walk_stamps(&e.path(), &path, &stamp, out);
        out.push((path, stamp));
    }
}

/// vault 폴더의 `note/` 아래 모든 페이지(휴지통 빼고)의 (경로, 지문). 지문에 조상 `page.md` 의
/// 크기 · 고친 시각을 넣어, 조상 제목이 바뀌면 하위 페이지도 다시 색인되게 한다.
pub fn note_stamps(vault_dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    walk_stamps(&vault_dir.join(NOTE_DIR), "", "", &mut out);
    out
}

/// 색인할 페이지 하나. 없거나 경로가 맞지 않으면 `None`.
pub fn note_doc(vault_dir: &Path, vault: &str, path: &str) -> AppResult<Option<NoteDoc>> {
    let note = vault_dir.join(NOTE_DIR);
    let Ok(dir) = page_dir(&note, path) else {
        return Ok(None);
    };
    if path.is_empty() || !dir.is_dir() {
        return Ok(None);
    }
    let f = read_page(&dir)?;
    let mut trail = Vec::new();
    for up in ancestors(path) {
        let d = page_dir(&note, up)?;
        trail.push(title_of(&read_page(&d)?.front, &d));
    }
    Ok(Some(NoteDoc {
        vault: vault.to_string(),
        path: path.to_string(),
        title: title_of(&f.front, &dir),
        trail,
        updated: fm::get_str(&f.front, "updated"),
        body: f.body.trim_start_matches('\n').to_string(),
    }))
}

fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(move |(i, _)| &path[..i])
}

fn ext_of(mime: &str) -> Option<&'static str> {
    IMAGE_TYPES
        .iter()
        .find(|(_, m)| *m == mime)
        .map(|(e, _)| *e)
}

fn mime_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let ext = if ext == "jpeg" {
        "jpg".to_string()
    } else {
        ext
    };
    IMAGE_TYPES.iter().find(|(e, _)| *e == ext).map(|(_, m)| *m)
}

fn bad_image(mime: &str) -> AppError {
    AppError::invalid(format!("unsupported image: {mime}")).keyed(
        "server.error.note_bad_image",
        "type",
        mime,
    )
}

/// 붙여 넣은 그림을 페이지 폴더에 두고 본문에 넣을 상대 경로를 돌려준다.
pub(crate) fn add_image(ctx: &Ctx, a: AddImageArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let dir = existing_page(&note, &a.path)?;
    let ext = ext_of(&a.mime).ok_or_else(|| bad_image(&a.mime))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(a.data.as_bytes())
        .map_err(|_| bad_image(&a.mime))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(
            AppError::invalid(format!("image too big: {} bytes", bytes.len())).keyed(
                "server.error.note_image_too_big",
                "mb",
                MAX_IMAGE_BYTES / (1024 * 1024),
            ),
        );
    }
    let name = format!(
        "img-{}.{ext}",
        tting_os_base::ids::new_id().to_ascii_lowercase()
    );
    std::fs::write(dir.join(&name), bytes).map_err(AppError::internal)?;
    Ok(json!({"src": name}))
}

/// 본문의 상대 경로 그림 → `data:` 주소. `note/` 밖으로 나가는 경로는 막는다.
pub(crate) fn image(ctx: &Ctx, a: ImageArgs) -> AppResult<Value> {
    let (_, note) = root(ctx, a.vault)?;
    let dir = existing_page(&note, &a.path)?;
    let mut target = dir;
    for c in Path::new(&a.src).components() {
        match c {
            Component::Normal(s) => target.push(s),
            Component::ParentDir => {
                target.pop();
            }
            Component::CurDir => {}
            _ => return Err(bad_path(&a.src)),
        }
    }
    if !target.starts_with(&note) {
        return Err(bad_path(&a.src));
    }
    let mime = mime_of(&target).ok_or_else(|| bad_image(&a.src))?;
    let bytes = match std::fs::read(&target) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(page_not_found(&a.src));
        }
        Err(e) => return Err(AppError::internal(e)),
    };
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(json!({"url": format!("data:{mime};base64,{data}")}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_checked() {
        assert!(segments("").unwrap().is_empty());
        assert_eq!(
            segments("회의-노트/2026").unwrap(),
            vec!["회의-노트", "2026"]
        );
        for bad in ["../x", "a//b", ".trash", "a/.x", "a b", "/a", "a/", "-a"] {
            assert!(segments(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unique_names() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(unique_child(t.path(), ""), "page");
        std::fs::create_dir(t.path().join("plan")).unwrap();
        assert_eq!(unique_child(t.path(), "plan"), "plan-2");
    }

    #[test]
    fn ancestors_in_order() {
        assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), vec!["a", "a/b"]);
        assert_eq!(ancestors("a").count(), 0);
    }

    #[test]
    fn legacy_trash_name() {
        let t = tempfile::tempdir().unwrap();
        let d = deleted_of(t.path(), "20261214093000-plan").unwrap();
        assert_eq!(d.path, "plan");
        assert!(d.deleted_at.starts_with("2026-12-14"));
        assert!(deleted_of(t.path(), "plan").is_none());
    }

    #[test]
    fn image_types() {
        assert_eq!(ext_of("image/png"), Some("png"));
        assert_eq!(ext_of("image/svg+xml"), None);
        assert_eq!(mime_of(Path::new("a/IMG.JPEG")), Some("image/jpeg"));
        assert_eq!(mime_of(Path::new("a/page.md")), None);
    }
}
