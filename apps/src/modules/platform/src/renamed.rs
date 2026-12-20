//! 앱 이름이 바뀐 뒤 OS 에 남는 옛 이름의 것들 (TNG-5535): 로그인 항목 · 웹뷰 자료 폴더 · 앱 묶음 폴더 이름.

use std::path::{Path, PathBuf};

/// `names` 로 걸린 로그인 항목을 지운다 (macOS LaunchAgent · Windows Run 값 · Linux XDG autostart). 지운 이름을 돌려준다.
pub fn remove_login_items(names: &[&str]) -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        names
            .iter()
            .filter(|n| remove_run_value(n))
            .map(|n| n.to_string())
            .collect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let Some(home) = dirs::home_dir() else {
            return Vec::new();
        };
        let (dir, ext) = if cfg!(target_os = "macos") {
            (home.join("Library").join("LaunchAgents"), "plist")
        } else {
            (home.join(".config").join("autostart"), "desktop")
        };
        remove_files(&dir, names, ext)
    }
}

#[cfg(any(not(target_os = "windows"), test))]
fn remove_files(dir: &Path, names: &[&str], ext: &str) -> Vec<String> {
    let gone = |n: &&&str| std::fs::remove_file(dir.join(format!("{n}.{ext}"))).is_ok();
    names.iter().filter(gone).map(|n| n.to_string()).collect()
}

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
/// 작업 관리자의 「시작 앱」이 켬 · 끔을 적어 두는 곳.
#[cfg(target_os = "windows")]
const RUN_APPROVED_KEY: &str =
    r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[cfg(target_os = "windows")]
fn remove_run_value(name: &str) -> bool {
    let delete = |key: &str| {
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["delete", key, "/v", name, "/f"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        crate::prepare_command(&mut cmd);
        cmd.status().is_ok_and(|s| s.success())
    };
    let removed = delete(RUN_KEY);
    delete(RUN_APPROVED_KEY);
    removed
}

/// 웹뷰가 화면 설정(localStorage)을 두는 폴더를 새 식별자 것으로 옮긴다. 창을 만들기 전에 부른다. 새 폴더가 이미 있으면 그대로 둔다.
pub fn adopt_webview_data(old_id: &str, id: &str) -> bool {
    let root = if cfg!(target_os = "macos") {
        dirs::home_dir().map(|h| h.join("Library").join("WebKit"))
    } else {
        dirs::data_local_dir()
    };
    root.is_some_and(|r| move_dir(&r.join(old_id), &r.join(id)))
}

fn move_dir(from: &Path, to: &Path) -> bool {
    from.is_dir() && std::fs::symlink_metadata(to).is_err() && std::fs::rename(from, to).is_ok()
}

/// 앱 안 업데이트는 앱 묶음의 폴더 이름을 그대로 둔다. 옛 이름(`<old>.app`)의 묶음에서 떴으면 폴더 이름을 `name` 으로 바꾸고
/// 그 자리에서 다시 띄운다. 다시 띄웠으면 돌아오지 않는다. macOS 가 아니거나 바꿀 수 없으면 아무것도 하지 않는다.
pub fn adopt_bundle_name(old: &[&str], name: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let Ok(exe) = std::env::current_exe().and_then(std::fs::canonicalize) else {
        return;
    };
    let Some((from, to)) = bundle_rename(&exe, old, name) else {
        return;
    };
    if std::fs::rename(&from, &to).is_err() {
        return;
    }
    let opened = std::process::Command::new("/usr/bin/open")
        .arg("-n")
        .arg(&to)
        .arg("--args")
        .args(std::env::args_os().skip(1))
        .status();
    if opened.is_ok_and(|s| s.success()) {
        std::process::exit(0);
    }
    let _ = std::fs::rename(&to, &from);
}

fn bundle_rename(exe: &Path, old: &[&str], name: &str) -> Option<(PathBuf, PathBuf)> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    if macos.file_name()? != "MacOS" || contents.file_name()? != "Contents" {
        return None;
    }
    let bundle = contents.parent()?;
    let stem = bundle.file_name()?.to_str()?.strip_suffix(".app")?;
    if !old.iter().any(|o| o.eq_ignore_ascii_case(stem)) {
        return None;
    }
    let to = bundle.with_file_name(format!("{name}.app"));
    std::fs::symlink_metadata(&to)
        .is_err()
        .then(|| (bundle.to_path_buf(), to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_named_login_items_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["old-app.plist", "OldApp.plist", "someone-else.plist"] {
            std::fs::write(dir.path().join(f), "x").unwrap();
        }
        let gone = remove_files(dir.path(), &["old-app", "OldApp", "never-set"], "plist");
        assert_eq!(gone, ["old-app", "OldApp"]);
        assert!(dir.path().join("someone-else.plist").is_file());
        assert!(remove_files(dir.path(), &["old-app"], "plist").is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn a_run_value_is_removed_from_the_registry() {
        let name = format!("tting-task-manager-test-{}", std::process::id());
        let added = std::process::Command::new("reg")
            .args(["add", RUN_KEY, "/v", &name, "/d", "x", "/f"])
            .status()
            .unwrap();
        assert!(added.success());
        assert_eq!(remove_login_items(&[&name]), [name.as_str()]);
        assert!(remove_login_items(&[&name]).is_empty());
    }

    #[test]
    fn webview_data_moves_once_and_never_over_newer_data() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("ai.old"), dir.path().join("ai.new"));
        std::fs::create_dir_all(old.join("WebsiteData")).unwrap();
        std::fs::write(old.join("WebsiteData/prefs"), "zoom").unwrap();
        assert!(move_dir(&old, &new));
        assert_eq!(
            std::fs::read_to_string(new.join("WebsiteData/prefs")).unwrap(),
            "zoom"
        );
        assert!(!old.exists() && !move_dir(&old, &new));

        std::fs::create_dir_all(&old).unwrap();
        assert!(!move_dir(&old, &new), "새 폴더가 있으면 그대로 둔다");
        assert!(old.is_dir());
    }

    #[test]
    fn a_bundle_under_an_old_name_gets_the_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let exe = |bundle: &str| {
            let macos = dir.path().join(bundle).join("Contents/MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            macos.join("app-desktop")
        };
        let old = ["OldApp", "old-app"];
        let (from, to) = bundle_rename(&exe("OldApp.app"), &old, "new-app").unwrap();
        assert_eq!(from, dir.path().join("OldApp.app"));
        assert_eq!(to, dir.path().join("new-app.app"));
        assert!(bundle_rename(&exe("old-app.app"), &old, "new-app").is_some());
        assert_eq!(bundle_rename(&exe("Other.app"), &old, "new-app"), None);
        assert_eq!(
            bundle_rename(
                &dir.path().join("target/debug/app-desktop"),
                &old,
                "new-app"
            ),
            None
        );

        std::fs::create_dir_all(dir.path().join("new-app.app")).unwrap();
        assert_eq!(
            bundle_rename(&exe("OldApp.app"), &old, "new-app"),
            None,
            "새 이름의 앱이 이미 있으면 그대로 둔다"
        );
    }
}
