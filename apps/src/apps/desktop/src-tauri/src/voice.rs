//! 보이스 모드: 마이크로 들은 말을 이 컴퓨터에서 글로 바꾼다. 소리 크기 · 받아쓴 글 · 오류는 `tting-task-manager://voice` 로 앱 창에 알린다.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_voice::{Event, Sink, Status, Voice};

const EVENT: &str = "tting-task-manager://voice";

pub(crate) fn engine() -> Voice {
    Voice::new(tting_task_manager_config::Paths::from_env().voice_models_dir())
}

fn sink(app: &AppHandle) -> Sink {
    let app = app.clone();
    Arc::new(move |event: Event| {
        let _ = app.emit_to("main", EVENT, event);
    })
}

#[tauri::command]
pub(crate) async fn voice_status(voice: State<'_, Voice>) -> Result<Status, ()> {
    Ok(voice.status())
}

#[tauri::command]
pub(crate) async fn voice_model_download(
    app: AppHandle,
    voice: State<'_, Voice>,
) -> Result<(), ()> {
    voice.download_model(sink(&app));
    Ok(())
}

/// 마이크 허락을 처음 물을 때는 사용자가 고를 때까지 돌아오지 않는다.
#[tauri::command]
pub(crate) async fn voice_start(
    app: AppHandle,
    voice: State<'_, Voice>,
    language: String,
) -> AppResult<()> {
    let (voice, sink) = (voice.inner().clone(), sink(&app));
    tokio::task::spawn_blocking(move || voice.start(&language, sink))
        .await
        .map_err(AppError::internal)?
}

/// 마이크가 닫히고 모델이 메모리에서 내려간 뒤에 돌아온다.
#[tauri::command]
pub(crate) async fn voice_stop(voice: State<'_, Voice>) -> Result<(), ()> {
    let voice = voice.inner().clone();
    let _ = tokio::task::spawn_blocking(move || voice.stop()).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::Value;

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// macOS 는 이 글이 없는 앱이 마이크를 열면 앱을 끝낸다. `build.rs` 가 문구 파일에서 만든다.
    #[test]
    fn the_bundle_says_why_it_listens_in_every_language() {
        let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let bundle = apps.join(".cache/macos-bundle");
        let text = |lang: &str| {
            let file = read(&apps.join("locales").join(lang).join("voice.json"));
            let all: Value = serde_json::from_str(&file).unwrap();
            all["mic_usage"].as_str().unwrap().to_string()
        };
        let plist = read(&bundle.join("Info.plist"));
        let en = format!(
            "<key>NSMicrophoneUsageDescription</key>\n  <string>{}</string>",
            text("en")
        );
        assert!(plist.contains(&en), "{plist}");
        let langs: Value =
            serde_json::from_str(&read(&apps.join("locales/languages.json"))).unwrap();
        for lang in langs["required"].as_array().unwrap() {
            let lang = lang.as_str().unwrap();
            let strings = read(&bundle.join(format!("{lang}.lproj/InfoPlist.strings")));
            let line = format!("NSMicrophoneUsageDescription = \"{}\";", text(lang));
            assert!(strings.contains(&line), "{lang}: {strings}");
        }
    }

    #[test]
    fn the_signed_app_may_open_the_microphone() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let conf: Value =
            serde_json::from_str(&read(&manifest.join("tauri.bundle.conf.json"))).unwrap();
        let file = conf["bundle"]["macOS"]["entitlements"].as_str().unwrap();
        let entitlements = read(&manifest.join(file));
        assert!(
            entitlements.contains("<key>com.apple.security.device.audio-input</key>\n  <true/>")
        );
    }
}
