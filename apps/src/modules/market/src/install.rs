//! 로컬 설치 (03 §5): 스냅샷 → 사전 검사 → 요구사항 해소 → 로컬 정의로 복제 → 설치 기록. 업데이트 확인 (§2-3).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_tting::port::{InstallRecord, SkuDetail, Snapshot};

use crate::db::{self, Install, Resource};
use crate::{Market, precheck};

/// 플러그인 요구사항을 채울 수 있는지 (04). plugins 크레이트가 구현한다.
pub trait PluginPort: Send + Sync {
    fn installed(&self, plugin_id: &str) -> bool;
}

/// 설치된 플러그인만 채운다. 없는 플러그인은 권한 동의가 필요해 여기서 설치하지 않고 UNRESOLVED 로 둔다 (04 §5).
pub struct InstalledPlugins(pub tting_os_config::Paths);

impl PluginPort for InstalledPlugins {
    fn installed(&self, plugin_id: &str) -> bool {
        plugin_id == tting_os_plugins::BUILTIN_ID
            || tting_os_plugins::state::current_dir(&self.0, plugin_id).is_some()
    }
}

pub struct NoPlugins;

impl PluginPort for NoPlugins {
    fn installed(&self, _plugin_id: &str) -> bool {
        false
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Resolution {
    pub requirement_key: String,
    /// `pick` · `skip`
    pub action: String,
    /// 고른 계정 · vault 이름.
    pub target: Option<String>,
}

const KINDS: [&str; 7] = [
    "AGENT",
    "SKILL",
    "WORKFLOW",
    "MCP_SERVER",
    "KNOWLEDGE",
    "FILE",
    "PLUGIN",
];

pub async fn install(m: &Market, sku_id: &str, resolutions: &[Resolution]) -> AppResult<Install> {
    let db = m.ctx.app()?;
    if !tting_os_tting::signed_in(&m.ctx).await {
        return Err(tting_os_tting::signed_out());
    }
    let (d, _, offline) = m.detail(sku_id).await?;
    if offline {
        return Err(AppError::unavailable("tting is offline")
            .with_key("server.error.tting_unavailable", Default::default()));
    }
    if !d.local_install_allowed() {
        return Err(
            AppError::forbidden(format!("{sku_id}: local install denied"))
                .with_key("server.error.market_install_denied", Default::default()),
        );
    }
    let mut row = Install {
        id: tting_os_base::ids::new_id(),
        sku_id: d.sku_id.clone(),
        sku_kind: d.sku_kind.clone(),
        revision: d.revision as i32,
        name: d.name.clone(),
        mode: "local".into(),
        state: "pending".into(),
        error_key: None,
        latest_revision: None,
        tting_install_id: None,
        installed_at: None,
        created_at: chrono::Utc::now(),
    };
    db::insert_install(db, &row).await?;
    let done = async {
        let snap = m.tting().snapshot(&d.sku_id, d.revision).await?;
        let disabled = precheck::check(&snap)?;
        if let Some(prev) = db::installed_for(db, &d.sku_id).await? {
            uninstall(m, &prev.id).await?;
        }
        let mut resources = vec![write_local(m, &d, &snap, &row.id, &disabled)?];
        resources.extend(resolve(m, &d, resolutions));
        AppResult::Ok(resources)
    }
    .await;
    let resources = match done {
        Ok(r) => r,
        Err(e) => {
            db::set_install_state(db, &row.id, "failed", e.key()).await?;
            m.ctx.events.emit("changed", json!({"scope": "market"}));
            return Err(e);
        }
    };
    let record = InstallRecord {
        sku_id: d.sku_id.clone(),
        revision: d.revision,
        mode: row.mode.clone(),
    };
    let tting_id = m.tting().record_install(&record).await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "record_install failed");
        None
    });
    db::finish_install(db, &row.id, &resources, tting_id.as_deref()).await?;
    m.ctx.skills.reload();
    row = db::install(db, &row.id).await?;
    m.ctx.events.emit("changed", json!({"scope": "market"}));
    m.notice(
        "server.notice.market_installed",
        json!({"name": row.name}),
        "info",
    );
    Ok(row)
}

fn write_file(path: &Path, content: &str) -> AppResult<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(AppError::internal)?;
    }
    std::fs::write(path, content).map_err(AppError::internal)
}

fn fresh_dir(dir: &Path) -> AppResult<()> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(AppError::internal)?;
    }
    std::fs::create_dir_all(dir).map_err(AppError::internal)
}

/// 스냅샷을 로컬 정의로 (03 §5-2). 트리거는 늘 꺼진 채로 만든다.
fn write_local(
    m: &Market,
    d: &SkuDetail,
    s: &Snapshot,
    install_id: &str,
    disabled: &[String],
) -> AppResult<Resource> {
    let paths = &m.ctx.paths;
    if !s.skill_files.is_empty() {
        let dir = paths.user_skills_dir().join("market").join(&d.sku_id);
        fresh_dir(&dir)?;
        for f in &s.skill_files {
            write_file(&dir.join(&f.path), &f.content)?;
        }
    }
    let local_ref = match d.sku_kind.as_str() {
        "AGENT" => {
            let a = s.agent.as_ref().ok_or_else(|| bad_snapshot("agent"))?;
            let rel = format!("roles/role-{}", d.sku_id);
            let dir = paths.user_skills_dir().join(&rel);
            fresh_dir(&dir)?;
            let body = format!(
                "---\nname: {}\nsource: tting-market {}@{}\nmodel: {}\n---\n\n## prompt\n\n{}\n",
                d.name,
                d.sku_id,
                d.revision,
                a.model.as_deref().unwrap_or("auto"),
                a.system_prompt
            );
            write_file(&dir.join("SKILL.md"), &body)?;
            format!("skill:{rel}")
        }
        "SKILL" => format!("skill:market/{}", d.sku_id),
        "WORKFLOW" => {
            let w = s
                .workflow
                .as_ref()
                .ok_or_else(|| bad_snapshot("workflow"))?;
            let tasks: Vec<Value> = w
                .tasks
                .iter()
                .map(|t| json!({"key": t.key, "kind": t.kind, "name": t.name, "enabled": !disabled.contains(&t.key)}))
                .collect();
            let triggers: Vec<Value> = w
                .triggers
                .iter()
                .map(|t| {
                    let mut t = t.clone();
                    t["enabled"] = false.into();
                    t
                })
                .collect();
            let doc = json!({
                "name": d.name, "sku_id": d.sku_id, "revision": d.revision,
                "tasks": tasks, "edges": w.edges, "triggers": triggers,
            });
            let dir = installs_dir(m, install_id);
            fresh_dir(&dir)?;
            write_file(
                &dir.join("workflow.json"),
                &serde_json::to_string_pretty(&doc)?,
            )?;
            format!("workflow:{install_id}")
        }
        other => return Err(bad_snapshot(other)),
    };
    Ok(Resource {
        requirement_key: None,
        resource_kind: d.sku_kind.clone(),
        name: Some(d.name.clone()),
        local_ref: Some(local_ref),
        origin: "PRIMARY".into(),
    })
}

fn bad_snapshot(what: &str) -> AppError {
    AppError::invalid(format!("snapshot without {what}")).keyed(
        "server.error.market_bad_workflow",
        "task",
        what,
    )
}

fn installs_dir(m: &Market, install_id: &str) -> PathBuf {
    m.ctx.paths.market_dir().join("installs").join(install_id)
}

/// 상품의 MCP 요구사항은 주소 · 이름만 쓰고 자격증명은 설치자가 OAuth 로 새로 잇는다 (경계 ⑮).
fn resolve(m: &Market, d: &SkuDetail, resolutions: &[Resolution]) -> Vec<Resource> {
    let cfg = m.ctx.config();
    d.requirements
        .iter()
        .enumerate()
        .filter(|(_, r)| KINDS.contains(&r.ref_kind.as_str()))
        .map(|(i, r)| {
            let key = r.key(i);
            let chosen = resolutions.iter().find(|x| x.requirement_key == key);
            let target = chosen.and_then(|c| c.target.clone());
            let picked = match (chosen.map(|c| c.action.as_str()), r.ref_kind.as_str()) {
                (Some("skip"), _) => None,
                (_, "MCP_SERVER") => target
                    .filter(|t| cfg.accounts.contains_key(t))
                    .or_else(|| {
                        let want = r.catalog_key.as_deref()?;
                        cfg.accounts
                            .iter()
                            .find(|(_, a)| {
                                a.source == want
                                    || a.extra.get("provider").and_then(|p| p.as_str())
                                        == Some(want)
                            })
                            .map(|(n, _)| n.clone())
                    })
                    .map(|n| format!("account:{n}")),
                (_, "KNOWLEDGE") => target
                    .filter(|t| cfg.vaults.contains_key(t))
                    .or_else(|| cfg.default_vault().map(str::to_string))
                    .map(|v| format!("vault:{v}")),
                (_, "PLUGIN") => {
                    let id = target.unwrap_or_else(|| r.name_hint.clone());
                    m.plugins.installed(&id).then(|| format!("plugin:{id}"))
                }
                _ => Some(String::new()),
            };
            let origin = match &picked {
                None => "UNRESOLVED",
                Some(s) if s.is_empty() => "BUNDLED",
                Some(_) => "PICKED",
            };
            Resource {
                requirement_key: Some(key),
                resource_kind: r.ref_kind.clone(),
                name: Some(r.name_hint.clone()),
                local_ref: picked.filter(|s| !s.is_empty()),
                origin: origin.into(),
            }
        })
        .collect()
}

pub async fn uninstall(m: &Market, install_id: &str) -> AppResult<()> {
    let db = m.ctx.app()?;
    let i = db::install(db, install_id).await?;
    for r in db::resources(db, install_id).await? {
        let Some(rf) = r.local_ref.filter(|_| r.origin == "PRIMARY") else {
            continue;
        };
        let dir = match rf.split_once(':') {
            Some(("skill", rel)) => m.ctx.paths.user_skills_dir().join(rel),
            Some(("workflow", id)) => installs_dir(m, id),
            _ => continue,
        };
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(AppError::internal)?;
        }
    }
    let market_files = m.ctx.paths.user_skills_dir().join("market").join(&i.sku_id);
    if market_files.exists() {
        std::fs::remove_dir_all(&market_files).map_err(AppError::internal)?;
    }
    db::set_install_state(db, install_id, "removed", None).await?;
    m.ctx.skills.reload();
    m.ctx.events.emit("changed", json!({"scope": "market"}));
    Ok(())
}

pub async fn view(m: &Market, i: Install) -> AppResult<Value> {
    let resources = db::resources(m.ctx.app()?, &i.id).await?;
    let update = i.latest_revision.filter(|l| *l > i.revision);
    let mut v = serde_json::to_value(i)?;
    v["resources"] = serde_json::to_value(resources)?;
    v["update_available"] = update.is_some().into();
    Ok(v)
}

/// 원본 회차가 오르면 알림만 띄운다. 자동 반영은 없다 (03 §2-3).
pub async fn check_updates(m: &Market) -> AppResult<Vec<Value>> {
    let db = m.ctx.app()?;
    let t = m.tting();
    let lang = m.lang();
    let mut out = Vec::new();
    for i in db::installs(db, Some("installed")).await? {
        let d = match t.sku(&i.sku_id, &lang).await {
            Ok(d) => d,
            Err(e) => {
                tracing::debug!(error = %e, sku = %i.sku_id, "update check skipped");
                continue;
            }
        };
        let to = d.revision as i32;
        if to <= i.revision {
            continue;
        }
        if i.latest_revision != Some(to) {
            db::set_latest(db, &i.id, to).await?;
            m.notice(
                "server.notice.market_update_available",
                json!({"name": i.name}),
                "info",
            );
        }
        out.push(json!({"install_id": i.id, "sku_id": i.sku_id, "name": i.name, "from": i.revision, "to": to}));
    }
    if !out.is_empty() {
        m.ctx.events.emit("changed", json!({"scope": "market"}));
    }
    Ok(out)
}
