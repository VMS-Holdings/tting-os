//! 켜지 못할 서버가 남의 자료를 건드리지 않는지, 진짜 실행 파일로 본다.

use std::path::Path;
use std::process::{Command, Output};

fn server(home: &Path, port: u16, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tting-task-manager-app-server"))
        .args(args)
        .env("TTING_HOME", home)
        .env("TTING_TASK_MANAGER_APP_PORT", port.to_string())
        .env("TTING_TASK_MANAGER_NO_LOOPS", "1")
        .env_remove("TTING_TASK_MANAGER_SCREEN")
        .output()
        .expect("server runs")
}

#[test]
fn a_taken_port_ends_the_server_before_it_opens_the_db() {
    let home = tempfile::tempdir().unwrap();
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = other.local_addr().unwrap().port();

    let out = server(home.path(), port, &[]);

    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&format!("127.0.0.1:{port}")), "{err}");
    assert!(!home.path().join("data/app.sqlite").exists());
}

#[test]
fn arguments_show_how_to_use_it_and_start_nothing() {
    let home = tempfile::tempdir().unwrap();
    let base = home.path().join("tting");

    let help = server(&base, 1, &["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("TTING_HOME"));

    let odd = server(&base, 1, &["--port", "80"]);
    assert_eq!(odd.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&odd.stderr).contains("unknown argument: --port"));

    assert!(!base.exists());
}
