// sqlx::migrate! 는 빌드 때 파일을 묶는다. 마이그레이션을 추가·수정하면 다시 빌드되게 한다.
fn main() {
    println!("cargo:rerun-if-changed=../../../db/migrations");
}
