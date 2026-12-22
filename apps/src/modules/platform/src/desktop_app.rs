//! AI CLI 와 같은 회사의 데스크탑 앱이 깔려 있는지. 데스크탑 앱을 깔아도 CLI(`claude` · `agy`)는 PATH 에 놓이지 않는다.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopApp {
    Claude,
    Antigravity,
}

pub fn has_desktop_app(app: DesktopApp) -> bool {
    let (home, local) = (dirs::home_dir(), dirs::data_local_dir());
    places(app, home.as_deref(), local.as_deref())
        .iter()
        .any(|p| p.exists())
}

#[cfg(target_os = "macos")]
fn places(app: DesktopApp, home: Option<&Path>, _local: Option<&Path>) -> Vec<PathBuf> {
    let names: &[&str] = match app {
        DesktopApp::Claude => &["Claude.app"],
        DesktopApp::Antigravity => &["Antigravity.app", "Antigravity IDE.app"],
    };
    let roots = [
        Some(PathBuf::from("/Applications")),
        home.map(|h| h.join("Applications")),
    ];
    let all = roots.iter().flatten();
    all.flat_map(|r| names.iter().map(move |n| r.join(n)))
        .collect()
}

// Claude 는 설치 파일(`AnthropicClaude`)과 MSIX(`Packages\Claude_…`) 두 가지로 깔린다.
#[cfg(target_os = "windows")]
fn places(app: DesktopApp, _home: Option<&Path>, local: Option<&Path>) -> Vec<PathBuf> {
    let Some(local) = local else {
        return Vec::new();
    };
    match app {
        DesktopApp::Claude => vec![
            local.join("AnthropicClaude").join("claude.exe"),
            local.join("Packages").join("Claude_pzs8sxrjxfjjc"),
        ],
        DesktopApp::Antigravity => vec![
            local
                .join("Programs")
                .join("antigravity")
                .join("Antigravity.exe"),
        ],
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn places(app: DesktopApp, home: Option<&Path>, _local: Option<&Path>) -> Vec<PathBuf> {
    let entry = match app {
        DesktopApp::Claude => return Vec::new(),
        DesktopApp::Antigravity => "antigravity.desktop",
    };
    let roots = [
        Some(PathBuf::from("/usr/share/applications")),
        home.map(|h| h.join(".local/share/applications")),
    ];
    roots.iter().flatten().map(|r| r.join(entry)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_put_under_the_user_folder_is_found_at_each_place() {
        for app in [DesktopApp::Claude, DesktopApp::Antigravity] {
            let tmp = tempfile::tempdir().unwrap();
            let own = |p: &PathBuf| p.starts_with(tmp.path());
            let all = places(app, Some(tmp.path()), Some(tmp.path()));
            assert!(!all.iter().filter(|p| own(p)).any(|p| p.exists()));
            for p in all.iter().filter(|p| own(p)) {
                std::fs::create_dir_all(p).unwrap();
                assert!(p.exists(), "{p:?}");
            }
        }
    }

    #[test]
    fn each_os_looks_where_the_installer_puts_the_app() {
        let at = |app| places(app, Some(Path::new("H")), Some(Path::new("L")));
        let (claude, agy) = (at(DesktopApp::Claude), at(DesktopApp::Antigravity));
        if cfg!(target_os = "macos") {
            assert!(claude.contains(&PathBuf::from("/Applications/Claude.app")));
            assert!(claude.contains(&PathBuf::from("H/Applications/Claude.app")));
            assert!(agy.contains(&PathBuf::from("/Applications/Antigravity.app")));
            assert!(agy.contains(&PathBuf::from("/Applications/Antigravity IDE.app")));
        } else if cfg!(windows) {
            assert!(claude.contains(&Path::new("L").join("AnthropicClaude").join("claude.exe")));
            assert!(agy.contains(&Path::new("L").join("Programs/antigravity/Antigravity.exe")));
        } else {
            assert!(claude.is_empty());
            assert!(agy.contains(&PathBuf::from(
                "/usr/share/applications/antigravity.desktop"
            )));
        }
    }
}
