//! 프로세스 로그: 표준 오류와 `logs/<service>.log`(크기로 돌려 쓰기) 둘 다. 파일에는 비밀을 가린 줄만 쓴다.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// 지금 파일 + 지난 파일 `.1` ~ `.4`.
const KEEP: usize = 5;
/// whisper.cpp 는 모델을 읽을 때마다 수십 줄을 남긴다.
const DEFAULT_FILTER: &str = "info,hyper=warn,whisper_rs=warn";
const FILTER_ENV: &str = "TTING_TASK_MANAGER_LOG";
const APP: &str = "tting-task-manager";

/// `logs_dir` 가 `None` 이거나 파일을 열 수 없으면 표준 오류에만 쓴다.
pub fn init_tracing(service: &str, logs_dir: Option<&Path>) {
    let filter =
        EnvFilter::try_from_env(FILTER_ENV).unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let opened = logs_dir.map(|d| (d, RotatingFile::open(d, service)));
    let file_layer = opened
        .as_ref()
        .and_then(|(_, r)| r.as_ref().ok())
        .cloned()
        .map(|f| {
            fmt::layer()
                .with_ansi(false)
                .with_target(false)
                .with_writer(move || f.clone())
        });
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_target(false).with_writer(io::stderr))
        .with(file_layer)
        .try_init();
    if let Some((d, Err(e))) = &opened {
        tracing::warn!(dir = %d.display(), error = %e, "log file unavailable");
    }
    tracing::info!(service, "starting");
}

#[derive(Clone)]
struct RotatingFile(Arc<Mutex<State>>);

struct State {
    path: PathBuf,
    file: File,
    size: u64,
}

impl RotatingFile {
    fn open(dir: &Path, service: &str) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{service}.log"));
        continue_old_log(dir, service, &path);
        let file = append(&path)?;
        let size = file.metadata()?.len();
        Ok(Self(Arc::new(Mutex::new(State { path, file, size }))))
    }
}

/// 앱 이름이 바뀌기 전의 로그 파일이 있으면 새 이름으로 옮겨 이어 쓴다. 돌려 쓴 지난 파일도 함께 옮긴다.
fn continue_old_log(dir: &Path, service: &str, path: &Path) {
    let Some(tail) = service.strip_prefix(APP) else {
        return;
    };
    let old = dir.join(format!(
        "{}{tail}.log",
        tting_task_manager_base::legacy::NAME
    ));
    for n in 0..KEEP {
        let (from, to) = match n {
            0 => (old.clone(), path.to_path_buf()),
            n => (rotated(&old, n), rotated(path, n)),
        };
        if from.exists() && !to.exists() {
            let _ = std::fs::rename(&from, &to);
        }
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

fn rotated(path: &Path, n: usize) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

impl State {
    fn rotate(&mut self) -> io::Result<()> {
        for n in (1..KEEP).rev() {
            let from = if n == 1 {
                self.path.clone()
            } else {
                rotated(&self.path, n - 1)
            };
            if from.exists() {
                std::fs::rename(&from, rotated(&self.path, n))?;
            }
        }
        self.file = append(&self.path)?;
        self.size = 0;
        Ok(())
    }
}

impl Write for RotatingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let line = tting_task_manager_scrub::scrub(&String::from_utf8_lossy(buf));
        let mut s = self.0.lock().expect("log file lock");
        if s.size > 0 && s.size + line.len() as u64 > MAX_BYTES {
            s.rotate()?;
        }
        s.file.write_all(line.as_bytes())?;
        s.size += line.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().expect("log file lock").file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_and_scrubs() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = RotatingFile::open(dir.path(), "svc").unwrap();
        f.write_all(b"Authorization: Bearer abcdefghijklmnopqrstuvwxyz\n")
            .unwrap();
        let path = dir.path().join("svc.log");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("abcdefghijklmnop"), "{text}");

        f.0.lock().unwrap().size = MAX_BYTES;
        f.write_all(b"next\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "next\n");
        assert!(rotated(&path, 1).exists());
    }

    #[test]
    fn a_log_written_under_the_old_app_name_is_continued() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(format!(
            "{}-app-server.log",
            tting_task_manager_base::legacy::NAME
        ));
        std::fs::write(&old, "before\n").unwrap();
        std::fs::write(rotated(&old, 1), "older\n").unwrap();
        let mut f = RotatingFile::open(dir.path(), "tting-task-manager-app-server").unwrap();
        f.write_all(b"after\n").unwrap();
        let path = dir.path().join("tting-task-manager-app-server.log");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "before\nafter\n");
        assert_eq!(
            std::fs::read_to_string(rotated(&path, 1)).unwrap(),
            "older\n"
        );
        assert!(!old.exists() && !rotated(&old, 1).exists());

        std::fs::write(&old, "stray\n").unwrap();
        drop(RotatingFile::open(dir.path(), "tting-task-manager-app-server").unwrap());
        assert_eq!(
            std::fs::read_to_string(&old).unwrap(),
            "stray\n",
            "이미 새 파일이 있으면 그대로 둔다"
        );
    }
}
