//! Explorer 가 다루는 이 컴퓨터의 폴더. 사용자가 고른 폴더(`folders`)와 그 아래에서만 일한다.
//! 만들기 · 이름 바꾸기 · 복사 · 옮기기는 있는 것을 덮어쓰지 않고, 지우기는 OS 의 휴지통으로 옮긴다.
//! 바탕화면 폴더(`~/.tting/desktop`)는 내주지 않아도 늘 있는 앱 자신의 폴더다. 글 파일은 읽고 고쳐 쓸 수 있다.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{DiskFolder, folders_op};
use tting_os_runtime::Ctx;

const SCOPE: &str = "disk";
/// 한 폴더에서 돌려주는 가장 많은 줄. 넘으면 `more` 로 알린다.
const MAX_ENTRIES: usize = 2000;
/// 앱 자신의 바탕화면 폴더 이름 (셋업 폴더 아래).
const DESKTOP_DIR: &str = "desktop";
/// 앱이 열어 고치는 글 파일의 가장 큰 크기.
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
/// 바탕화면에 처음 넣는 파일을 이미 넣었다는 표시 (셋업 폴더 아래). 사용자가 지운 파일을 다시 넣지 않는다.
const SEEDED_MARK: &str = "desktop.seeded";

#[derive(Deserialize)]
pub(crate) struct PathArgs {
    pub(crate) path: String,
}

#[derive(Deserialize)]
pub(crate) struct ListArgs {
    /// 내준 폴더의 경로 (`disk.roots` 의 `path`)
    root: String,
    /// 그 폴더 아래 자리. 비우면 폴더 자신
    #[serde(default)]
    dir: String,
}

#[derive(Serialize)]
pub(crate) struct Root {
    path: String,
    name: String,
    /// 폴더가 지금도 있는가 (옮기거나 지웠으면 false)
    exists: bool,
    /// 앱 자신의 바탕화면 폴더. 거둘 수 없다
    builtin: bool,
}

#[derive(Serialize)]
struct Entry {
    name: String,
    /// `dir` · `file`
    kind: &'static str,
    size: u64,
    /// 마지막으로 고친 때 (유닉스 밀리초). 알 수 없으면 0
    modified_ms: u64,
    hidden: bool,
}

pub(crate) fn missing(path: &str) -> AppError {
    AppError::invalid("folder not found").keyed("server.error.project_folder_missing", "path", path)
}

pub(crate) fn not_allowed(path: &str) -> AppError {
    AppError::forbidden(format!("folder is not shared with the app: {path}")).keyed(
        "server.error.disk_not_allowed",
        "path",
        path,
    )
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

/// 바탕화면 폴더의 실제 경로. 없으면 만든다.
fn desktop(ctx: &Ctx) -> AppResult<PathBuf> {
    let dir = ctx.paths.home.join(DESKTOP_DIR);
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    tting_os_platform::canonicalize(&dir).map_err(AppError::internal)
}

/// 앱이 다뤄도 되는 폴더인가: 바탕화면 폴더이거나 사용자가 내준 폴더.
fn is_root(ctx: &Ctx, root: &str) -> bool {
    desktop(ctx).is_ok_and(|d| d == Path::new(root))
        || ctx.config().folders.iter().any(|f| f.path == root)
}

pub(crate) fn roots(ctx: &Ctx) -> AppResult<Vec<Root>> {
    let home = desktop(ctx)?;
    let mut list = vec![Root {
        path: home.to_string_lossy().to_string(),
        name: name_of(&home),
        exists: true,
        builtin: true,
    }];
    list.extend(ctx.config().folders.iter().map(|f| {
        let p = Path::new(&f.path);
        Root {
            path: f.path.clone(),
            name: name_of(p),
            exists: p.is_dir(),
            builtin: false,
        }
    }));
    Ok(list)
}

fn save(ctx: &Ctx, list: &[DiskFolder]) -> AppResult<()> {
    tting_os_config::edit_config_file(&ctx.paths, None, &[folders_op(list)])?;
    ctx.reload_config()?;
    ctx.events.changed(SCOPE);
    Ok(())
}

/// 폴더를 내준다. 설정 폴더(`~/.tting`)를 품거나 그 안에 있는 폴더는 받지 않는다.
pub(crate) fn grant(ctx: &Arc<Ctx>, path: &str) -> AppResult<Value> {
    let real = tting_os_platform::canonicalize(Path::new(path.trim()))
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| missing(path))?;
    let home =
        tting_os_platform::canonicalize(&ctx.paths.home).unwrap_or_else(|_| ctx.paths.home.clone());
    if real.starts_with(&home) || home.starts_with(&real) {
        return Err(AppError::invalid("folder holds the setup folder").keyed(
            "server.error.project_folder_inside",
            "path",
            real.to_string_lossy(),
        ));
    }
    let path = real.to_string_lossy().to_string();
    let mut list = ctx.config().folders;
    if !list.iter().any(|f| f.path == path) {
        list.push(DiskFolder { path: path.clone() });
        save(ctx, &list)?;
    }
    Ok(json!(Root {
        name: name_of(&real),
        path,
        exists: true,
        builtin: false,
    }))
}

pub(crate) fn revoke(ctx: &Arc<Ctx>, path: &str) -> AppResult<()> {
    let mut list = ctx.config().folders;
    let before = list.len();
    list.retain(|f| f.path != path);
    if list.len() != before {
        save(ctx, &list)?;
    }
    Ok(())
}

/// 내준 폴더 아래의 실제 경로. `..` 나 링크로 밖을 가리키면 거절한다.
fn resolve(ctx: &Ctx, root: &str, dir: &str) -> AppResult<(PathBuf, PathBuf)> {
    if !is_root(ctx, root) {
        return Err(not_allowed(root));
    }
    let base = tting_os_platform::canonicalize(Path::new(root)).map_err(|_| missing(root))?;
    let rel = dir.trim_matches(['/', '\\']);
    let real = tting_os_platform::canonicalize(&base.join(rel))
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| missing(&base.join(rel).to_string_lossy()))?;
    if !real.starts_with(&base) {
        return Err(not_allowed(&real.to_string_lossy()));
    }
    Ok((base, real))
}

fn entries(real: &Path) -> std::io::Result<(Vec<Entry>, bool)> {
    let mut items = Vec::new();
    let mut more = false;
    for e in std::fs::read_dir(real)? {
        let e = e?;
        // 깨진 링크처럼 읽지 못하는 줄은 건너뛴다
        let Ok(meta) = std::fs::metadata(e.path()) else {
            continue;
        };
        if items.len() == MAX_ENTRIES {
            more = true;
            break;
        }
        let name = e.file_name().to_string_lossy().to_string();
        items.push(Entry {
            hidden: name.starts_with('.'),
            kind: if meta.is_dir() { "dir" } else { "file" },
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified_ms: modified_ms(&meta),
            name,
        });
    }
    items.sort_by(|a, b| {
        (a.kind != "dir", a.name.to_lowercase()).cmp(&(b.kind != "dir", b.name.to_lowercase()))
    });
    Ok((items, more))
}

pub(crate) async fn list(ctx: &Arc<Ctx>, a: ListArgs) -> AppResult<Value> {
    let (base, real) = resolve(ctx, &a.root, &a.dir)?;
    let dir = real
        .strip_prefix(&base)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let path = real.to_string_lossy().to_string();
    let (items, more) = tokio::task::spawn_blocking(move || entries(&real))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::internal)?;
    Ok(json!({"root": a.root, "dir": dir, "path": path, "items": items, "more": more}))
}

#[derive(Deserialize)]
pub(crate) struct ItemArgs {
    root: String,
    /// 내준 폴더 아래 경로
    path: String,
}

#[derive(Deserialize)]
pub(crate) struct NewArgs {
    root: String,
    #[serde(default)]
    dir: String,
    name: String,
    /// `dir` · `file`
    kind: String,
}

#[derive(Deserialize)]
pub(crate) struct RenameArgs {
    root: String,
    path: String,
    name: String,
}

#[derive(Deserialize)]
pub(crate) struct TransferArgs {
    root: String,
    paths: Vec<String>,
    /// 받는 쪽 내준 폴더. 비우면 `root`
    to_root: Option<String>,
    #[serde(default)]
    to_dir: String,
    /// 참이면 복사, 거짓이면 옮기기
    #[serde(default)]
    copy: bool,
}

#[derive(Deserialize)]
pub(crate) struct TrashArgs {
    root: String,
    paths: Vec<String>,
}

const NAME_MAX_BYTES: usize = 255;

fn checked_name(name: &str) -> AppResult<&str> {
    let n = name.trim();
    let bad = n.is_empty()
        || n == "."
        || n == ".."
        || n.len() > NAME_MAX_BYTES
        || n.contains(['/', '\\', '\0']);
    if bad {
        return Err(AppError::invalid(format!("invalid name: {name}")).keyed(
            "server.error.invalid_name",
            "name",
            name,
        ));
    }
    Ok(n)
}

fn exists(name: &str) -> AppError {
    AppError::conflict(format!("already there: {name}")).keyed(
        "server.error.disk_exists",
        "name",
        name,
    )
}

/// 내준 폴더 아래에 있는 파일 · 폴더의 실제 경로. 내준 폴더 자신은 고치는 대상이 아니다.
fn resolve_item(ctx: &Ctx, root: &str, path: &str) -> AppResult<PathBuf> {
    if !is_root(ctx, root) {
        return Err(not_allowed(root));
    }
    let base = tting_os_platform::canonicalize(Path::new(root)).map_err(|_| missing(root))?;
    let rel = path.trim_matches(['/', '\\']);
    let joined = base.join(rel);
    // 링크는 풀지 않고 링크 자체를 다룬다: 부모만 실제 경로로 푼다
    let parent = joined.parent().ok_or_else(|| not_allowed(path))?;
    let name = joined.file_name().ok_or_else(|| not_allowed(path))?;
    let real = tting_os_platform::canonicalize(parent)
        .map_err(|_| missing(&joined.to_string_lossy()))?
        .join(name);
    if !real.starts_with(&base) || real == base {
        return Err(not_allowed(&real.to_string_lossy()));
    }
    if std::fs::symlink_metadata(&real).is_err() {
        return Err(missing(&real.to_string_lossy()));
    }
    Ok(real)
}

pub(crate) fn path(ctx: &Arc<Ctx>, a: ItemArgs) -> AppResult<Value> {
    let real = if a.path.trim_matches(['/', '\\']).is_empty() {
        resolve(ctx, &a.root, "")?.1
    } else {
        resolve_item(ctx, &a.root, &a.path)?
    };
    Ok(json!({"path": real}))
}

pub(crate) fn create(ctx: &Arc<Ctx>, a: NewArgs) -> AppResult<Value> {
    let name = checked_name(&a.name)?;
    let (_, parent) = resolve(ctx, &a.root, &a.dir)?;
    let target = parent.join(name);
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(exists(name));
    }
    match a.kind.as_str() {
        "dir" => std::fs::create_dir(&target).map_err(AppError::internal)?,
        "file" => {
            std::fs::File::create_new(&target).map_err(AppError::internal)?;
        }
        other => return Err(AppError::invalid(format!("unknown kind: {other}"))),
    }
    ctx.events.changed(SCOPE);
    Ok(json!({"name": name}))
}

pub(crate) fn rename(ctx: &Arc<Ctx>, a: RenameArgs) -> AppResult<Value> {
    let name = checked_name(&a.name)?;
    let from = resolve_item(ctx, &a.root, &a.path)?;
    let to = from.parent().unwrap_or(&from).join(name);
    if to != from {
        if std::fs::symlink_metadata(&to).is_ok() {
            return Err(exists(name));
        }
        std::fs::rename(&from, &to).map_err(AppError::internal)?;
        ctx.events.changed(SCOPE);
    }
    Ok(json!({"name": name}))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
    } else if meta.is_file() {
        std::fs::copy(from, to)?;
    }
    // 링크는 복사하지 않는다 (폴더 링크는 돌고 돌 수 있다)
    Ok(())
}

/// 같은 이름이 있으면 `이름 2`, `이름 3` … 가운데 비어 있는 첫 이름.
fn free_name(dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let first = dir.join(name);
    if std::fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or(name).to_string_lossy().to_string();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} {n}{ext}")))
        .find(|c| std::fs::symlink_metadata(c).is_err())
        .unwrap_or(first)
}

fn transfer_one(from: &Path, dest: &Path, copy: bool) -> AppResult<()> {
    let name = from.file_name().unwrap_or_default();
    let shown = name.to_string_lossy();
    if dest.starts_with(from) {
        return Err(AppError::invalid("a folder cannot go into itself").keyed(
            "server.error.disk_into_itself",
            "name",
            shown.as_ref(),
        ));
    }
    if copy {
        return copy_tree(from, &free_name(dest, name)).map_err(AppError::internal);
    }
    let to = dest.join(name);
    if to == from {
        return Ok(());
    }
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(exists(&shown));
    }
    // 다른 디스크로는 이름 바꾸기가 안 된다: 복사한 뒤 원래 것을 지운다
    if std::fs::rename(from, &to).is_err() {
        copy_tree(from, &to).map_err(AppError::internal)?;
        let gone = if from.is_dir() {
            std::fs::remove_dir_all(from)
        } else {
            std::fs::remove_file(from)
        };
        gone.map_err(AppError::internal)?;
    }
    Ok(())
}

pub(crate) async fn transfer(ctx: &Arc<Ctx>, a: TransferArgs) -> AppResult<Value> {
    let (_, dest) = resolve(ctx, a.to_root.as_deref().unwrap_or(&a.root), &a.to_dir)?;
    let from = a
        .paths
        .iter()
        .map(|p| resolve_item(ctx, &a.root, p))
        .collect::<AppResult<Vec<_>>>()?;
    let count = from.len();
    tokio::task::spawn_blocking(move || {
        from.iter().try_for_each(|f| transfer_one(f, &dest, a.copy))
    })
    .await
    .map_err(AppError::internal)??;
    ctx.events.changed(SCOPE);
    Ok(json!({"ok": true, "count": count}))
}

pub(crate) async fn trash(ctx: &Arc<Ctx>, a: TrashArgs) -> AppResult<Value> {
    let items = a
        .paths
        .iter()
        .map(|p| resolve_item(ctx, &a.root, p))
        .collect::<AppResult<Vec<_>>>()?;
    let count = items.len();
    tokio::task::spawn_blocking(move || {
        items
            .iter()
            .try_for_each(|p| tting_os_platform::move_to_trash(p))
    })
    .await
    .map_err(AppError::internal)??;
    ctx.events.changed(SCOPE);
    Ok(json!({"ok": true, "count": count}))
}

#[derive(Deserialize)]
pub(crate) struct WriteArgs {
    root: String,
    path: String,
    text: String,
    /// 읽었을 때의 `modified_ms`. 그 뒤에 파일이 바뀌었으면 쓰지 않는다
    expect_ms: Option<u64>,
}

fn modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// 앱이 열 수 있는 글 파일인가: 파일이고 크기가 한도 안이다.
fn text_file(real: &Path) -> AppResult<std::fs::Metadata> {
    let name = name_of(real);
    let meta = std::fs::metadata(real).map_err(|_| missing(&real.to_string_lossy()))?;
    if !meta.is_file() || meta.len() > MAX_TEXT_BYTES {
        return Err(
            AppError::invalid(format!("not a small text file: {name}")).keyed(
                "server.error.disk_not_text",
                "name",
                name,
            ),
        );
    }
    Ok(meta)
}

pub(crate) fn read(ctx: &Arc<Ctx>, a: ItemArgs) -> AppResult<Value> {
    let real = resolve_item(ctx, &a.root, &a.path)?;
    let meta = text_file(&real)?;
    let text = std::fs::read_to_string(&real).map_err(|_| {
        let name = name_of(&real);
        AppError::invalid(format!("not text: {name}")).keyed(
            "server.error.disk_not_text",
            "name",
            name,
        )
    })?;
    Ok(json!({"text": text, "modified_ms": modified_ms(&meta), "size": meta.len()}))
}

pub(crate) fn write(ctx: &Arc<Ctx>, a: WriteArgs) -> AppResult<Value> {
    let real = resolve_item(ctx, &a.root, &a.path)?;
    let meta = text_file(&real)?;
    if a.expect_ms.is_some_and(|ms| ms != modified_ms(&meta)) {
        let name = name_of(&real);
        return Err(
            AppError::conflict(format!("changed on disk: {name}")).keyed(
                "server.error.disk_changed",
                "name",
                name,
            ),
        );
    }
    std::fs::write(&real, a.text.as_bytes()).map_err(AppError::internal)?;
    let after = std::fs::metadata(&real).map_err(AppError::internal)?;
    ctx.events.changed(SCOPE);
    Ok(json!({"modified_ms": modified_ms(&after), "size": after.len()}))
}

#[derive(Deserialize)]
pub(crate) struct SeedFile {
    name: String,
    text: String,
}

#[derive(Deserialize)]
pub(crate) struct SeedArgs {
    files: Vec<SeedFile>,
}

/// 처음 한 번만 바탕화면 폴더에 파일을 넣는다. 있는 파일은 건드리지 않는다.
pub(crate) fn seed(ctx: &Arc<Ctx>, a: SeedArgs) -> AppResult<Value> {
    let mark = ctx.paths.home.join(SEEDED_MARK);
    if mark.exists() {
        return Ok(json!({"seeded": false}));
    }
    let dir = desktop(ctx)?;
    for f in &a.files {
        let target = dir.join(checked_name(&f.name)?);
        if std::fs::symlink_metadata(&target).is_err() {
            std::fs::write(&target, f.text.as_bytes()).map_err(AppError::internal)?;
        }
    }
    std::fs::write(&mark, b"").map_err(AppError::internal)?;
    ctx.events.changed(SCOPE);
    Ok(json!({"seeded": true}))
}
