//! 통합 시험 공용 준비물. dev-dependency 로만 쓴다.

use std::path::{Path, PathBuf};

/// 레포 루트 (skills/ · ontology/ 가 있는 곳).
pub fn repo_root() -> PathBuf {
    let mut dir = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    while !(dir.join("skills").is_dir() && dir.join("ontology").is_dir()) {
        assert!(dir.pop(), "레포 루트를 찾지 못했다");
    }
    dir
}

/// 디렉터리를 통째로 복사한다.
pub fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap().flatten() {
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), &to).unwrap();
        }
    }
}
