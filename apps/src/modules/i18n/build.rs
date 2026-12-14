//! `apps/locales/<lang>/<ns>.json` 을 모두 실행 파일에 넣는다 (런타임에 키가 없는 일이 없게).
use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../locales");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::from("pub(crate) static FILES: &[(&str, &str, &str)] = &[\n");
    let mut langs: Vec<_> = std::fs::read_dir(&root)
        .expect("locales")
        .flatten()
        .filter(|e| e.path().is_dir())
        .collect();
    langs.sort_by_key(|e| e.file_name());
    for lang in langs {
        let lang_name = lang.file_name().to_string_lossy().to_string();
        if lang_name.starts_with('_') {
            continue;
        }
        println!("cargo:rerun-if-changed={}", lang.path().display());
        let mut files: Vec<_> = std::fs::read_dir(lang.path())
            .expect("lang dir")
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort_by_key(|e| e.file_name());
        for f in files {
            let ns = f.path().file_stem().unwrap().to_string_lossy().to_string();
            let abs = f.path().canonicalize().unwrap();
            println!("cargo:rerun-if-changed={}", abs.display());
            writeln!(
                out,
                "    ({lang_name:?}, {ns:?}, include_str!({:?})),",
                abs.display().to_string()
            )
            .unwrap();
        }
    }
    out.push_str("];\n");
    let langs = root.join("languages.json").canonicalize().unwrap();
    println!("cargo:rerun-if-changed={}", langs.display());
    writeln!(
        out,
        "pub(crate) static LANGUAGES_JSON: &str = include_str!({:?});",
        langs.display().to_string()
    )
    .unwrap();
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalog.rs");
    std::fs::write(dest, out).unwrap();
}
