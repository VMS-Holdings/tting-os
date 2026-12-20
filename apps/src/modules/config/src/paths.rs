use std::path::{Path, PathBuf};

/// 시험 · 개발은 `TTING_HOME` · `TTING_OS_APPS_HOME` 으로 격리한다.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    /// 앱 묶음 자원 루트 (`skills/` · `locales/` · `ontology/` · `docs/` 가 있는 곳). 개발 중에는 레포 `apps/`.
    pub apps_home: PathBuf,
}

impl Paths {
    pub fn from_env() -> Self {
        let home = tting_os_platform::home_dir();
        let apps_home = std::env::var_os("TTING_OS_APPS_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_apps_home);
        Self { home, apps_home }
    }

    pub fn at(home: impl Into<PathBuf>, apps_home: impl Into<PathBuf>) -> Self {
        Self {
            home: home.into(),
            apps_home: apps_home.into(),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.home.join("config.yml")
    }
    pub fn user_skills_dir(&self) -> PathBuf {
        self.home.join("skills")
    }
    pub fn plugins_dir(&self) -> PathBuf {
        self.home.join("plugins")
    }
    /// 「스킬」 화면의 보관함. 에이전트 스킬 폴더의 사본을 `{이름}/` 으로 둔다.
    pub fn skill_library_dir(&self) -> PathBuf {
        self.home.join("skill-library")
    }
    /// 에이전트의 hook 이 스킬 · MCP 사용을 한 줄씩 적는 곳. 앱이 꺼져 있어도 쌓인다.
    pub fn usage_dir(&self) -> PathBuf {
        self.home.join("usage")
    }
    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }
    /// 원본 SQLite. 쓰는 쪽은 app-server 하나뿐이다.
    pub fn app_db_file(&self) -> PathBuf {
        self.data_dir().join("app.sqlite")
    }
    /// 원본 SQLite. 쓰는 쪽은 memory-server 하나뿐이다.
    pub fn memory_db_file(&self) -> PathBuf {
        self.data_dir().join("memory.sqlite")
    }
    /// 파생 색인. 지워도 원본에서 다시 만든다.
    pub fn index_dir(&self) -> PathBuf {
        self.data_dir().join("index")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir().join("cache")
    }
    pub fn backup_dir(&self) -> PathBuf {
        self.data_dir().join("backup")
    }
    /// 할 일 · 대화에 붙인 파일의 사본 (`{첨부 id}/{이름}`).
    pub fn files_dir(&self) -> PathBuf {
        self.data_dir().join("files")
    }
    pub fn runtime_dir(&self) -> PathBuf {
        self.data_dir().join("runtime")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.home.join("logs")
    }
    /// 보이스 모드의 받아쓰기 모델. 처음 쓸 때 받는다.
    pub fn voice_models_dir(&self) -> PathBuf {
        self.home.join("models").join("whisper")
    }

    pub fn code_skills_dir(&self) -> PathBuf {
        self.apps_home.join("skills")
    }
    pub fn ontology_file(&self) -> PathBuf {
        self.apps_home.join("ontology").join("memory-schema.yaml")
    }
    /// 플러그인 영속 자료는 버전 폴더 밖에 둔다 — 버전을 갈아끼워도 남는다.
    pub fn plugin_data_dir(&self, id: &str) -> PathBuf {
        self.data_dir().join("plugins").join(id)
    }
    /// 플러그인 저장소. 플러그인이 직접 열고, 묶음의 `migrations/` 는 앱이 이 파일에만 적용한다.
    pub fn plugin_db_file(&self, id: &str) -> PathBuf {
        self.plugin_data_dir(id).join(format!("{id}.sqlite"))
    }

    pub fn vault_root(&self) -> PathBuf {
        self.home.join("vault")
    }
    pub fn vault_dir(&self, name: &str) -> PathBuf {
        self.vault_root().join(name)
    }

    /// Note 페이지 트리. vault 밖에 둔다.
    pub fn note_root(&self) -> PathBuf {
        self.home.join("note")
    }

    /// AI 비서: persona 에 넣은 이미지 · 동영상과 만든 캐릭터.
    pub fn assistant_dir(&self) -> PathBuf {
        self.home.join("assistant")
    }

    pub fn workspaces_root(&self) -> PathBuf {
        self.home.join("workspace")
    }
    pub fn workspace_dir(&self, workspace: &str) -> PathBuf {
        self.workspaces_root().join(workspace)
    }
    pub fn project_dir(&self, workspace: &str, project: &str) -> PathBuf {
        self.workspace_dir(workspace).join("project").join(project)
    }
    /// git 이 없는 project 의 작업 파일 (빈 프로젝트 · 가져온 폴더).
    pub fn project_files_dir(&self, workspace: &str, project: &str) -> PathBuf {
        self.project_dir(workspace, project).join("files")
    }
    /// 지운 project 폴더가 가는 곳 (`{시각}-{이름}/`).
    pub fn workspace_trash_dir(&self, workspace: &str) -> PathBuf {
        self.workspace_dir(workspace).join(".trash")
    }
    pub fn project_git_main(&self, workspace: &str, project: &str) -> PathBuf {
        self.project_dir(workspace, project)
            .join("git")
            .join("main")
    }
    pub fn project_run_dir(&self, workspace: &str, project: &str, run_id: &str) -> PathBuf {
        self.project_dir(workspace, project)
            .join("git")
            .join("runs")
            .join(run_id)
    }

    /// 0.1.69(TNG-5521)의 project 폴더 뿌리 `~/.tting/project/`. 켜질 때 `workspaces_root` 로 되돌린다.
    pub fn legacy_projects_root(&self) -> PathBuf {
        self.home.join("project")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [
            self.home.clone(),
            self.user_skills_dir(),
            self.plugins_dir(),
            self.skill_library_dir(),
            self.vault_root(),
            self.workspaces_root(),
            self.runtime_dir(),
            self.logs_dir(),
        ] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

/// 실행 파일 위치에서 위로 올라가며 `locales/` 와 `skills/` 가 있는 곳을 찾는다.
fn default_apps_home() -> PathBuf {
    let start = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().ok();
    for base in [start, cwd].into_iter().flatten() {
        let mut cur: Option<&Path> = Some(base.as_path());
        while let Some(dir) = cur {
            if is_apps_home(dir) {
                return dir.to_path_buf();
            }
            // macOS 앱 묶음: Contents/MacOS/<실행 파일> → Contents/Resources
            let res = dir.join("Resources");
            if is_apps_home(&res) {
                return res;
            }
            // Linux 패키지: /usr/bin/<실행 파일> → /usr/lib/tting-os
            let lib = dir.join("lib").join("tting-os");
            if is_apps_home(&lib) {
                return lib;
            }
            cur = dir.parent();
        }
    }
    PathBuf::from(".")
}

fn is_apps_home(dir: &Path) -> bool {
    dir.join("locales").join("languages.json").is_file() && dir.join("skills").is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_follows_design() {
        let p = Paths::at("/u/.tting", "/app/res");
        assert_eq!(
            p.vault_dir("default"),
            PathBuf::from("/u/.tting/vault/default")
        );
        assert_eq!(
            p.project_git_main("acme", "web"),
            PathBuf::from("/u/.tting/workspace/acme/project/web/git/main")
        );
        assert_eq!(
            p.project_run_dir("acme", "web", "a1b2c3d4"),
            PathBuf::from("/u/.tting/workspace/acme/project/web/git/runs/a1b2c3d4")
        );
        assert_eq!(
            p.plugin_data_dir("hello"),
            PathBuf::from("/u/.tting/data/plugins/hello")
        );
        assert_eq!(p.app_db_file(), PathBuf::from("/u/.tting/data/app.sqlite"));
        assert_eq!(
            p.memory_db_file(),
            PathBuf::from("/u/.tting/data/memory.sqlite")
        );
        assert_eq!(p.backup_dir(), PathBuf::from("/u/.tting/data/backup"));
        assert_eq!(
            p.skill_library_dir(),
            PathBuf::from("/u/.tting/skill-library")
        );
    }

    #[test]
    fn apps_home_needs_locales_and_skills() {
        let d = tempfile::tempdir().unwrap();
        assert!(!is_apps_home(d.path()));
        std::fs::create_dir_all(d.path().join("locales")).unwrap();
        std::fs::write(d.path().join("locales/languages.json"), "{}").unwrap();
        std::fs::create_dir_all(d.path().join("skills")).unwrap();
        assert!(is_apps_home(d.path()));
    }
}
