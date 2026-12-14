//! 로컬 vault(`~/.tting/vault/{name}`) · OKF v0.2 검사 · 목차 · Note 페이지. 원격 저장 · 보관 기간 정리는 없다.

pub mod export;
pub mod fm;
pub mod index_json;
mod note;
pub mod okf;
pub mod write;

use std::path::Path;
use std::sync::Arc;

use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::time::{local, today_kst};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

pub use export::{Export, ExportBundle, ExportEdge, ExportNode, export_vaults};
pub use note::{NoteDoc, note_doc, note_stamps};

/// 지금 (앱 시간대, ISO 8601+TZ).
pub fn now_kst() -> String {
    kst_iso(Utc::now())
}

/// 시각 → 앱 시간대 ISO 8601+TZ.
pub fn kst_iso(t: chrono::DateTime<Utc>) -> String {
    local(t).to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// 생성 문서 머리말 `generated.by` (`tting-os/<sha10>`).
pub fn generated_by() -> String {
    let h = tting_os_base::hash::sha256_hex(format!("tting-os/{}", env!("CARGO_PKG_VERSION")));
    format!("tting-os/{}", &h[..10])
}

/// 모든 설정 vault 내보내기 (kg sync 입력).
pub fn export_all(ctx: &Ctx) -> Export {
    let names: Vec<String> = ctx.config().vaults.keys().cloned().collect();
    export_vaults(&ctx.paths.vault_root(), &names)
}

/// vault 하나의 목차·index.json 재생성. (번들 index.md 수, index.json 갱신 여부)
pub fn reindex(vault_root: &Path, name: &str, title: Option<&str>) -> AppResult<(usize, bool)> {
    let vdir = vault_root.join(name);
    std::fs::create_dir_all(&vdir).map_err(AppError::internal)?;
    let mut n = 0;
    for b in okf::vault_bundles(&vdir) {
        n += okf::write_indexes(&vdir, &b).map_err(AppError::internal)?;
    }
    let changed = index_json::write_json(
        &vdir.join("index.json"),
        &index_json::build_vault_index(&vdir, name, title),
    )
    .map_err(AppError::internal)?;
    Ok((n, changed))
}

/// `name` 하나 또는 `names` 목록 (둘 다 없으면 전체).
#[derive(Deserialize)]
struct TargetArgs {
    name: Option<String>,
    names: Option<Vec<String>>,
}

fn known(cfg: &Config, name: &str) -> AppResult<()> {
    if cfg.vaults.contains_key(name) {
        Ok(())
    } else {
        Err(not_found(name))
    }
}

#[derive(Deserialize)]
struct NameArgs {
    name: String,
}

#[derive(Deserialize)]
struct SaveArgs {
    name: String,
    title: Option<String>,
}

fn valid_name(name: &str) -> AppResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 40
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && !name.starts_with(['-', '_']);
    if ok {
        Ok(())
    } else {
        Err(
            AppError::invalid(format!("invalid vault name: {name}")).keyed(
                "server.error.invalid_vault_name",
                "name",
                name,
            ),
        )
    }
}

/// `index.json` 의 한 필드만 바꾼다. 다른 필드(categories · topics …)는 그대로 둔다.
fn patch_index(
    dir: &std::path::Path,
    f: impl FnOnce(&mut serde_json::Map<String, Value>),
) -> AppResult<()> {
    let mut obj = index_json::read_index(dir);
    f(&mut obj);
    index_json::write_json(&dir.join("index.json"), &Value::Object(obj))
        .map_err(AppError::internal)?;
    Ok(())
}

fn changed(ctx: &Ctx) -> AppResult<Value> {
    ctx.reload_config()?;
    ctx.events.changed("vaults");
    Ok(json!({"ok": true}))
}

fn save(ctx: &Ctx, a: SaveArgs) -> AppResult<Value> {
    valid_name(&a.name)?;
    let dir = ctx.paths.vault_dir(&a.name);
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let title = a
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    reindex(&ctx.paths.vault_root(), &a.name, title.as_deref())?;
    changed(ctx)
}

fn set_default(ctx: &Ctx, a: NameArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    known(&cfg, &a.name)?;
    for n in cfg.vaults.keys() {
        let dir = ctx.paths.vault_dir(n);
        std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
        let on = *n == a.name;
        patch_index(&dir, |o| {
            o.insert("default".into(), json!(on));
        })?;
    }
    changed(ctx)
}

/// 지식이 든 폴더는 지우지 않는다: 기본 vault 가 아니고 `index.*` 밖에 파일이 없을 때만 폴더째 지운다.
fn delete(ctx: &Ctx, a: NameArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    known(&cfg, &a.name)?;
    if cfg.default_vault() == Some(a.name.as_str()) {
        return Err(
            AppError::invalid(format!("default vault: {}", a.name)).keyed(
                "server.error.vault_is_default",
                "name",
                a.name.as_str(),
            ),
        );
    }
    let dir = ctx.paths.vault_dir(&a.name);
    let has_content = walkdir::WalkDir::new(&dir)
        .min_depth(1)
        .into_iter()
        .flatten()
        .any(|e| e.file_type().is_file() && !e.file_name().to_string_lossy().starts_with("index."));
    if has_content {
        return Err(
            AppError::conflict(format!("vault not empty: {}", a.name)).keyed(
                "server.error.vault_not_empty",
                "name",
                a.name.as_str(),
            ),
        );
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(AppError::internal)?;
    }
    changed(ctx)
}

fn not_found(name: &str) -> AppError {
    AppError::not_found(format!("vault {name}")).keyed("server.error.vault_not_found", "name", name)
}

fn targets(cfg: &Config, a: TargetArgs) -> AppResult<Vec<String>> {
    let names = match (a.name, a.names) {
        (Some(n), _) => vec![n],
        (None, Some(n)) if !n.is_empty() => n,
        _ => return Ok(cfg.vaults.keys().cloned().collect()),
    };
    for n in &names {
        known(cfg, n)?;
    }
    Ok(names)
}

fn list(ctx: &Ctx) -> Value {
    let cfg = ctx.config();
    let def = cfg.default_vault();
    let items: Vec<Value> = cfg
        .vaults
        .iter()
        .map(|(n, v)| {
            json!({
                "name": n,
                "title": v.title.as_deref().unwrap_or(n),
                "default": def == Some(n.as_str()),
                "personal": v.personal,
                "path": ctx.paths.vault_dir(n),
            })
        })
        .collect();
    json!({"items": items})
}

fn check(ctx: &Ctx, a: TargetArgs) -> AppResult<Value> {
    let names = targets(&ctx.config(), a)?;
    let root = ctx.paths.vault_root();
    let items: Vec<okf::CheckReport> = names
        .iter()
        .map(|n| okf::check_vault(&root.join(n), n, today_kst()))
        .collect();
    let ok = items.iter().all(|r| r.ok);
    Ok(json!({"ok": ok, "items": items}))
}

/// 이름 · 기본 여부는 각 vault 폴더의 `index.json` 에 둔다 (`apply_local_vaults` 가 읽는다).
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "vault.list",
        |c, _: NoArgs| async move { Ok(list(&c)) },
    );
    r.handle(
        &ctx,
        "vault.save",
        |c, a: SaveArgs| async move { save(&c, a) },
    );
    r.handle(&ctx, "vault.set_default", |c, a: NameArgs| async move {
        set_default(&c, a)
    });
    r.handle(&ctx, "vault.delete", |c, a: NameArgs| async move {
        delete(&c, a)
    });
    r.handle(&ctx, "vault.check", |c, a: TargetArgs| async move {
        check(&c, a)
    });
    r.handle(&ctx, "note.tree", |c, a: note::TreeArgs| async move {
        note::tree(&c, a)
    });
    r.handle(&ctx, "note.get", |c, a: note::PathArgs| async move {
        note::get(&c, a)
    });
    r.handle(&ctx, "note.create", |c, a: note::CreateArgs| async move {
        note::create(&c, a)
    });
    r.handle(&ctx, "note.save", |c, a: note::SaveArgs| async move {
        note::save(&c, a)
    });
    r.handle(&ctx, "note.move", |c, a: note::MoveArgs| async move {
        note::move_page(&c, a)
    });
    r.handle(&ctx, "note.delete", |c, a: note::PathArgs| async move {
        note::delete(&c, a)
    });
    r.handle(&ctx, "note.trash", |c, a: note::TreeArgs| async move {
        note::trash(&c, a)
    });
    r.handle(&ctx, "note.restore", |c, a: note::TrashArgs| async move {
        note::restore(&c, a)
    });
    r.handle(&ctx, "note.purge", |c, a: note::TrashArgs| async move {
        note::purge(&c, a)
    });
    r.handle(
        &ctx,
        "note.empty_trash",
        |c, a: note::TreeArgs| async move { note::empty_trash(&c, a) },
    );
    r.handle(
        &ctx,
        "note.add_image",
        |c, a: note::AddImageArgs| async move { note::add_image(&c, a) },
    );
    r.handle(&ctx, "note.image", |c, a: note::ImageArgs| async move {
        note::image(&c, a)
    });
    r
}
