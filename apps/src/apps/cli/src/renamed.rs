//! 앱 이름이 바뀌기 전의 명령 이름으로 놓이는 실행 파일. 옆에 있는 `tting-task-manager` 를 같은 인자로 돌린다.
//! 옛 이름으로 적어 둔 MCP 등록(`<옛 이름> plugin-mcp <id>`)과 손에 익은 명령이 그대로 돈다.

const CLI: &str = "tting-task-manager";

fn main() {
    let beside = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map(|me| me.with_file_name(format!("{CLI}{}", std::env::consts::EXE_SUFFIX)));
    let failed = match beside {
        Ok(cli) => tting_task_manager_platform::run_in_place(&cli, std::env::args_os().skip(1)),
        Err(e) => e,
    };
    eprintln!("{CLI}: {failed}");
    std::process::exit(127);
}
