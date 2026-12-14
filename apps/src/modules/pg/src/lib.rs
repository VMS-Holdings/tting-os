//! 내장 PostgreSQL. 데스크톱이 서버들보다 먼저 띄우고, 앱을 끝낼 때 내린다.
//!
//! - 데이터는 `~/.tting/data/pg`, TCP 는 127.0.0.1:`db.port` 에만 연다.
//! - 비밀번호는 기동마다 무작위로 만들어 메모리에만 둔다. 바꾸는 접속은 그 사용자만 들어갈 수 있는
//!   로컬 소켓(trust)으로 하고, TCP 는 `scram-sha-256` 비밀번호로만 받는다.
//! - 첫 기동에 initdb · DB 3개(`app` · `memory` · `kg`) · 롤(`kg_sync` · `kg_read`) · `vector` 확장을 만든다.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tting_os_base::{AppError, AppResult};

pub mod migrate;

pub const SUPERUSER: &str = "tting_os";
pub const DATABASES: [&str; 3] = ["app", "memory", "kg"];

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// 사이드카 `bin` 폴더를 찾는다: 앱 묶음 `<자원>/pg/bin` → 개발 `apps/.cache/pg/pg/bin`.
pub fn find_bin(apps_home: &Path) -> Option<PathBuf> {
    [
        apps_home.join("pg").join("bin"),
        apps_home.join(".cache").join("pg").join("pg").join("bin"),
    ]
    .into_iter()
    .find(|d| d.join(exe("postgres")).is_file())
}

pub struct Options {
    pub bin: PathBuf,
    pub data: PathBuf,
    /// 로컬 소켓 폴더 (그 사용자만 들어갈 수 있어야 한다).
    pub socket_dir: PathBuf,
    pub port: u16,
    pub log: PathBuf,
}

/// 떠 있는 내장 Postgres. `pg_ctl` 로 띄운다 — Windows 관리자 계정에서도 권한을 낮춰 띄워 준다.
pub struct Embedded {
    opts: Options,
    password: String,
}

impl Embedded {
    /// 이번 기동의 비밀번호. 서버 프로세스에만 넘긴다.
    pub fn password(&self) -> &str {
        &self.password
    }
    pub fn port(&self) -> u16 {
        self.opts.port
    }

    pub fn stop(self) {
        if !pg_ctl_stop(&self.opts)
            && let Some(pid) = postmaster_pid(&self.opts.data)
        {
            let _ = tting_os_platform::kill_tree(pid, Duration::from_secs(5));
        }
    }

    pub fn is_running(&self) -> bool {
        postmaster_pid(&self.opts.data).is_some_and(process_alive)
    }
}

pub fn start(opts: Options) -> AppResult<Embedded> {
    for d in [&opts.data, &opts.socket_dir] {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
        tting_os_platform::set_private_permissions(d)?;
    }
    if let Some(dir) = opts.log.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    if !opts.data.join("PG_VERSION").is_file() {
        initdb(&opts)?;
    }
    write_hba(&opts.data)?;
    stop_leftover(&opts);
    clear_stale_pid(&opts.data);

    write_settings(&opts)?;
    let mut cmd = Command::new(opts.bin.join(exe("pg_ctl")));
    cmd.arg("start")
        .arg("-D")
        .arg(&opts.data)
        .arg("-l")
        .arg(&opts.log)
        .args(["-w", "-t", "30"])
        // 파이프로 받지 않는다: Windows 에서는 postgres 가 핸들을 물려받아 읽기가 끝나지 않는다. 원인은 로그에서 본다.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    tting_os_platform::prepare_command(&mut cmd);
    let status = cmd
        .status()
        .map_err(|e| AppError::unavailable(format!("pg_ctl start failed: {e}")))?;
    if !status.success() {
        return Err(AppError::unavailable(format!(
            "postgres did not start: {}",
            log_tail(&opts.log)
        )));
    }

    let password = random_password()?;
    let mut me = Embedded { opts, password };
    me.wait_ready(Duration::from_secs(30))?;
    me.prepare()?;
    Ok(me)
}

fn initdb(opts: &Options) -> AppResult<()> {
    // 처음 비밀번호는 아무도 쓰지 않는다 (기동마다 새로 정한다).
    let pwfile = opts.data.with_extension("pw.tmp");
    std::fs::write(&pwfile, random_password()?).map_err(AppError::internal)?;
    tting_os_platform::set_private_permissions(&pwfile)?;
    let mut cmd = Command::new(opts.bin.join(exe("initdb")));
    cmd.arg("-D")
        .arg(&opts.data)
        .args([
            "-U",
            SUPERUSER,
            "-E",
            "UTF8",
            "--locale=C",
            "--auth-host=scram-sha-256",
            "--auth-local=trust",
        ])
        // 문자 분류만 UTF-8 로 둔다: C 면 pg_trgm 이 한글 · 일본어를 단어로 보지 않는다.
        .arg(format!("--lc-ctype={}", tting_os_platform::pg_utf8_ctype()))
        .arg(format!("--pwfile={}", pwfile.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    tting_os_platform::prepare_command(&mut cmd);
    let out = cmd.output().map_err(AppError::internal);
    let _ = std::fs::remove_file(&pwfile);
    let out = out?;
    if !out.status.success() {
        return Err(AppError::unavailable(format!(
            "initdb failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(())
}

/// 서버 설정은 데이터 폴더의 `tting-os.conf` 로 넘긴다 (명령줄 따옴표 · 경로 공백 문제를 피한다).
fn write_settings(opts: &Options) -> AppResult<()> {
    let esc = |p: &Path| p.to_string_lossy().replace('\\', "/").replace('\'', "''");
    let conf = format!(
        "# tting-os 가 기동마다 다시 쓴다. 고치지 말 것.\n\
         port = {}\n\
         listen_addresses = '127.0.0.1'\n\
         unix_socket_directories = '{}'\n\
         jit = off\n",
        opts.port,
        esc(&opts.socket_dir)
    );
    std::fs::write(opts.data.join("tting-os.conf"), conf).map_err(AppError::internal)?;
    let main = opts.data.join("postgresql.conf");
    let text = std::fs::read_to_string(&main).map_err(AppError::internal)?;
    let line = "include_if_exists = 'tting-os.conf'";
    if !text.contains(line) {
        std::fs::write(&main, format!("{text}\n{line}\n")).map_err(AppError::internal)?;
    }
    Ok(())
}

fn pg_ctl_stop(opts: &Options) -> bool {
    let mut cmd = Command::new(opts.bin.join(exe("pg_ctl")));
    cmd.arg("stop")
        .arg("-D")
        .arg(&opts.data)
        .args(["-m", "fast", "-w", "-t", "20"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    tting_os_platform::prepare_command(&mut cmd);
    cmd.status().is_ok_and(|s| s.success())
}

fn postmaster_pid(data: &Path) -> Option<u32> {
    std::fs::read_to_string(data.join("postmaster.pid"))
        .ok()?
        .lines()
        .next()?
        .trim()
        .parse()
        .ok()
}

/// 기동 실패 때 원인을 보이려고 로그 끝 몇 줄을 붙인다 (로그에는 비밀번호가 없다).
fn log_tail(log: &Path) -> String {
    let t = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = t.lines().rev().take(5).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// 로컬 소켓은 그 사용자만(trust), TCP 는 루프백 + 비밀번호만.
fn write_hba(data: &Path) -> AppResult<()> {
    let hba = format!(
        "# tting-os 가 기동마다 다시 쓴다. 고치지 말 것.\n\
         local all {SUPERUSER} trust\n\
         host all all 127.0.0.1/32 scram-sha-256\n"
    );
    std::fs::write(data.join("pg_hba.conf"), hba).map_err(AppError::internal)
}

/// 앞서 앱이 죽어 남은 postgres 가 이 데이터 폴더로 떠 있으면 내린다 (새 비밀번호로 다시 띄우기 위해).
fn stop_leftover(opts: &Options) {
    if postmaster_pid(&opts.data).is_some_and(process_alive) {
        pg_ctl_stop(opts);
    }
}

/// 앱이 죽어 남은 postmaster.pid 는 지운다 (그 프로세스가 살아 있으면 postgres 가 알아서 거절한다).
fn clear_stale_pid(data: &Path) {
    let pid = data.join("postmaster.pid");
    let Ok(text) = std::fs::read_to_string(&pid) else {
        return;
    };
    let alive = text
        .lines()
        .next()
        .and_then(|l| l.trim().parse::<u32>().ok())
        .is_some_and(process_alive);
    if !alive {
        let _ = std::fs::remove_file(&pid);
    }
}

fn process_alive(pid: u32) -> bool {
    // 우리 자신의 PID 와 같으면 재사용된 번호라 죽은 것으로 본다.
    pid != std::process::id() && tting_os_platform::pid_alive(pid)
}

impl Embedded {
    fn psql(&self, db: &str, sql: &str) -> AppResult<String> {
        let mut out = Vec::new();
        self.psql_lines(db, sql, |l| {
            out.push(l.to_string());
            Ok(())
        })?;
        Ok(out.join("\n").trim().to_string())
    }

    /// 결과를 줄마다 `f` 에 넘긴다. 표 하나를 통째로 읽어도 메모리에 다 올리지 않는다.
    pub(crate) fn psql_lines(
        &self,
        db: &str,
        sql: &str,
        mut f: impl FnMut(&str) -> AppResult<()>,
    ) -> AppResult<()> {
        use std::io::{BufRead, Read, Write};
        let mut cmd = Command::new(self.opts.bin.join(exe("psql")));
        cmd.args(["-X", "-q", "-t", "-A", "-v", "ON_ERROR_STOP=1"])
            .arg("-h")
            .arg(&self.opts.socket_dir)
            .args([
                "-p",
                &self.opts.port.to_string(),
                "-U",
                SUPERUSER,
                "-d",
                db,
                "-f",
                "-",
            ])
            .env("PGCLIENTENCODING", "UTF8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        tting_os_platform::prepare_command(&mut cmd);
        let mut child = cmd.spawn().map_err(AppError::internal)?;
        {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| AppError::internal("psql stdin"))?;
            stdin
                .write_all(sql.as_bytes())
                .map_err(AppError::internal)?;
        }
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::internal("psql stdout"))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| AppError::internal("psql stderr"))?;
        let err_reader = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s);
            s
        });
        let mut read = Ok(());
        for line in std::io::BufReader::new(stdout).lines() {
            match line.map_err(AppError::internal).and_then(|l| f(&l)) {
                Ok(()) => {}
                Err(e) => {
                    read = Err(e);
                    let _ = child.kill();
                    break;
                }
            }
        }
        let status = child.wait().map_err(AppError::internal)?;
        let err = err_reader.join().unwrap_or_default();
        read?;
        if !status.success() {
            return Err(AppError::unavailable(format!(
                "psql failed: {}",
                err.trim()
            )));
        }
        Ok(())
    }

    fn wait_ready(&mut self, limit: Duration) -> AppResult<()> {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if !self.is_running() {
                return Err(AppError::unavailable(format!(
                    "postgres exited during start: {}",
                    log_tail(&self.opts.log)
                )));
            }
            if self.psql("postgres", "SELECT 1").is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(AppError::unavailable("postgres did not become ready"))
    }

    /// 비밀번호 바꾸기 · DB · 롤 · 확장 (멱등).
    fn prepare(&self) -> AppResult<()> {
        // 비밀번호는 인자가 아니라 표준 입력으로만 넘긴다 (프로세스 목록에 보이지 않게).
        self.psql(
            "postgres",
            &format!(
                "ALTER ROLE {SUPERUSER} WITH PASSWORD '{}';\n",
                self.password
            ),
        )?;
        let existing = self.psql("postgres", "SELECT datname FROM pg_database;")?;
        for db in DATABASES {
            if !existing.lines().any(|l| l.trim() == db) {
                self.psql("postgres", &format!("CREATE DATABASE {db};"))?;
            }
        }
        self.psql(
            "postgres",
            "DO $$ BEGIN\n\
               IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_sync') THEN CREATE ROLE kg_sync NOLOGIN; END IF;\n\
               IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_read') THEN CREATE ROLE kg_read NOLOGIN; END IF;\n\
             END $$;",
        )?;
        for db in DATABASES {
            self.psql(
                db,
                "CREATE EXTENSION IF NOT EXISTS vector; CREATE EXTENSION IF NOT EXISTS pg_trgm;",
            )?;
        }
        Ok(())
    }
}

pub fn random_password() -> AppResult<String> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(AppError::internal)?;
    Ok(hex::encode(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_random_hex() {
        let a = random_password().unwrap();
        let b = random_password().unwrap();
        assert_eq!(a.len(), 48);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn hba_is_loopback_only() {
        let d = tempfile::tempdir().unwrap();
        write_hba(d.path()).unwrap();
        let t = std::fs::read_to_string(d.path().join("pg_hba.conf")).unwrap();
        assert!(t.contains("127.0.0.1/32 scram-sha-256"));
        assert!(!t.contains("0.0.0.0"));
        assert!(!t.contains("host all all ::"));
    }
}
