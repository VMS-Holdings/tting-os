//! tting-os doctor 진단 · 배치 주기 · 스킬 사본 RPC. 설정 RPC(`settings.get` 등)는 settings 크레이트가 맡는다.
//! 실패가 하나라도 있으면 데스크톱 상단 경고 띠. 항목마다 해결 명령(`fix`)을 붙인다.

pub mod backup;
mod loops;
mod prompts;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Paths;
use tting_os_db::Db;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

const DB_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
const BACKUP_CHECK_EVERY: Duration = Duration::from_secs(3600);
const BACKUP_START_DELAY: Duration = Duration::from_secs(600);
const DB_FIX: &str = "Settings → Advanced → Database";
const SERVER_FIX: &str = "Restart tting-os (servers migrate on start)";

#[derive(Debug, Clone, Serialize)]
struct Check {
    group: &'static str,
    name: String,
    ok: bool,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<String>,
}

fn check(
    group: &'static str,
    name: impl Into<String>,
    ok: bool,
    detail: impl Into<String>,
    fix: Option<&str>,
) -> Check {
    Check {
        group,
        name: name.into(),
        ok,
        detail: detail.into(),
        fix: if ok { None } else { fix.map(str::to_string) },
    }
}

/// (이름, 필수, 설치 안내). git 은 사용자 설치본을 쓴다 (07 §9).
const CLIS: [(&str, bool, &str); 4] = [
    ("claude", true, "npm i -g @anthropic-ai/claude-code"),
    ("git", true, "https://git-scm.com/downloads"),
    ("agy", false, "Antigravity CLI (optional)"),
    ("codex", false, "npm i -g @openai/codex (optional)"),
];

fn setup_checks(paths: &Paths, out: &mut Vec<Check>) {
    out.push(check(
        "setup",
        "~/.tting",
        paths.home.is_dir(),
        paths.home.display().to_string(),
        Some("Reinstall tting-os"),
    ));
    let cfg_file = paths.config_file();
    match std::fs::read_to_string(&cfg_file) {
        Err(_) => out.push(check(
            "setup",
            "config.yml",
            false,
            format!("{} not found — using defaults", cfg_file.display()),
            Some("Reinstall tting-os"),
        )),
        Ok(t) => match tting_os_config::parse(&t) {
            Ok(_) => out.push(check(
                "setup",
                "config.yml",
                true,
                cfg_file.display().to_string(),
                None,
            )),
            Err(e) => out.push(check(
                "setup",
                "config.yml",
                false,
                e.to_string(),
                Some("Fix config.yml syntax (Settings → Advanced → config.yml)"),
            )),
        },
    }
    let code = paths.code_skills_dir();
    out.push(check(
        "setup",
        "bundled skills",
        code.is_dir(),
        code.display().to_string(),
        Some("Reinstall tting-os (bundled resources not found)"),
    ));
}

/// 사용자 스킬 사본 중 원본 섹션이 빠져 원본으로 폴백하는 것.
fn skill_copy_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let skills = ctx.skills.get();
    let mut copies = 0;
    let mut fallback = Vec::new();
    for id in skills.ids() {
        if !skills.has_user_copy(id) {
            continue;
        }
        copies += 1;
        let Some(code) = skills.code_skill(id) else {
            continue;
        };
        let text = std::fs::read_to_string(ctx.paths.user_skills_dir().join(id).join("SKILL.md"))
            .unwrap_or_default();
        let (_, user) = tting_os_skills::parse_sections(&text);
        let missing: Vec<&String> = code
            .sections
            .keys()
            .filter(|k| !user.contains_key(*k))
            .collect();
        if !missing.is_empty() {
            fallback.push(format!(
                "{id} ({} sections fall back to the original)",
                missing.len()
            ));
        }
    }
    let detail = if fallback.is_empty() {
        format!("{copies} copies")
    } else {
        format!("{copies} copies · falling back: {}", fallback.join(", "))
    };
    out.push(check("setup", "skill copies", true, detail, None));
}

fn migration_files(apps_home: &Path, db: Db) -> usize {
    std::fs::read_dir(apps_home.join("db/migrations").join(db.name()))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "sql"))
                .count()
        })
        .unwrap_or(0)
}

async fn db_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let Some(settings) = ctx.db_settings().await else {
        out.push(check(
            "db",
            "Postgres",
            false,
            "embedded Postgres is not running",
            Some(DB_FIX),
        ));
        return;
    };
    for db in [Db::App, Db::Memory, Db::Kg] {
        let name = format!("Postgres {}", db.name());
        let pool =
            match tokio::time::timeout(DB_CONNECT_TIMEOUT, tting_os_db::connect(&settings, db))
                .await
            {
                Ok(Ok(p)) => p,
                Ok(Err(e)) => {
                    out.push(check("db", name, false, e.to_string(), Some(DB_FIX)));
                    continue;
                }
                Err(_) => {
                    out.push(check(
                        "db",
                        name,
                        false,
                        "connection timed out",
                        Some(DB_FIX),
                    ));
                    continue;
                }
            };
        let applied: Result<(i64, i64), _> =
            sqlx::query_as("SELECT count(*)::bigint, count(*) FILTER (WHERE NOT success)::bigint FROM _sqlx_migrations").fetch_one(&pool).await;
        let files = migration_files(&ctx.paths.apps_home, db);
        match applied {
            Ok((n, failed)) => {
                let ok = failed == 0 && (files == 0 || n as usize >= files);
                out.push(check(
                    "db",
                    name,
                    ok,
                    format!(
                        "migrations {n}/{files}{}",
                        if failed > 0 {
                            format!(" · failed {failed}")
                        } else {
                            String::new()
                        }
                    ),
                    Some(SERVER_FIX),
                ));
            }
            Err(e) => out.push(check(
                "db",
                name,
                false,
                format!("no migrations table: {e}"),
                Some(SERVER_FIX),
            )),
        }
        pool.close().await;
    }
}

async fn health_checks(out: &mut Vec<Check>) {
    let client = reqwest::Client::builder()
        .timeout(HEALTH_TIMEOUT)
        .build()
        .expect("client");
    for (name, base) in [
        ("app server", tting_os_base::ports::app_base_url()),
        ("memory server", tting_os_base::ports::memory_base_url()),
    ] {
        let r = client.get(format!("{base}/api/v1/health")).send().await;
        match r {
            Ok(r) if r.status().is_success() => {
                let v: Value = r.json().await.unwrap_or(Value::Null);
                let db = v["db"].as_bool().unwrap_or(false);
                out.push(check(
                    "servers",
                    name,
                    db,
                    format!("{base} v{} db={db}", v["version"].as_str().unwrap_or("?")),
                    Some(DB_FIX),
                ));
            }
            Ok(r) => out.push(check(
                "servers",
                name,
                false,
                format!("{base} HTTP {}", r.status()),
                Some(SERVER_FIX),
            )),
            Err(_) => out.push(check(
                "servers",
                name,
                false,
                format!("{base} not responding"),
                Some(SERVER_FIX),
            )),
        }
    }
}

fn cli_checks(out: &mut Vec<Check>) {
    for (name, required, fix) in CLIS {
        let p = tting_os_model::resolve_cli_bin(name);
        let found = p.is_absolute() && p.is_file();
        let detail = if found {
            p.display().to_string()
        } else if required {
            "not found".into()
        } else {
            "not installed (optional)".into()
        };
        // 선택 CLI 는 없어도 ok 지만 설치 명령은 보여 준다.
        let mut c = check("cli", name, found || !required, detail, None);
        if !found {
            c.fix = Some(fix.to_string());
        }
        out.push(c);
    }
}

fn vault_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let cfg = ctx.config();
    for name in cfg.vaults.keys() {
        let dir = ctx.paths.vault_dir(name);
        let fix = format!("mkdir -p '{}'", dir.display());
        out.push(check(
            "vault",
            name.clone(),
            dir.is_dir(),
            dir.display().to_string(),
            Some(&fix),
        ));
    }
}

async fn scalar(pool: &PgPool, sql: &str) -> Option<i64> {
    sqlx::query_scalar::<_, i64>(sql).fetch_one(pool).await.ok()
}

async fn queue_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let Ok(pool) = ctx.app() else {
        out.push(check("queues", "queues", false, "no app DB", Some(DB_FIX)));
        return;
    };
    let q = [
        (
            "stuck outputs",
            "SELECT count(*)::bigint FROM outputs WHERE state = 'queued' AND created_at < now() - interval '10 minutes'",
            0,
            "Settings → Outputs (check outputs.enabled)",
        ),
        (
            "stuck queued runs",
            "SELECT count(*)::bigint FROM runs WHERE state = 'queued' AND COALESCE(start_after, now()) < now() - interval '30 minutes'",
            0,
            "tting-os work overview",
        ),
        (
            "knowledge candidate backlog",
            "SELECT count(*)::bigint FROM knowledge_candidates WHERE status = 'candidate' AND created_at < now() - interval '7 days'",
            50,
            "Review candidates on the Check screen",
        ),
    ];
    for (name, sql, max, fix) in q {
        match scalar(pool, sql).await {
            Some(n) => out.push(check("queues", name, n <= max, format!("{n}"), Some(fix))),
            None => out.push(check("queues", name, true, "no table (skipped)", None)),
        }
    }
    if let Some(n) = scalar(pool, "SELECT count(*)::bigint FROM outputs WHERE state = 'failed' AND created_at > now() - interval '24 hours'").await {
        out.push(check("outputs", "failed outputs (24h)", n == 0, format!("{n}"), Some("Settings → Outputs")));
    }
    let cfg = ctx.config();
    let detail = if cfg.outputs.enabled {
        "on"
    } else {
        "off — all held"
    };
    out.push(check("outputs", "outputs switch", true, detail, None));
}

/// 지식 피드백이 쌓은 TBox·스킬 개선 제안 (`~/.tting/data/proposals/<날짜>.md` 의 `## N.` 제목 수).
/// 실패가 아니라 알림이라 항상 ok.
fn proposal_check(paths: &Paths, out: &mut Vec<Check>) {
    let (n, latest) = count_proposals(&paths.home.join("data").join("proposals"));
    let detail = match latest {
        Some(d) if n > 0 => format!("{n} (latest {d})"),
        _ => "none".into(),
    };
    out.push(check(
        "knowledge",
        "improvement proposals",
        true,
        detail,
        Some("Check screen → proposals"),
    ));
}

fn count_proposals(dir: &Path) -> (usize, Option<String>) {
    let mut n = 0;
    let mut latest: Option<String> = None;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(date) = name.strip_suffix(".md") else {
            continue;
        };
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        n += text
            .lines()
            .filter(|l| {
                l.strip_prefix("## ")
                    .and_then(|r| r.split_once(". "))
                    .is_some_and(|(k, _)| k.chars().all(|c| c.is_ascii_digit()))
            })
            .count();
        if latest.as_deref().is_none_or(|l| date > l) {
            latest = Some(date.to_string());
        }
    }
    (n, latest)
}

/// 전체 진단.
async fn run(ctx: &Ctx) -> Vec<Check> {
    let mut out = Vec::new();
    setup_checks(&ctx.paths, &mut out);
    skill_copy_checks(ctx, &mut out);
    db_checks(ctx, &mut out).await;
    health_checks(&mut out).await;
    cli_checks(&mut out);
    vault_checks(ctx, &mut out);
    let problem = tting_os_plugins::registry_problem();
    out.push(check(
        "plugins",
        "Plugin registry",
        problem.is_none(),
        problem.unwrap_or_else(|| "signature verified".into()),
        Some("Plugins → refresh. The last verified registry stays in use."),
    ));
    queue_checks(ctx, &mut out).await;
    proposal_check(&ctx.paths, &mut out);
    let plan = ctx.config().loop_plan("db_backup");
    let (ok, detail) = if plan.enabled {
        backup::age_check(&ctx.paths, plan.every)
    } else {
        (true, "off (Settings → Batches)".to_string())
    };
    out.push(check(
        "backup",
        "DB backup",
        ok,
        detail,
        Some("tting-os backup"),
    ));
    out
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "doctor.run", |c, _: NoArgs| async move {
        Ok(json!({"checks": run(&c).await}))
    });
    r.handle(&ctx, "doctor.backup", |c, _: NoArgs| async move {
        let settings = c
            .db_settings()
            .await
            .ok_or_else(|| AppError::unavailable("database is not running"))?;
        let target = backup::Target::new(settings, &c.paths.apps_home);
        let paths = c.paths.clone();
        let dir =
            tokio::task::spawn_blocking(move || backup::backup(&paths, &target, backup::KEEP))
                .await
                .map_err(AppError::internal)??;
        Ok(json!({"dir": dir, "items": backup::list(&c.paths)}))
    });
    r.handle(&ctx, "settings.loops", |c, _: NoArgs| async move {
        Ok(loops::view(&c))
    });
    r.handle(
        &ctx,
        "settings.set_loop",
        |c, a: loops::LoopArgs| async move { loops::set(&c, a) },
    );
    r.handle(&ctx, "skills.get", |c, a: prompts::SkillArgs| async move {
        prompts::get(&c, &a.id)
    });
    r.handle(&ctx, "skills.save", |c, a: prompts::SaveArgs| async move {
        prompts::save(&c, a)
    });
    r.handle(
        &ctx,
        "skills.reset",
        |c, a: prompts::SkillArgs| async move { prompts::reset(&c, &a.id) },
    );
    r
}

/// 앱 MCP 도구 없음.
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

/// 주기 루프: DB 백업 (진단은 데스크톱이 doctor.run 을 부른다).
/// 기동 직후는 건너뛰고, 1시간마다 마지막 백업 나이를 본다.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let started = std::time::Instant::now();
    tting_os_runtime::every("db-backup", BACKUP_CHECK_EVERY, move || {
        let c = ctx.clone();
        async move {
            let plan = c.config().loop_plan("db_backup");
            if started.elapsed() < BACKUP_START_DELAY || c.app_db.is_none() || !plan.enabled {
                return Ok(());
            }
            let Some(settings) = c.db_settings().await else {
                return Ok(());
            };
            let target = backup::Target::new(settings, &c.paths.apps_home);
            backup::tick(c.paths.clone(), target, plan.every).await
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tting_os_config::Config;

    #[tokio::test]
    async fn offline_doctor_has_fixes() {
        let home = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_test(
            Paths::at(home.path(), home.path()),
            Config::default(),
            None,
            None,
            None,
        );
        let checks = run(&ctx).await;
        let names: Vec<&str> = checks.iter().map(|c| c.group).collect();
        for g in ["setup", "db", "servers", "cli", "vault", "queues"] {
            assert!(names.contains(&g), "{g}");
        }
        assert!(
            checks.iter().filter(|c| !c.ok).all(|c| c.fix.is_some()),
            "실패에는 fix 가 붙는다"
        );
        let rpc = rpc(ctx.clone());
        let l = rpc.call("settings.loops", json!({})).await.unwrap();
        assert!(!l["items"].as_array().unwrap().is_empty());
    }
}

#[cfg(test)]
mod proposal_tests {
    #[test]
    fn counts_numbered_headings_only() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("2026-12-01.md"),
            "# 제안\n## 1. a\n```\n## 패치\n```\n## 2. b\n",
        )
        .unwrap();
        std::fs::write(d.path().join("2026-12-05.md"), "## 1. c\n").unwrap();
        assert_eq!(
            super::count_proposals(d.path()),
            (3, Some("2026-12-05".into()))
        );
        assert_eq!(super::count_proposals(&d.path().join("none")), (0, None));
    }
}
