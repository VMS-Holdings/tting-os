//! 이 컴퓨터에서 도는 호스트들: 찾기 · 띄우기 · 죽은 것 치우기 · 모두 끝내기.
//!
//! `data/runtime/cli-hosts/<id>/` 에 호스트마다 `host.json`(주소)과 `clis.json`(맡은 CLI 의 PID)이 있다.
//! 실행 파일은 `data/runtime/cli-host-bin/<내용 해시>/` 의 사본으로 띄운다: 업데이트가 앱 묶음을 바꾸거나
//! (macOS) 돌고 있는 파일을 잠가도(Windows) 옛 호스트가 계속 돌고 설치도 막지 않는다.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::{
    LocalStream, connect_local, kill_tree, pid_alive, process_mark, set_executable,
    set_private_permissions,
};

use crate::client::Conn;
use crate::proto::SessionInfo;
use crate::server::{Host, HostOptions, serve_stream};

/// 호스트 실행 파일. 비우면 따로 띄우지 않고 앱 서버 안에서 돈다.
pub const BIN_ENV: &str = "TTING_TASK_MANAGER_CLI_HOST_BIN";
const BIN: &str = "tting-task-manager-cli-host";
pub(crate) const HOST_FILE: &str = "host.json";
pub(crate) const CLIS_FILE: &str = "clis.json";
const START_WITHIN: Duration = Duration::from_secs(20);
const TRIES: usize = 3;
/// 주인을 잃은 CLI 가 스스로 끝날 시간
const SWEEP_GRACE: Duration = Duration::from_secs(3);
/// 「끝내기」에서 CLI 가 스스로 끝날 시간
const QUIT_GRACE: Duration = Duration::from_secs(5);
/// 띄우는 중인 폴더로 보는 나이
const STARTING: Duration = Duration::from_secs(60);
const LOCAL: &str = "in-process";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct HostFile {
    pub pid: u32,
    pub mark: Option<String>,
    pub build: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CliFile {
    pub pid: u32,
    pub mark: Option<String>,
}

pub fn hosts_dir(runtime: &Path) -> PathBuf {
    runtime.join("cli-hosts")
}

fn bins_dir(runtime: &Path) -> PathBuf {
    runtime.join("cli-host-bin")
}

/// 읽는 쪽이 반쯤 쓴 파일을 보지 않게 옆에 쓰고 옮긴다.
pub(crate) fn write_json(path: &Path, v: &impl Serialize) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(v)?)?;
    std::fs::rename(tmp, path)
}

fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// 적어 둔 그 프로세스가 아직 돈다. PID 를 다른 프로세스가 물려받았으면 아니다.
fn still(pid: u32, mark: &Option<String>) -> bool {
    pid_alive(pid) && mark.is_some() && process_mark(pid) == *mark
}

fn host_dirs(runtime: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(hosts_dir(runtime)).into_iter().flatten();
    all.flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// 없어진 호스트가 남긴 것을 치운다: 이어 갈 수 없는 CLI(입출력이 끊겼다)와 폴더.
fn sweep(dir: &Path) {
    let clis: Vec<CliFile> = read_json(&dir.join(CLIS_FILE)).unwrap_or_default();
    let ending: Vec<_> = clis
        .into_iter()
        .filter(|c| still(c.pid, &c.mark))
        .map(|c| {
            tracing::info!(pid = c.pid, "ending a CLI whose host is gone");
            std::thread::spawn(move || kill_tree(c.pid, SWEEP_GRACE))
        })
        .collect();
    for t in ending {
        let _ = t.join();
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// 말이 통하지 않는 호스트를 끝내고 치운다.
fn remove(dir: &Path) {
    if let Some(h) = read_json::<HostFile>(&dir.join(HOST_FILE))
        && still(h.pid, &h.mark)
    {
        tracing::warn!(pid = h.pid, "ending a CLI host that does not answer");
        let _ = kill_tree(h.pid, SWEEP_GRACE);
    }
    sweep(dir);
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

enum Found {
    Conn(Arc<Conn>),
    Starting,
    Dead,
}

async fn reach(dir: &Path) -> Found {
    let file = dir.join(HOST_FILE);
    let Some(h) = read_json::<HostFile>(&file) else {
        let age = std::fs::metadata(dir)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        return if age.is_some_and(|a| a < STARTING) {
            Found::Starting
        } else {
            Found::Dead
        };
    };
    for i in 0..TRIES {
        let (pid, mark) = (h.pid, h.mark.clone());
        if blocking(move || still(pid, &mark)).await != Some(true) {
            break;
        }
        let conn = match connect_local(&h.endpoint).await {
            Ok(s) => Conn::open(s).await,
            Err(e) => Err(AppError::internal(e)),
        };
        match conn {
            Ok(c) => return Found::Conn(c),
            Err(e) => tracing::warn!(pid, try_no = i, error = %e, "cli host not reached"),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Found::Dead
}

/// 앱 서버가 붙은 호스트들. 새 CLI 는 지금 판의 호스트가, 이미 도는 CLI 는 그것을 띄운 호스트가 맡는다.
pub struct Hosts {
    runtime: PathBuf,
    bin: Option<PathBuf>,
    conns: Mutex<Vec<Arc<Conn>>>,
    /// 새 CLI 를 맡길 호스트의 판
    build: Mutex<Option<String>>,
    starting: tokio::sync::Mutex<()>,
}

/// 환경 변수, 없으면 이 실행 파일 옆.
fn find_bin() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(BIN_ENV) {
        return (!p.is_empty()).then(|| PathBuf::from(p));
    }
    let name = format!("{BIN}{}", std::env::consts::EXE_SUFFIX);
    let near = std::env::current_exe().ok()?.with_file_name(name);
    near.is_file().then_some(near)
}

impl Hosts {
    /// `runtime` 은 셋업 폴더의 `data/runtime`.
    pub fn new(runtime: PathBuf) -> Self {
        Self::with_bin(runtime, find_bin())
    }

    pub fn with_bin(runtime: PathBuf, bin: Option<PathBuf>) -> Self {
        Self {
            runtime,
            bin,
            conns: Mutex::new(Vec::new()),
            build: Mutex::new(None),
            starting: tokio::sync::Mutex::new(()),
        }
    }

    /// 켤 때 한 번: 도는 호스트에 모두 붙어 맡은 CLI 를 돌려준다. 죽은 호스트의 CLI 는 이 안에서 끝난다.
    pub async fn discover(&self) -> Vec<(Arc<Conn>, Vec<SessionInfo>)> {
        let looks = host_dirs(&self.runtime).into_iter().map(|dir| {
            tokio::spawn(async move {
                let conn = match reach(&dir).await {
                    Found::Conn(c) => c,
                    Found::Starting => return None,
                    Found::Dead => {
                        blocking(move || remove(&dir)).await;
                        return None;
                    }
                };
                match conn.list().await {
                    Ok(l) => Some((conn, l)),
                    Err(e) => {
                        tracing::warn!(host = %conn.id, error = %e, "cli host did not list its work");
                        conn.close();
                        blocking(move || remove(&dir)).await;
                        None
                    }
                }
            })
        });
        let mut out = Vec::new();
        for l in looks.collect::<Vec<_>>() {
            if let Ok(Some((conn, list))) = l.await {
                self.conns.lock().expect("conns").push(conn.clone());
                out.push((conn, list));
            }
        }
        out
    }

    /// 새 CLI 를 맡길 호스트. 없으면 띄운다.
    pub async fn current(&self) -> Arc<Conn> {
        let _one = self.starting.lock().await;
        if let Some(c) = self.ready() {
            return c;
        }
        let conn = match &self.bin {
            Some(bin) => match self.launch(bin.clone()).await {
                Ok(c) => {
                    *self.build.lock().expect("build") = Some(c.build.clone());
                    c
                }
                Err(e) => {
                    // 새 CLI 의 판으로 기억하지 않는다: 다음 CLI 에서 다시 띄워 본다
                    tracing::error!(error = %e, "cli host not started; this CLI will end with the app server");
                    local().await
                }
            },
            None => {
                *self.build.lock().expect("build") = Some(LOCAL.into());
                local().await
            }
        };
        self.conns.lock().expect("conns").push(conn.clone());
        conn
    }

    fn ready(&self) -> Option<Arc<Conn>> {
        let build = self.build.lock().expect("build").clone()?;
        let conns = self.conns.lock().expect("conns");
        conns
            .iter()
            .find(|c| c.build == build && !c.is_closed())
            .cloned()
    }

    async fn launch(&self, bin: PathBuf) -> AppResult<Arc<Conn>> {
        let runtime = self.runtime.clone();
        let (exe, build) = blocking(move || install(&runtime, &bin))
            .await
            .ok_or_else(|| AppError::internal("install task failed"))?
            .map_err(AppError::internal)?;
        *self.build.lock().expect("build") = Some(build.clone());
        // 같은 판이 이미 돌고 있으면 그것을 쓴다 (앱만 다시 켠 때)
        if let Some(c) = self.ready() {
            return Ok(c);
        }
        let id = ulid::Ulid::new().to_string();
        let dir = hosts_dir(&self.runtime).join(&id);
        std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
        let _ = set_private_permissions(&hosts_dir(&self.runtime));
        let mut cmd = std::process::Command::new(exe);
        tting_task_manager_platform::prepare_command(&mut cmd);
        cmd.arg("launch")
            .args([dir.as_os_str(), id.as_ref(), build.as_ref()])
            // 앱 묶음 안이나 지워질 폴더를 붙들지 않는다
            .current_dir(&self.runtime)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let launched = blocking(move || cmd.status()).await;
        match launched {
            Some(Ok(s)) if s.success() => {}
            Some(Ok(s)) => return Err(AppError::unavailable(format!("cli host launcher: {s}"))),
            Some(Err(e)) => return Err(AppError::internal(e)),
            None => return Err(AppError::internal("launch task failed")),
        }
        let until = Instant::now() + START_WITHIN;
        while !dir.join(HOST_FILE).is_file() {
            if Instant::now() > until {
                return Err(AppError::unavailable("the CLI host did not start in time"));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        match reach(&dir).await {
            Found::Conn(c) => Ok(c),
            _ => Err(AppError::unavailable(
                "the CLI host started but does not answer",
            )),
        }
    }

    /// CLI 하나가 끝났다. 옛 판의 호스트가 맡은 일이 없으면 놓아 준다: 스스로 끝난다.
    pub fn release(&self, conn: &Arc<Conn>) {
        let current = self.build.lock().expect("build").clone();
        if conn.is_idle() && current.is_none_or(|b| b != conn.build) {
            self.drop_conn(conn);
        }
    }

    fn drop_conn(&self, conn: &Arc<Conn>) {
        conn.close();
        self.conns
            .lock()
            .expect("conns")
            .retain(|c| !Arc::ptr_eq(c, conn));
    }

    /// 통로가 끊겼다. 호스트와 그 CLI 가 남아 있지 않게 치운 뒤에 `true`.
    /// 다른 앱 서버가 가져간 것이면 손대지 않고 `false`.
    pub async fn lost(&self, conn: &Arc<Conn>) -> bool {
        self.drop_conn(conn);
        if conn.is_taken() {
            return false;
        }
        let dir = hosts_dir(&self.runtime).join(&conn.id);
        blocking(move || remove(&dir)).await;
        true
    }
}

/// 앱 서버 안에서 도는 호스트. 앱 서버와 함께 끝난다.
async fn local() -> Arc<Conn> {
    let (here, there) = tokio::io::duplex(1 << 20);
    let host = Host::new(HostOptions {
        id: LOCAL.into(),
        build: LOCAL.into(),
        ..HostOptions::default()
    });
    tokio::spawn(serve_stream(host, LocalStream::new(there)));
    Conn::open(LocalStream::new(here))
        .await
        .expect("in-process host speaks the same version")
}

/// 실행 파일을 내용 해시 이름의 폴더에 둔다. (사본, 해시)
/// 파일 복사 대신 읽고 써서 내려받은 앱의 막힘 표시(quarantine)가 따라오지 않는다.
fn install(runtime: &Path, bin: &Path) -> std::io::Result<(PathBuf, String)> {
    let bytes = std::fs::read(bin)?;
    let build = hex::encode(&Sha256::digest(&bytes)[..8]);
    let root = bins_dir(runtime);
    let dir = root.join(&build);
    let exe = dir.join(format!("{BIN}{}", std::env::consts::EXE_SUFFIX));
    if !exe.is_file() {
        std::fs::create_dir_all(&dir)?;
        let _ = set_private_permissions(&root);
        let tmp = dir.join(format!("{}.new", std::process::id()));
        std::fs::write(&tmp, &bytes)?;
        set_executable(&tmp).map_err(std::io::Error::other)?;
        std::fs::rename(&tmp, &exe)?;
    }
    let used: Vec<String> = host_dirs(runtime)
        .iter()
        .filter_map(|d| read_json::<HostFile>(&d.join(HOST_FILE)))
        .map(|h| h.build)
        .collect();
    for old in std::fs::read_dir(&root)?.flatten() {
        let name = old.file_name().to_string_lossy().into_owned();
        if name != build && !used.contains(&name) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok((exe, build))
}

/// 트레이의 「끝내기」: 모든 호스트와 맡은 CLI 를 자식까지 끝내고 돌아온다. 앱 서버가 없어도 된다.
pub fn end_all(runtime: &Path) {
    let ending: Vec<_> = host_dirs(runtime)
        .into_iter()
        .map(|dir| {
            std::thread::spawn(move || {
                let ended = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .is_ok_and(|rt| {
                        rt.block_on(async {
                            match reach(&dir).await {
                                Found::Conn(c) => c.end(QUIT_GRACE).await.is_ok(),
                                _ => false,
                            }
                        })
                    });
                let host = read_json::<HostFile>(&dir.join(HOST_FILE));
                let until = Instant::now() + Duration::from_secs(3);
                while ended
                    && Instant::now() < until
                    && host.as_ref().is_some_and(|h| still(h.pid, &h.mark))
                {
                    std::thread::sleep(Duration::from_millis(50));
                }
                if dir.exists() {
                    remove(&dir);
                }
            })
        })
        .collect();
    for t in ending {
        let _ = t.join();
    }
}
