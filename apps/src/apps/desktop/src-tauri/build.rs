use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn main() {
    macos_localizations();
    tauri_build::build()
}

/// macOS 묶음의 언어 자원 (06 §3): `Info.plist` 의 CFBundleLocalizations 와 언어별 `InfoPlist.strings`.
/// 문구 원본은 `apps/locales`, 결과는 `apps/.cache/macos-bundle` (tauri.bundle.conf.json 이 묶는다).
fn macos_localizations() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let apps = manifest.join("../../../..");
    let locales = apps.join("locales");
    let out = apps.join(".cache/macos-bundle");
    println!("cargo:rerun-if-changed={}", locales.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("tauri.bundle.conf.json").display()
    );

    let langs: Value = read_json(&locales.join("languages.json"));
    let langs: Vec<&str> = langs["required"]
        .as_array()
        .expect("languages.json required")
        .iter()
        .filter_map(Value::as_str)
        .collect();

    let bundle: Value = read_json(&manifest.join("tauri.bundle.conf.json"));
    let files = &bundle["bundle"]["macOS"]["files"];
    let mut plist = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleDevelopmentRegion</key>\n  <string>en</string>\n  <key>CFBundleLocalizations</key>\n  <array>\n",
    );
    for lang in &langs {
        plist.push_str(&format!("    <string>{lang}</string>\n"));
        let common: Value = read_json(&locales.join(lang).join("common.json"));
        let name = common["app.name"].as_str().expect("common.app.name");
        let strings = format!(
            "CFBundleDisplayName = \"{n}\";\nCFBundleName = \"{n}\";\n",
            n = escape(name)
        );
        let rel = format!("Resources/{lang}.lproj/InfoPlist.strings");
        assert!(
            files.get(&rel).is_some(),
            "tauri.bundle.conf.json bundle.macOS.files 에 {rel} 이 없습니다"
        );
        write(
            &out.join(format!("{lang}.lproj/InfoPlist.strings")),
            &strings,
        );
    }
    plist.push_str("  </array>\n</dict>\n</plist>\n");
    write(&out.join("Info.plist"), &plist);
}

fn read_json(p: &Path) -> Value {
    let text = fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    if fs::read_to_string(p).ok().as_deref() != Some(text) {
        fs::write(p, text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
