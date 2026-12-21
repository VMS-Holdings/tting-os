//! 첫 실행 튜토리얼 상태 `<home>/tutorial.json` = `{ "state": "pending" | "done", "step": n }` (b07 §4-3).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tutorial {
    pub state: String,
    #[serde(default)]
    pub step: u32,
}

fn file(home: &Path) -> PathBuf {
    home.join("tutorial.json")
}

/// 처음 설치(설정 파일도 앱 DB 도 없음)면 `pending` 을 쓴다. 서버가 홈을 채우기 전에 불러야 한다.
pub fn mark_first_run(paths: &tting_task_manager_config::Paths) {
    let fresh = !paths.config_file().exists() && !paths.app_db_file().exists();
    if fresh && !file(&paths.home).exists() {
        let t = Tutorial {
            state: "pending".into(),
            step: 0,
        };
        if let Err(e) = write(&paths.home, &t) {
            tracing::warn!(error = %e, "tutorial state not written");
        }
    }
}

/// 파일이 없거나 읽을 수 없으면 `None` (보여 주지 않는다).
pub fn read(home: &Path) -> Option<Tutorial> {
    let text = std::fs::read_to_string(file(home)).ok()?;
    serde_json::from_str::<Tutorial>(&text)
        .ok()
        .filter(|t| matches!(t.state.as_str(), "pending" | "done"))
}

pub fn write(home: &Path, t: &Tutorial) -> std::io::Result<()> {
    if !matches!(t.state.as_str(), "pending" | "done") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("tutorial state: {}", t.state),
        ));
    }
    std::fs::create_dir_all(home)?;
    let tmp = home.join("tutorial.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(t)?)?;
    std::fs::rename(tmp, file(home))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(dir: &Path) -> tting_task_manager_config::Paths {
        tting_task_manager_config::Paths::at(dir.join("home"), dir.join("apps"))
    }

    #[test]
    fn fresh_home_starts_pending_and_saves_progress() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        mark_first_run(&p);
        assert_eq!(read(&p.home).unwrap().state, "pending");
        let t = Tutorial {
            state: "pending".into(),
            step: 3,
        };
        write(&p.home, &t).unwrap();
        mark_first_run(&p);
        assert_eq!(read(&p.home), Some(t));
        assert!(
            write(
                &p.home,
                &Tutorial {
                    state: "x".into(),
                    step: 0
                }
            )
            .is_err()
        );
    }

    #[test]
    fn existing_install_is_not_shown() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        std::fs::create_dir_all(&p.home).unwrap();
        std::fs::write(p.config_file(), "").unwrap();
        mark_first_run(&p);
        assert_eq!(read(&p.home), None);
    }
}
