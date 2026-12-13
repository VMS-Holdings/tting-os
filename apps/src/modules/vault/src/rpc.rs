//! `/agent/call` RPC — `vault.*`. vault 는 로컬 폴더뿐이고 고치거나 지우는 화면이 없다 (b03 §2).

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
