// TTING_TASK_MANAGER_VERSION 이 바뀌면 다시 빌드 (option_env! 은 빌드 때 굳는다).
fn main() {
    println!("cargo:rerun-if-env-changed=TTING_TASK_MANAGER_VERSION");
}
