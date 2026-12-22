//! 진단(`doctor.run`)과 원본 백업. 실패 항목에는 해결 방법(`fix`)을 붙인다.

mod backup;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_config::Paths;
use tting_task_manager_db::{DbFile, Store};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
const DB_FIX: &str = "Restart tting-task-manager. If the file is damaged, restore the latest backup in ~/.tting/data/backup";
const SERVER_FIX: &str = "Restart tting-task-manager (servers migrate on start)";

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

#[derive(Clone, Copy, PartialEq)]
enum Need {
    /// 이 가운데 하나는 있어야 앱이 일한다.
    OneOf,
    Required,
    Optional,
}

/// (이름, 필요, 설치 안내). git 은 사용자 설치본을 쓴다.
const CLIS: [(&str, Need, &str); 5] = [
    (
        "claude",
        Need::OneOf,
        "https://code.claude.com/docs/en/setup",
    ),
    (
        "agy",
        Need::OneOf,
        "https://antigravity.google/docs/getting-started/?tab=cli",
    ),
    ("git", Need::Required, "https://git-scm.com/downloads"),
    ("codex", Need::Optional, "npm i -g @openai/codex (optional)"),
    (
        "gh",
        Need::Optional,
        "https://cli.github.com (GitHub connection)",
    ),
];

fn setup_checks(paths: &Paths, out: &mut Vec<Check>) {
    out.push(check(
        "setup",
        "~/.tting",
        paths.home.is_dir(),
        paths.home.display().to_string(),
        Some("Reinstall tting-task-manager"),
    ));
    let cfg_file = paths.config_file();
    match std::fs::read_to_string(&cfg_file) {
        Err(_) => out.push(check(
            "setup",
            "config.yml",
            true,
            format!("{} not created yet — using defaults", cfg_file.display()),
            None,
        )),
        Ok(t) => match tting_task_manager_config::parse(&t) {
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
        Some("Reinstall tting-task-manager (bundled resources not found)"),
    ));
}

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
        let (_, user) = tting_task_manager_skills::parse_sections(&text);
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

/// 이 프로세스가 연 원본, 아니면 읽기 전용으로 잠깐 연다. 파일이 아직 없으면 `None`.
async fn open_for_check(ctx: &Ctx, file: DbFile) -> AppResult<Option<Store>> {
    let open = match file {
        DbFile::App => &ctx.stores.app,
        DbFile::Memory => &ctx.stores.memory,
    };
    if let Some(s) = open {
        return Ok(Some(s.clone()));
    }
    let path = file.path(&ctx.paths);
    if !path.is_file() {
        return Ok(None);
    }
    Store::open_read_only(file, path).await.map(Some)
}

async fn db_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    for file in [DbFile::App, DbFile::Memory] {
        let name = file.file_name();
        let store = match open_for_check(ctx, file).await {
            Ok(Some(s)) => s,
            Ok(None) => {
                out.push(check(
                    "db",
                    name,
                    false,
                    "not created yet",
                    Some(SERVER_FIX),
                ));
                continue;
            }
            Err(e) => {
                out.push(check("db", name, false, e.to_string(), Some(DB_FIX)));
                continue;
            }
        };
        let version = store
            .read(|c| tting_task_manager_db::scalar::<u32, _>(c, "PRAGMA user_version", []))
            .await;
        let alerts = store.alerts();
        let known = file.schema_version();
        match version {
            Ok(v) => {
                let mut detail = format!("schema {v}/{known}");
                if !alerts.is_empty() {
                    let keys: Vec<&str> = alerts.iter().map(|a| a.key()).collect();
                    detail.push_str(&format!(" · {}", keys.join(", ")));
                }
                let ok = v == known && !alerts.iter().any(|a| a.is_error());
                out.push(check("db", name, ok, detail, Some(DB_FIX)));
            }
            Err(e) => out.push(check("db", name, false, e.to_string(), Some(DB_FIX))),
        }
    }
}

static HEALTH: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::loopback_client(Some(HEALTH_TIMEOUT)));

async fn health_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let ports = ctx.config().ports;
    for (name, base) in [("app server", ports.app_url())] {
        let r = HEALTH.get(format!("{base}/api/v1/health")).send().await;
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

fn installed(cli: &str) -> Option<PathBuf> {
    let p = tting_task_manager_platform::resolve_bin(cli);
    (p.is_absolute() && p.is_file()).then_some(p)
}

fn cli_checks(find: impl Fn(&str) -> Option<PathBuf>, out: &mut Vec<Check>) {
    let one = CLIS
        .iter()
        .find(|(n, need, _)| *need == Need::OneOf && find(n).is_some())
        .map(|(n, ..)| *n);
    for (name, need, fix) in CLIS {
        let path = find(name);
        let found = path.is_some();
        let required = need == Need::Required || (need == Need::OneOf && one.is_none());
        let detail = match (path, need, one) {
            (Some(p), ..) => p.display().to_string(),
            (None, Need::OneOf, Some(other)) => format!("not installed ({other} is used)"),
            (None, Need::OneOf, None) => "not found — install claude or agy".into(),
            (None, Need::Required, _) => "not found".into(),
            (None, Need::Optional, _) => "not installed (optional)".into(),
        };
        // 없어도 되는 CLI 도 설치 안내는 보여 준다.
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

/// 표가 아직 없으면(마이그레이션 전) 건너뛴다.
fn count_check(out: &mut Vec<Check>, name: &str, n: AppResult<i64>, max: i64, fix: &str) {
    match n {
        Ok(n) => out.push(check("queues", name, n <= max, format!("{n}"), Some(fix))),
        Err(e) => {
            tracing::debug!(check = name, error = %e, "doctor count skipped");
            out.push(check("queues", name, true, "no table (skipped)", None));
        }
    }
}

async fn queue_checks(ctx: &Ctx, out: &mut Vec<Check>) {
    let Ok(pool) = ctx.app_sqlite() else {
        out.push(check(
            "queues",
            "queues",
            false,
            "no app.sqlite",
            Some(DB_FIX),
        ));
        return;
    };
    count_check(
        out,
        "stuck outputs",
        tting_task_manager_outputs::stuck_queued(ctx).await,
        0,
        "Settings → Outputs",
    );
    count_check(
        out,
        "stuck queued runs",
        tting_task_manager_runs::model::stuck_queued(pool).await,
        0,
        "tting-task-manager work overview",
    );
    if let Ok(app) = ctx.app_sqlite() {
        // 후보는 판정 모델이 답하면 저절로 저장되고 14~28일이면 보관돼, 쌓여도 실패로 치지 않고 수만 보인다
        count_check(
            out,
            "knowledge waiting to be saved (over a day)",
            tting_task_manager_knowledge::memory::waiting_candidates(app).await,
            i64::MAX,
            "Settings → Models: the judge model saves them once it answers",
        );
    }
    if let Ok(n) = tting_task_manager_outputs::failed_recent(pool).await {
        out.push(check(
            "outputs",
            "failed outputs (24h)",
            n == 0,
            format!("{n}"),
            Some("Settings → Outputs"),
        ));
    }
    let cfg = ctx.config();
    let detail = if cfg.outputs.enabled {
        "on"
    } else {
        "off — all held"
    };
    out.push(check("outputs", "outputs switch", true, detail, None));
}

/// 지식 피드백이 쌓은 개선 제안(`<data>/proposals/<날짜>.md` 의 `## N.` 제목 수). 알림이라 늘 ok.
fn proposal_check(paths: &Paths, out: &mut Vec<Check>) {
    let (n, latest) = count_proposals(&paths.data_dir().join("proposals"));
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

async fn run(ctx: &Ctx) -> Vec<Check> {
    let mut out = Vec::new();
    setup_checks(&ctx.paths, &mut out);
    skill_copy_checks(ctx, &mut out);
    db_checks(ctx, &mut out).await;
    health_checks(ctx, &mut out).await;
    cli_checks(installed, &mut out);
    vault_checks(ctx, &mut out);
    let problem = tting_task_manager_plugins::registry_problem();
    out.push(check(
        "plugins",
        "Plugin registry",
        problem.is_none(),
        problem.unwrap_or_else(|| "signature verified".into()),
        Some("Plugins → refresh. The last verified registry stays in use."),
    ));
    queue_checks(ctx, &mut out).await;
    proposal_check(&ctx.paths, &mut out);
    let (ok, detail) = backup::age_check(&ctx.paths, tting_task_manager_base::time::today_kst());
    out.push(check(
        "backup",
        "DB backup",
        ok,
        detail,
        Some("tting-task-manager backup"),
    ));
    out
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "doctor.run", |c, _: NoArgs| async move {
        Ok(json!({"checks": run(&c).await}))
    });
    r.handle(&ctx, "doctor.backup", |c, _: NoArgs| async move {
        let dir = backup::backup_now(&c).await?;
        Ok(json!({"dir": dir, "items": backup::list(&c.paths)}))
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use tting_task_manager_testkit::TestCtx;

    #[tokio::test]
    async fn offline_doctor_has_fixes() {
        let t = TestCtx::new("{}");
        let checks = run(&t.ctx).await;
        let names: Vec<&str> = checks.iter().map(|c| c.group).collect();
        for g in ["setup", "db", "servers", "cli", "vault", "queues"] {
            assert!(names.contains(&g), "{g}");
        }
        assert!(
            checks.iter().filter(|c| !c.ok).all(|c| c.fix.is_some()),
            "실패에는 fix 가 붙는다"
        );
    }

    #[test]
    fn one_of_the_two_working_clis_is_enough() {
        let failed = |have: &[&str]| {
            let mut out = Vec::new();
            let find = |n: &str| have.contains(&n).then(|| PathBuf::from(n));
            cli_checks(find, &mut out);
            let bad = out.into_iter().filter(|c| !c.ok);
            bad.map(|c| c.name).collect::<Vec<_>>()
        };
        assert!(failed(&["claude", "git"]).is_empty());
        assert!(failed(&["agy", "git"]).is_empty());
        assert_eq!(failed(&["codex", "git"]), ["claude", "agy"]);
        assert_eq!(failed(&["claude"]), ["git"]);
    }

    #[test]
    fn missing_config_is_first_run_not_failure() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        setup_checks(&Paths::at(dir.path(), dir.path()), &mut out);
        let cfg = out.iter().find(|c| c.name == "config.yml").unwrap();
        assert!(cfg.ok && cfg.fix.is_none(), "{cfg:?}");
    }

    #[tokio::test]
    async fn sqlite_checks_and_backup() {
        let t = TestCtx::sqlite("{}").await;
        let checks = run(&t.ctx).await;
        let db: Vec<&Check> = checks.iter().filter(|c| c.group == "db").collect();
        assert_eq!(db.len(), 2);
        assert!(db.iter().all(|c| c.ok), "{db:?}");
        let v = rpc(t.ctx.clone())
            .call("doctor.backup", json!({}))
            .await
            .unwrap();
        let dir = std::path::PathBuf::from(v["dir"].as_str().unwrap());
        assert!(dir.join("app.sqlite").is_file() && dir.join("memory.sqlite").is_file());
        assert_eq!(v["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn counts_numbered_headings_only() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("2026-12-01.md"),
            "# 제안\n## 1. a\n```\n## 패치\n```\n## 2. b\n",
        )
        .unwrap();
        std::fs::write(d.path().join("2026-12-05.md"), "## 1. c\n").unwrap();
        assert_eq!(count_proposals(d.path()), (3, Some("2026-12-05".into())));
        assert_eq!(count_proposals(&d.path().join("none")), (0, None));
    }
}
