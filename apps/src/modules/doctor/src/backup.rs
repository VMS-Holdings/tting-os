//! DB 백업 — `pg_dump`(내장이면 사이드카 것) → `~/.tting/data/backup/<날짜>/<db>.sql.gz`.
//! CLI(`tting-os backup`)와 앱 서버 루프가 같이 쓴다.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_config::{DbMode, DbSettings, Paths};

pub(crate) const DBS: [&str; 3] = ["app", "memory", "kg"];
/// 보관하는 날짜 폴더 수
pub(crate) const KEEP: usize = 7;
/// 이보다 오래되면 doctor 실패 (백업 간격의 두 배가 더 길면 그것)
const STALE: Duration = Duration::from_secs(48 * 3600);

/// 백업이 붙는 Postgres. 내장이면 사이드카의 `pg_dump`, 외부면 PATH 의 것을 쓴다.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub bin_dir: Option<PathBuf>,
    pub settings: DbSettings,
}

impl Target {
    pub(crate) fn new(settings: DbSettings, apps_home: &Path) -> Self {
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

pub(crate) fn root(paths: &Paths) -> PathBuf {
    paths.data_dir().join("backup")
}

fn is_day(name: &str) -> bool {
    name.len() == 10 && chrono::NaiveDate::parse_from_str(name, "%Y-%m-%d").is_ok()
}

pub(crate) fn list(paths: &Paths) -> Vec<PathBuf> {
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

pub(crate) fn last(paths: &Paths) -> Option<(PathBuf, SystemTime)> {
    let dir = list(paths).pop()?;
    let t = std::fs::metadata(dir.join("manifest.json"))
        .and_then(|m| m.modified())
        .ok()?;
    Some((dir, t))
}

/// pg_dump 3개 → 오늘 날짜 폴더 (같은 날 다시 하면 덮어쓴다) · `keep` 개만 남긴다.
pub(crate) fn backup(paths: &Paths, t: &Target, keep: usize) -> AppResult<PathBuf> {
    let day = tting_os_base::time::today_kst().to_string();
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
            "created_at": tting_os_base::time::local(chrono::Utc::now()).to_rfc3339(),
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
    let dir = base.join(&day);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&tmp, &dir).map_err(AppError::internal)?;
    prune(paths, keep);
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

/// (ok, detail). `every` = 설정의 백업 간격
pub(crate) fn age_check(paths: &Paths, every: Duration) -> (bool, String) {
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
pub(crate) async fn tick(paths: Paths, target: Target, every: Duration) -> AppResult<()> {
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
