//! 실제 Seatbelt 로 띄워 허용 · 거부를 본다.
#![cfg(target_os = "macos")]

use std::io::Read;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use tting_task_manager_platform::sandbox::{self, Sandbox};

struct Dirs {
    _tmp: tempfile::TempDir,
    own: PathBuf,
    other: PathBuf,
    secret: PathBuf,
}

fn dirs() -> Dirs {
    let tmp = tempfile::tempdir().unwrap();
    let own = tmp.path().join("data/plugins/me");
    let other = tmp.path().join("data/plugins/other");
    for d in [&own, &other] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(own.join("mine.txt"), "mine").unwrap();
    std::fs::write(other.join("theirs.txt"), "theirs").unwrap();
    let secret = tmp.path().join("data/app.sqlite");
    std::fs::write(&secret, "app").unwrap();
    Dirs {
        own,
        other,
        secret,
        _tmp: tmp,
    }
}

fn policy(d: &Dirs, network: bool) -> Sandbox {
    Sandbox {
        name: "test".into(),
        exec: vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")],
        read: vec![],
        write: vec![d.own.clone()],
        network,
    }
}

fn sh(sb: &Sandbox, script: &str) -> (bool, String) {
    let out = sandbox::command(Path::new("/bin/sh"), sb)
        .unwrap()
        .args(["-c", script])
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    )
}

#[test]
fn own_folder_is_readable_and_writable() {
    let d = dirs();
    let sb = policy(&d, false);
    let f = d.own.join("new.txt");
    let (ok, out) = sh(
        &sb,
        &format!(
            "cat '{}' && echo hi > '{}' && cat '{}'",
            d.own.join("mine.txt").display(),
            f.display(),
            f.display()
        ),
    );
    assert!(ok, "{out}");
    assert_eq!(out, "minehi");
}

#[test]
fn app_files_other_plugins_and_home_are_hidden() {
    let d = dirs();
    let sb = policy(&d, false);
    for target in [
        d.secret.clone(),
        d.other.join("theirs.txt"),
        dirs_home().join(".zshrc"),
        dirs_home().join("Library/Keychains"),
    ] {
        let (ok, out) = sh(&sb, &format!("cat '{}'", target.display()));
        assert!(!ok, "{} must be unreadable: {out}", target.display());
    }
    let (ok, _) = sh(&sb, &format!("ls '{}'", dirs_home().display()));
    assert!(!ok, "home listing must be denied");
    let (ok, _) = sh(&sb, &format!("echo x > '{}'", d.other.join("x").display()));
    assert!(!ok, "other plugin folder must not be writable");
    assert!(!d.other.join("x").exists());
}

#[test]
fn programs_outside_exec_folders_cannot_start() {
    let d = dirs();
    let mut sb = policy(&d, false);
    sb.exec = vec![PathBuf::from("/bin")];
    let (ok, _) = sh(&sb, "/usr/bin/true");
    assert!(!ok);
    let (ok, _) = sh(&sb, "/bin/echo ok");
    assert!(ok);
}

#[test]
fn network_follows_the_policy() {
    let d = dirs();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf);
            let _ = std::io::Write::write_all(
                &mut s,
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            );
        }
    });
    let script = format!("/usr/bin/curl -s --max-time 5 http://127.0.0.1:{port}/");
    let (ok, out) = sh(&policy(&d, false), &script);
    assert!(!ok && out.is_empty(), "closed network must fail: {out}");
    let (ok, out) = sh(&policy(&d, true), &script);
    assert!(ok, "{out}");
    assert_eq!(out, "ok");
}

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap())
}
