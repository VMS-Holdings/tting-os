//! 에이전트 CLI 를 맡는 상주 프로세스. 앱 서버(`cli-host` 모듈의 `Hosts`)가 띄운다.

fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("serve") {
        tting_task_manager_server_kit::init_tracing(
            "tting-task-manager-cli-host",
            Some(&tting_task_manager_config::Paths::from_env().logs_dir()),
        );
    }
    tting_task_manager_cli_host::main()
}
