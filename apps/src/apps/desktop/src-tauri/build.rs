use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn main() {
    macos_localizations();
    tauri_build::build()
}

/// 마이크를 왜 쓰는지 알리는 글의 문구 키. macOS 가 허락을 물을 때 보인다.
const MIC_USAGE: &str = "voice.mic_usage";

/// macOS 묶음의 언어 자원. 결과는 `apps/.cache/macos-bundle`, tauri.bundle.conf.json 이 묶는다.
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
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("tauri.conf.json").display()
    );
    // Finder · Dock 이름은 묶음 파일 이름(`tting-task-manager.app`)과 같게 둔다. 화면 문구의 앱 이름(`common.app.name`)과는 따로다
    let conf: Value = read_json(&manifest.join("tauri.conf.json"));
    let name = conf["productName"].as_str().expect("productName");
    let files = &bundle["bundle"]["macOS"]["files"];
    let mut plist = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleDevelopmentRegion</key>\n  <string>en</string>\n  <key>CFBundleLocalizations</key>\n  <array>\n",
    );
    for lang in &langs {
        plist.push_str(&format!("    <string>{lang}</string>\n"));
        let strings = format!(
            "CFBundleDisplayName = \"{n}\";\nCFBundleName = \"{n}\";\nNSMicrophoneUsageDescription = \"{m}\";\n",
            n = escape(name),
            m = escape(&message(&locales, lang, MIC_USAGE)),
        );
        let rel = format!("Resources/{lang}.lproj/InfoPlist.strings");
        assert!(
            files.get(&rel).is_some(),
            "tauri.bundle.conf.json bundle.macOS.files is missing {rel}"
        );
        write(
            &out.join(format!("{lang}.lproj/InfoPlist.strings")),
            &strings,
        );
    }
    plist.push_str(&format!(
        "  </array>\n  <key>NSMicrophoneUsageDescription</key>\n  <string>{}</string>\n</dict>\n</plist>\n",
        xml(&message(&locales, "en", MIC_USAGE))
    ));
    write(&out.join("Info.plist"), &plist);
}

fn message(locales: &Path, lang: &str, key: &str) -> String {
    let (ns, name) = key.split_once('.').expect("message key");
    let file = locales.join(lang).join(format!("{ns}.json"));
    read_json(&file)[name]
        .as_str()
        .unwrap_or_else(|| panic!("{}: no {name}", file.display()))
        .to_string()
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

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
