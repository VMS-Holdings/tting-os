//! 앱 이름이 바뀌기 전의 명령 이름이 새 명령줄 도구를 그대로 돌리는지.

use std::process::Command;

#[test]
fn the_old_command_name_runs_the_new_cli_with_the_same_arguments() {
    let old = env!("CARGO_BIN_EXE_tting-os"); // keep-legacy-name
    let out = Command::new(old).arg("--version").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("tting-task-manager {}", tting_task_manager_base::VERSION)
    );

    let refused = Command::new(old).arg("no-such-command").output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "종료 코드도 그대로 온다");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no-such-command"));
}
