//! 대화 속 로컬 파일 경로 열기. 화면이 준 경로를 그대로 믿지 않는다.
//!
//! - `~/` 는 사용자 홈으로 편다. 편 뒤에도 절대 경로가 아니면 거절한다.
//! - 실제로 있는 경로만 다룬다(심볼릭 링크는 따라간 곳으로).
//! - 실행되는 것(앱 묶음 · 셸 스크립트 · 설치 파일 · 실행 권한 파일)은 열지 않고 파일 관리자에서 골라 보여 준다.

use std::path::{Component, Path, PathBuf};

/// 열지 않고 파일 관리자에서 보여 줄 파일 확장자 (소문자)
#[rustfmt::skip]
const RUNNABLE_EXT: &[&str] = &[
    // 셸 · 스크립트
    "sh", "bash", "zsh", "csh", "ksh", "fish", "command", "tool", "py", "pyw", "pl", "rb", "php", "jar", "scpt", "applescript",
    "terminal", "ps1", "psm1", "vbs", "vbe", "wsf", "wsh", "jse", "vb", "hta", "reg", "cpl", "msc", "scf", "chm", "application", "bat", "cmd", "com", "scr", "exe", "msi", "msix", "appx",
    // 설치 · 마운트 · 바로가기
    "pkg", "mpkg", "dmg", "deb", "rpm", "appimage", "url", "webloc", "inetloc", "fileloc", "desktop", "lnk",
];

/// 폴더지만 열면 실행되는 묶음
#[rustfmt::skip]
const BUNDLE_EXT: &[&str] = &["app", "workflow", "action", "prefpane", "saver", "appex", "kext", "plugin", "bundle", "framework"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// OS 기본 앱으로 연다
    Open,
    /// 열지 않고 파일 관리자에서 골라 보여 준다
    Reveal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// 절대 경로가 아니다 (상대 경로 · 빈 글 · `~user`)
    NotAbsolute,
    /// 그 경로에 아무것도 없다
    Missing,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::NotAbsolute => "invalid_input",
            Refusal::Missing => "not_found",
        }
    }
}

fn ext_of(p: &Path) -> Option<String> {
    p.extension().map(|e| e.to_string_lossy().to_lowercase())
}

fn runnable(p: &Path, is_dir: bool) -> bool {
    let Some(ext) = ext_of(p) else { return false };
    if is_dir {
        BUNDLE_EXT.contains(&ext.as_str())
    } else {
        RUNNABLE_EXT.contains(&ext.as_str())
            || (tting_task_manager_platform::OPENING_JS_RUNS_IT && ext == "js")
    }
}

/// `roots` 가운데 하나의 아래. `..` 로 밖을 가리키는 것은 받지 않는다.
pub fn under(p: &Path, roots: &[PathBuf]) -> bool {
    p.is_absolute()
        && !p.components().any(|c| c == Component::ParentDir)
        && roots.iter().any(|r| p.starts_with(r))
}

/// `~/` 를 편 절대 경로. 절대 경로가 아니면 `None`.
/// `//서버/…` · `\\서버\…` 도 받지 않는다: Windows 는 여는 것만으로 그 서버에 로그인 정보를 보낸다.
pub fn expand(raw: &str, user_home: &Path) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.starts_with("//") || raw.starts_with("\\\\") {
        return None;
    }
    let p = if raw == "~" {
        user_home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        user_home.join(rest)
    } else {
        PathBuf::from(raw)
    };
    (p.is_absolute() && !raw.is_empty()).then_some(p)
}

/// 무엇을 할지 정한다. 파일 시스템을 읽기만 한다.
pub fn plan(raw: &str, user_home: &Path) -> Result<(PathBuf, Action), Refusal> {
    let asked = expand(raw, user_home).ok_or(Refusal::NotAbsolute)?;
    let real = dunce::canonicalize(&asked).map_err(|_| Refusal::Missing)?;
    let is_dir = real.is_dir();
    // 링크 이름(asked)과 가리키는 곳(real) 둘 다 본다: `report.pdf` → `run.sh` 링크도 실행 쪽이다
    let run = runnable(&asked, is_dir)
        || runnable(&real, is_dir)
        || (!is_dir && tting_task_manager_platform::is_executable_file(&real));
    Ok((real, if run { Action::Reveal } else { Action::Open }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fx {
        _dir: tempfile::TempDir,
        home: PathBuf,
    }

    /// 홈 아래 file · dir · app 묶음 · 스크립트 · 실행 권한 파일
    fn fx() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let home = dunce::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(home.join("out/sub")).unwrap();
        fs::write(home.join("out/자금조달계획서 조용진.pdf"), b"%PDF").unwrap();
        fs::create_dir_all(home.join("out/Tool.app/Contents")).unwrap();
        fs::write(home.join("out/run.sh"), b"echo hi").unwrap();
        fs::write(home.join("out/Setup.PKG"), b"x").unwrap();
        fs::write(home.join("out/bin-tool"), b"x").unwrap();
        tting_task_manager_platform::set_executable(&home.join("out/bin-tool")).unwrap();
        Fx { _dir: dir, home }
    }

    fn input(f: &Fx, kind: &str, rel: &str) -> String {
        match kind {
            "absolute" => f.home.join(rel).to_string_lossy().into_owned(),
            "tilde" => format!("~/{rel}"),
            "relative" => rel.to_string(),
            // 홈 아래 다른 폴더를 거쳐 되돌아오는 `..`
            "dotdot" => f
                .home
                .join("out/sub/..")
                .join(rel.trim_start_matches("out/"))
                .to_string_lossy()
                .into_owned(),
            _ => unreachable!(),
        }
    }

    #[test]
    fn stays_under_the_given_folders() {
        let f = fx();
        let roots = [f.home.join("setup"), f.home.join("Downloads")];
        assert!(under(&f.home.join("Downloads/a.xlsx"), &roots));
        assert!(under(&f.home.join("setup"), &roots));
        for bad in ["Downloads/../out/run.sh", "Downloads2/a.xlsx", "out"] {
            assert!(!under(&f.home.join(bad), &roots), "{bad}");
        }
        assert!(!under(Path::new("Downloads/a.xlsx"), &roots));
    }

    // pairwise: target(6) × input(4) = 24
    #[test]
    fn pairwise_target_by_input() {
        let f = fx();
        // Windows 에는 실행 권한이 없다
        let exec_bit =
            match tting_task_manager_platform::is_executable_file(&f.home.join("out/bin-tool")) {
                true => Action::Reveal,
                false => Action::Open,
            };
        let cases: &[(&str, &str, Result<Action, Refusal>)] = &[
            ("file", "out/자금조달계획서 조용진.pdf", Ok(Action::Open)),
            ("dir", "out/sub", Ok(Action::Open)),
            ("app_bundle", "out/Tool.app", Ok(Action::Reveal)),
            ("script_ext", "out/run.sh", Ok(Action::Reveal)),
            ("exec_bit", "out/bin-tool", Ok(exec_bit)),
            ("missing", "out/없는 파일.pdf", Err(Refusal::Missing)),
        ];
        for (target, rel, want) in cases {
            for kind in ["absolute", "tilde", "relative", "dotdot"] {
                let raw = input(&f, kind, rel);
                let got = plan(&raw, &f.home).map(|(_, a)| a);
                let want = if kind == "relative" {
                    Err(Refusal::NotAbsolute)
                } else {
                    *want
                };
                assert_eq!(got, want, "{target} × {kind}: {raw}");
                if let Ok((p, _)) = plan(&raw, &f.home) {
                    assert_eq!(
                        p,
                        dunce::canonicalize(f.home.join(rel)).unwrap(),
                        "{target} × {kind} 경로"
                    );
                }
            }
        }
    }

    #[test]
    fn extension_is_case_insensitive() {
        let f = fx();
        assert_eq!(
            plan("~/out/Setup.PKG", &f.home).map(|(_, a)| a),
            Ok(Action::Reveal)
        );
    }

    #[test]
    fn symlink_to_script_is_revealed() {
        let f = fx();
        let link = f.home.join("out/report.pdf");
        if tting_task_manager_platform::symlink_file(&f.home.join("out/run.sh"), &link).is_ok() {
            assert_eq!(
                plan("~/out/report.pdf", &f.home).map(|(_, a)| a),
                Ok(Action::Reveal)
            );
        }
    }

    #[test]
    fn expand_tilde_and_reject_others() {
        let home = std::env::temp_dir();
        assert_eq!(
            expand("~/a b/보고서.pdf", &home),
            Some(home.join("a b/보고서.pdf"))
        );
        assert_eq!(expand("~", &home), Some(home.clone()));
        let abs = home.join("x.pdf");
        assert_eq!(expand(&format!("  {} ", abs.display()), &home), Some(abs));
        for bad in [
            "",
            "   ",
            "a/b.pdf",
            "~user/a.pdf",
            "./a.pdf",
            "../a.pdf",
            "file:///tmp/a.pdf",
            "//server/share/a.pdf",
            r"\\server\share\a.pdf",
        ] {
            assert_eq!(expand(bad, &home), None, "{bad}");
        }
    }

    /// 성질: 편 경로를 다시 펴도 같다 (idempotence)
    #[test]
    fn expand_is_idempotent() {
        let home = std::env::temp_dir();
        for raw in ["~/a.pdf", "~/한글 폴더/b.md", "~", "~/x/../y.txt"] {
            let once = expand(raw, &home).unwrap();
            assert_eq!(
                expand(&once.to_string_lossy(), &home),
                Some(once.clone()),
                "{raw}"
            );
        }
    }
}
