//! DB 백업 · 복원 — `pg_dump`(내장이면 사이드카 것) → `~/.tting/data/backup/<날짜>/<db>.sql.gz` (07 §7).
//! CLI(`tting-os db backup|restore`)와 앱 서버의 하루 한 번 루프가 같이 쓴다.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_config::{DbMode, DbSettings, Paths};

/// 백업하는 DB
pub const DBS: [&str; 3] = ["app", "memory", "kg"];
/// 기본 보관 개수 (날짜 폴더)
pub const KEEP: usize = 7;
/// 이보다 오래되면 doctor 실패 (백업 간격의 두 배가 더 길면 그것)
const STALE: Duration = Duration::from_secs(48 * 3600);

/// 백업 · 복원이 붙는 Postgres. 내장이면 사이드카의 `pg_dump` · `psql`, 외부면 PATH 의 것을 쓴다.
#[derive(Debug, Clone)]
pub struct Target {
    pub bin_dir: Option<PathBuf>,
    pub settings: DbSettings,
}

impl Target {
    pub fn new(settings: DbSettings, apps_home: &Path) -> Self {
        let bin_dir = match settings.mode {
            DbMode::Embedded => tting_os_pg::find_bin(apps_home),
            DbMode::External => None,
        };
        Self { bin_dir, settings }
    }

    fn tool(&self, name: &str) -> PathBuf {
        match &self.bin_dir {
            Some(d) => d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            None => tting_os_platform::resolve_bin(name),
        }
    }

    /// 접속 인자를 채운 명령. 비밀번호는 자식 환경으로만 넘긴다.
    fn cmd(&self, name: &str) -> Command {
        let mut c = Command::new(self.tool(name));
        tting_os_platform::prepare_command(&mut c);
        c.env("PGPASSWORD", &self.settings.password).args([
            "-h",
            self.settings.host(),
            "-p",
            &self.settings.effective_port().to_string(),
            "-U",
            self.settings.user(),
        ]);
        c
    }

    fn database(&self, db: &str) -> String {
        self.settings.database(db)
    }
}

pub fn root(paths: &Paths) -> PathBuf {
    paths.data_dir().join("backup")
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// 날짜 폴더 이름 (YYYY-MM-DD)
fn is_day(name: &str) -> bool {
    name.len() == 10 && chrono::NaiveDate::parse_from_str(name, "%Y-%m-%d").is_ok()
}

/// 백업 폴더 목록 (오래된 순)
pub fn list(paths: &Paths) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root(paths))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.join("manifest.json").is_file()
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(is_day)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// 마지막 백업 폴더와 만든 시각
pub fn last(paths: &Paths) -> Option<(PathBuf, SystemTime)> {
    let dir = list(paths).pop()?;
    let t = std::fs::metadata(dir.join("manifest.json"))
        .and_then(|m| m.modified())
        .ok()?;
    Some((dir, t))
}

/// pg_dump 3개 → 오늘 날짜 폴더 (같은 날 다시 하면 덮어쓴다) · `keep` 개만 남긴다.
pub fn backup(paths: &Paths, t: &Target, keep: usize) -> AppResult<PathBuf> {
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let dir = backup_named(paths, t, &day)?;
    prune(paths, keep);
    Ok(dir)
}

/// 복원 직전 안전 백업 (`pre-restore-<시각>`, 보관 개수에 세지 않는다)
pub fn backup_pre_restore(paths: &Paths, t: &Target) -> AppResult<PathBuf> {
    let name = format!(
        "pre-restore-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    backup_named(paths, t, &name)
}

fn backup_named(paths: &Paths, t: &Target, day: &str) -> AppResult<PathBuf> {
    let base = root(paths);
    std::fs::create_dir_all(&base).map_err(AppError::internal)?;
    let tmp = base.join(format!(".tmp-{day}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(AppError::internal)?;
    let res = (|| {
        let mut sizes = serde_json::Map::new();
        for db in DBS {
            let file = tmp.join(format!("{db}.sql.gz"));
            dump_one(t, db, &file)?;
            let n = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
            sizes.insert(db.into(), json!(n));
        }
        let manifest = json!({
            "created_at": chrono::Local::now().to_rfc3339(),
            "host": t.settings.host(),
            "dbs": DBS,
            "bytes": sizes,
            "format": "pg_dump plain --no-owner, gzip",
        });
        std::fs::write(
            tmp.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).map_err(AppError::internal)?,
        )
        .map_err(AppError::internal)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let dir = base.join(day);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&tmp, &dir).map_err(AppError::internal)?;
    Ok(dir)
}

fn dump_one(t: &Target, db: &str, file: &Path) -> AppResult<()> {
    let mut child = t
        .cmd("pg_dump")
        .args(["--no-owner", "-d", &t.database(db)])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AppError::unavailable(format!("pg_dump failed to start: {e}")))?;
    let mut out = child.stdout.take().expect("stdout");
    let f = std::fs::File::create(file).map_err(AppError::internal)?;
    let mut gz = GzEncoder::new(f, Compression::default());
    std::io::copy(&mut out, &mut gz).map_err(AppError::internal)?;
    gz.finish().map_err(AppError::internal)?;
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let st = child.wait().map_err(AppError::internal)?;
    if !st.success() {
        return Err(AppError::internal(format!(
            "pg_dump {db} failed: {}",
            err.trim()
        )));
    }
    Ok(())
}

fn prune(paths: &Paths, keep: usize) {
    let all = list(paths);
    if all.len() > keep {
        for d in &all[..all.len() - keep] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn psql(t: &Target, db: &str, sql: &str) -> AppResult<()> {
    let o = t
        .cmd("psql")
        .args(["-d", db, "-v", "ON_ERROR_STOP=1", "-q", "-c", sql])
        .output()
        .map_err(|e| AppError::unavailable(format!("psql failed to start: {e}")))?;
    if !o.status.success() {
        return Err(AppError::internal(format!(
            "psql failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )));
    }
    Ok(())
}

/// `<dir>/<from>.sql.gz` 를 DB `into` 로 복원한다. `into` 는 지우고 새로 만든다 (위험).
pub fn restore_one(t: &Target, dir: &Path, from: &str, into: &str) -> AppResult<()> {
    if !DBS.contains(&from) {
        return Err(AppError::invalid(format!(
            "database must be app · memory · kg: {from}"
        )));
    }
    if !valid_name(into) || into == "postgres" || into == tting_os_pg::SUPERUSER {
        return Err(AppError::invalid(format!(
            "invalid restore target name: {into}"
        )));
    }
    let file = dir.join(format!("{from}.sql.gz"));
    let f = std::fs::File::open(&file)
        .map_err(|e| AppError::not_found(format!("{}: {e}", file.display())))?;
    psql(
        t,
        "postgres",
        &format!("DROP DATABASE IF EXISTS \"{into}\" WITH (FORCE)"),
    )?;
    psql(t, "postgres", &format!("CREATE DATABASE \"{into}\""))?;
    let mut child = t
        .cmd("psql")
        .args(["-d", into, "-v", "ON_ERROR_STOP=1", "-q"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AppError::unavailable(format!("psql failed to start: {e}")))?;
    {
        let mut stdin = child.stdin.take().expect("stdin");
        let mut gz = GzDecoder::new(f);
        std::io::copy(&mut gz, &mut stdin).map_err(AppError::internal)?;
        stdin.flush().map_err(AppError::internal)?;
    }
    let o = child.wait_with_output().map_err(AppError::internal)?;
    if !o.status.success() {
        return Err(AppError::internal(format!(
            "restore {from} → {into} failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )));
    }
    Ok(())
}

/// doctor 항목용: (ok, detail). `every` = 설정의 백업 간격
pub fn age_check(paths: &Paths, every: Duration) -> (bool, String) {
    let stale = STALE.max(every * 2);
    match last(paths) {
        None => (true, "none yet — the app server makes one daily".into()),
        Some((dir, t)) => {
            let age = SystemTime::now().duration_since(t).unwrap_or_default();
            let h = age.as_secs() / 3600;
            (age <= stale, format!("{} · {h}h ago", dir.display()))
        }
    }
}

/// 서버 루프 한 번: 마지막 백업이 `every`(설정 `loops.db_backup`, 기본 20시간)보다 오래됐으면 만든다.
pub async fn tick(paths: Paths, target: Target, every: Duration) -> AppResult<()> {
    if std::env::var("TTING_OS_BACKUP").is_ok_and(|v| v == "0" || v == "off") {
        return Ok(());
    }
    if let Some((_, t)) = last(&paths)
        && SystemTime::now().duration_since(t).unwrap_or_default() < every
    {
        return Ok(());
    }
    let dir = tokio::task::spawn_blocking(move || backup(&paths, &target, KEEP))
        .await
        .map_err(AppError::internal)??;
    tracing::info!(dir = %dir.display(), "DB backup");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_listing() {
        assert!(valid_name("scratch_1"));
        assert!(!valid_name("Bad"));
        assert!(!valid_name("a;drop"));
        assert!(is_day("2026-12-12"));
        assert!(!is_day(".tmp-2026"));

        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        assert!(last(&paths).is_none());
        assert!(age_check(&paths, Duration::from_secs(20 * 3600)).0);
        for d in ["2026-12-01", "2026-12-02", "2026-12-03", "junk"] {
            let p = root(&paths).join(d);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("manifest.json"), "{}").unwrap();
        }
        assert_eq!(list(&paths).len(), 3);
        prune(&paths, 2);
        let names: Vec<String> = list(&paths)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into())
            .collect();
        assert_eq!(names, ["2026-12-02", "2026-12-03"]);
        assert!(age_check(&paths, Duration::from_secs(20 * 3600)).0);
    }
}
