// sqlx::migrate! 와 SQLite 마이그레이션 목록은 빌드 때 파일을 묶는다. 추가·수정하면 다시 빌드되게 한다.
use std::fmt::Write;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=../../../db/migrations");
    println!("cargo:rerun-if-changed=../../../db/sqlite");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../db/sqlite");
    let mut out = String::new();
    for file in ["app", "memory"] {
        let dir = root.join(file);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".sql"))
            .collect();
        names.sort();
        writeln!(
            out,
            "pub(crate) const {}: &[Migration] = &[",
            file.to_uppercase()
        )
        .unwrap();
        for (i, name) in names.iter().enumerate() {
            let version: u32 = name
                .get(..4)
                .filter(|_| name.as_bytes().get(4) == Some(&b'_'))
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| panic!("db/sqlite/{file}/{name}: name must be NNNN_<what>.sql"));
            assert_eq!(
                version as usize,
                i + 1,
                "db/sqlite/{file}/{name}: versions must start at 0001 with no gaps"
            );
            let path = dir.join(name).canonicalize().unwrap();
            writeln!(
                out,
                "    Migration {{ version: {version}, name: {name:?}, sql: include_str!({path:?}) }},"
            )
            .unwrap();
        }
        writeln!(out, "];").unwrap();
    }
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("sqlite_migrations.rs");
    std::fs::write(dest, out).unwrap();
}
