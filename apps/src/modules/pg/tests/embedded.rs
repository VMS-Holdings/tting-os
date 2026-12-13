//! 실제 사이드카로 띄워 본다. `TTING_OS_TEST_PG_BIN=<pg/bin>` 일 때만 (CI 는 세 OS 에서 받아 돈다).
use std::time::Duration;

#[test]
fn starts_prepares_and_restarts_with_new_password() {
    let Some(bin) = std::env::var_os("TTING_OS_TEST_PG_BIN") else {
        return;
    };
    let dir = tempfile::Builder::new().prefix("tpg").tempdir().unwrap();
    let opts = |port| tting_os_pg::Options {
        bin: bin.clone().into(),
        data: dir.path().join("data"),
        socket_dir: dir.path().join("s"),
        port,
        log: dir.path().join("pg.log"),
    };
    let first = tting_os_pg::start(opts(55871)).expect("start");
    let p1 = first.password().to_string();
    first.stop();
    std::thread::sleep(Duration::from_millis(300));
    // 두 번째 기동: initdb 를 다시 하지 않고 비밀번호만 바뀐다
    let second = tting_os_pg::start(opts(55871)).expect("restart");
    assert_ne!(second.password(), p1);
    second.stop();
    let log = std::fs::read_to_string(dir.path().join("pg.log")).unwrap_or_default();
    assert!(!log.contains(&p1), "password must not be logged");
}
