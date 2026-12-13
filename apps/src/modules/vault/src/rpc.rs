//! `/agent/call` RPC — `vault.*`. vault 는 로컬 폴더(`~/.tting/vault/{name}`)뿐이다 (b03 §1-2).
//! 이름 · 기본 여부는 그 폴더의 `index.json` 에 둔다 (`apply_local_vaults` 가 읽는다).

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

use crate::{export_vaults, index_json, okf, reindex, today};

#[derive(Deserialize)]
struct NamesArgs {
    names: Option<Vec<String>>,
}

/// `name` 하나 또는 `names` 목록 (둘 다 없으면 전체).
#[derive(Deserialize)]
struct TargetArgs {
    name: Option<String>,
    names: Option<Vec<String>>,
}

fn pick(cfg: &Config, names: Option<Vec<String>>) -> AppResult<Vec<String>> {
    match names {
        Some(n) if !n.is_empty() => {
            if let Some(x) = n.iter().find(|x| !cfg.vaults.contains_key(*x)) {
                return Err(not_found(x));
            }
            Ok(n)
        }
        _ => Ok(cfg.vaults.keys().cloned().collect()),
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
    let path = dir.join("index.json");
    let mut obj = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    f(&mut obj);
    index_json::write_json(&path, &Value::Object(obj)).map_err(AppError::internal)?;
    Ok(())
}

fn changed(ctx: &Ctx) -> AppResult<Value> {
    ctx.reload_config()?;
    ctx.events.emit("changed", json!({"scope": "vaults"}));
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
    let names = targets(
        &ctx.config(),
        TargetArgs {
            name: Some(a.name.clone()),
            names: None,
        },
    )?;
    debug_assert_eq!(names.len(), 1);
    for n in ctx.config().vaults.keys() {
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
    targets(
        &cfg,
        TargetArgs {
            name: Some(a.name.clone()),
            names: None,
        },
    )?;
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
    match a.name {
        Some(n) => pick(cfg, Some(vec![n])),
        None => pick(cfg, a.names),
    }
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
        .map(|n| okf::check_vault(&root.join(n), n, today()))
        .collect();
    let ok = items.iter().all(|r| r.ok);
    Ok(json!({"ok": ok, "items": items}))
}

fn index(ctx: &Ctx, a: NamesArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    let root = ctx.paths.vault_root();
    let mut items = Vec::new();
    for n in pick(&cfg, a.names)? {
        let (files, changed) = reindex(&root, &n, cfg.vaults[&n].title.as_deref())?;
        items.push(json!({"vault": n, "index_md": files, "index_json": changed}));
    }
    let all: Vec<(String, String)> = cfg
        .vaults
        .iter()
        .map(|(n, v)| (n.clone(), v.title.clone().unwrap_or_else(|| n.clone())))
        .collect();
    index_json::write_json(
        &root.join("index.json"),
        &index_json::build_root_index(&all),
    )
    .map_err(AppError::internal)?;
    Ok(json!({"items": items}))
}

fn links(ctx: &Ctx, a: NamesArgs) -> AppResult<Value> {
    let root = ctx.paths.vault_root();
    let mut items = Vec::new();
    for n in pick(&ctx.config(), a.names)? {
        for l in okf::vault_links(&root.join(&n)) {
            items.push(
                json!({"vault": n, "src": l.src, "dst": l.dst, "text": l.text, "exists": l.exists}),
            );
        }
    }
    Ok(json!({"items": items}))
}

pub fn build(ctx: Arc<Ctx>) -> Rpc {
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
    r.handle(&ctx, "vault.index", |c, a: NamesArgs| async move {
        index(&c, a)
    });
    r.handle(&ctx, "vault.links", |c, a: NamesArgs| async move {
        links(&c, a)
    });
    r.handle(&ctx, "vault.export", |c, a: NamesArgs| async move {
        Ok(export_vaults(
            &c.paths.vault_root(),
            &pick(&c.config(), a.names)?,
        ))
    });
    r
}
