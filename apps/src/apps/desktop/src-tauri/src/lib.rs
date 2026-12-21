//! tting-task-manager 데스크톱 메인 (Tauri v2). 렌더러는 `tting_task_manager_call` · `tting_task_manager_batch` 로만 서버를 부른다.

mod cli;
mod desk;
mod events;
mod guard;
mod legacy;
mod local_open;
mod page_scheme;
mod plugin_drop;
mod plugin_scheme;
mod quick;
mod quit;
mod rpc;
mod term;
mod tutorial;
mod updater;
mod voice;
mod watchdog;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt;

use rpc::{Api, Call};
use watchdog::Watchdog;

/// 데스크톱이 직접 그리는 문구(트레이 · OS 알림)용 카탈로그.
pub(crate) struct Shell {
    catalog: Arc<tting_task_manager_i18n::Catalog>,
}

const TRAY_ID: &str = "main";
const APP_NAME: &str = "tting-task-manager";

#[tauri::command]
async fn tting_task_manager_call(
    api: State<'_, Api>,
    method: String,
    args: Option<Value>,
) -> Result<Value, ()> {
    Ok(api.call(&method, args.unwrap_or(Value::Null)).await)
}

#[tauri::command]
async fn tting_task_manager_batch(api: State<'_, Api>, calls: Vec<Call>) -> Result<Value, ()> {
    Ok(api.batch(calls).await)
}

#[tauri::command]
fn app_version() -> &'static str {
    tting_task_manager_base::VERSION
}

#[tauri::command]
async fn watchdog_state(wd: State<'_, Watchdog>) -> Result<String, ()> {
    Ok(wd.state().as_str().to_string())
}

/// 옛 판 데이터가 옮겨지지 않은 채 남아 있으면 그 알림 문구 키 (한 번만).
#[tauri::command]
fn legacy_data_notice(n: State<'_, legacy::Notice>) -> Option<&'static str> {
    n.take()
}

#[tauri::command]
fn tutorial_get() -> Option<tutorial::Tutorial> {
    tutorial::read(&tting_task_manager_config::Paths::from_env().home)
}

#[tauri::command]
fn tutorial_set(state: String, step: u32) -> Result<(), String> {
    let home = tting_task_manager_config::Paths::from_env().home;
    tutorial::write(&home, &tutorial::Tutorial { state, step }).map_err(|e| e.to_string())
}

/// 포트를 바꾼 뒤 "지금 다시 시작".
#[tauri::command]
async fn restart_servers(
    app: AppHandle,
    api: State<'_, Api>,
    wd: State<'_, Watchdog>,
) -> Result<(), ()> {
    api.refresh_base();
    wd.restart_now(&app).await;
    Ok(())
}

/// 외부 주소는 http(s) 만 연다.
#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("only http(s) URLs".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// 셋업 폴더 아래 경로만 파일 관리자로 연다.
#[tauri::command]
async fn reveal_path(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let home = tting_task_manager_platform::home_dir();
    if !p.is_absolute() || !p.starts_with(&home) || !p.exists() {
        return Err(format!("not allowed: {path}"));
    }
    tting_task_manager_platform::reveal_in_file_manager(&p).map_err(|e| e.to_string())
}

/// 할 일 · 대화에 붙인 파일의 사본을 OS 의 기본 앱으로 연다.
#[tauri::command]
async fn open_file(app: AppHandle, api: State<'_, Api>, id: String) -> Result<Value, ()> {
    Ok(open_by_id(&app, &api, "files.path", &id).await)
}

/// 대화에 나온 로컬 경로를 연다. 실행되는 것은 열지 않고 파일 관리자에서 골라 보여 준다.
/// 돌려주는 값: `{ ok: true, value: { action: "opened" | "revealed", path } }` 또는 `not_found` · `invalid_input` 오류.
#[tauri::command]
async fn open_local_path<R: tauri::Runtime>(app: AppHandle<R>, path: String) -> Result<Value, ()> {
    let err = |code: &str, message: String| serde_json::json!({ "ok": false, "error": { "code": code, "message": message } });
    let (real, action) = match local_open::plan(&path, &tting_task_manager_platform::user_home()) {
        Ok(p) => p,
        Err(r) => return Ok(err(r.code(), path)),
    };
    let done = match action {
        local_open::Action::Open => app
            .opener()
            .open_path(real.to_string_lossy(), None::<&str>)
            .map(|()| "opened"),
        local_open::Action::Reveal => app.opener().reveal_item_in_dir(&real).map(|()| "revealed"),
    };
    Ok(match done {
        Ok(a) => {
            serde_json::json!({ "ok": true, "value": { "action": a, "path": real.to_string_lossy() } })
        }
        Err(e) => err("internal", e.to_string()),
    })
}

/// 결과물 파일을 OS 의 기본 앱으로 연다.
#[tauri::command]
async fn open_preview(app: AppHandle, api: State<'_, Api>, id: String) -> Result<Value, ()> {
    Ok(open_by_id(&app, &api, "preview.path", &id).await)
}

#[tauri::command]
async fn open_chat_file(app: AppHandle, api: State<'_, Api>, id: String) -> Result<Value, ()> {
    Ok(open_by_id(&app, &api, "chat.file_path", &id).await)
}

/// 화면은 id 만 주고 경로는 서버(`method`)가 정한다.
async fn open_by_id(app: &AppHandle, api: &Api, method: &str, id: &str) -> Value {
    let env = api.call(method, serde_json::json!({ "id": id })).await;
    let Some(path) = env["value"]["path"].as_str() else {
        return env;
    };
    match app.opener().open_path(path, None::<&str>) {
        Ok(()) => serde_json::json!({ "ok": true, "value": null }),
        Err(e) => {
            serde_json::json!({ "ok": false, "error": { "code": "internal", "message": e.to_string() } })
        }
    }
}

/// 가져올 폴더를 OS 창으로 고른다 (새 프로젝트). 닫으면 `None`.
#[tauri::command]
async fn pick_folder() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(tting_task_manager_platform::pick_folder)
        .await
        .map(|p| p.map(|p| p.to_string_lossy().to_string()))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_theme(app: AppHandle, theme: String) -> Result<(), String> {
    let t = match theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    for w in app.webview_windows().values() {
        let _ = w.set_theme(t);
    }
    Ok(())
}

#[tauri::command]
fn autostart_set(app: AppHandle, on: bool) -> Result<(), String> {
    let m = app.autolaunch();
    let r = if on { m.enable() } else { m.disable() };
    r.map_err(|e| e.to_string())
}

/// 켜 두었으면 지금 앱의 위치로 다시 건다. 앱을 옮겨도 따라간다.
fn sync_autostart(app: &AppHandle) {
    let paths = tting_task_manager_config::Paths::from_env();
    let on = tting_task_manager_config::load(&paths).is_ok_and(|c| c.autostart == Some(true));
    if on && let Err(e) = app.autolaunch().enable() {
        tracing::warn!(error = %e, "login item not refreshed");
    }
}

/// 화면 언어를 바꿨다 (재시작 없이 트레이 · 알림 · 요청 헤더를 바꾼다).
#[tauri::command]
fn set_language(app: AppHandle, language: String) {
    apply_language(&app, &language);
}

fn current_language() -> String {
    let paths = tting_task_manager_config::Paths::from_env();
    let c = tting_task_manager_config::load(&paths).unwrap_or_default();
    let sys = tting_task_manager_platform::system_locale();
    tting_task_manager_i18n::resolve_language(c.language(), sys.as_deref())
}

/// 설정 파일이 바뀌었을 때 언어를 다시 맞춘다.
pub(crate) fn sync_language(app: &AppHandle) {
    let lang = current_language();
    if app.state::<Api>().lang() != lang {
        apply_language(app, &lang);
    }
}

fn apply_language(app: &AppHandle, lang: &str) {
    let Some(lang) = tting_task_manager_i18n::match_language(lang) else {
        return;
    };
    app.state::<Api>().set_lang(&lang);
    refresh_tray(app);
}

fn sync_quit_menu(app: &AppHandle, lang: &str) {
    let none = tting_task_manager_i18n::Vars::new();
    let label = app
        .state::<Shell>()
        .catalog
        .t(lang, "shell.tray.quit", &none);
    if let Err(e) = quit::sync_menu(app, &label) {
        tracing::warn!(error = %e, "app menu not changed");
    }
}

fn tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let shell = app.state::<Shell>();
    let none = tting_task_manager_i18n::Vars::new();
    let t = |k: &str| shell.catalog.t(lang, k, &none);
    let open = MenuItem::with_id(app, "open", t("shell.tray.open"), true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick", t("shell.quick_title"), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, quit::MENU_ID, t("shell.tray.quit"), true, None::<&str>)?;
    let status = app.state::<updater::Updates>().status();
    let (id, key, enabled) = status.menu_item();
    let mut vars = tting_task_manager_i18n::Vars::new();
    vars.insert(
        "version".into(),
        status.version().unwrap_or_default().into(),
    );
    let label = shell.catalog.t(lang, key, &vars);
    let update = MenuItem::with_id(app, id, label, enabled, None::<&str>)?;
    Menu::with_items(app, &[&open, &quick, &update, &sep, &quit])
}

pub(crate) fn refresh_tray(app: &AppHandle) {
    let lang = app.state::<Api>().lang();
    sync_quit_menu(app, &lang);
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Ok(menu) = tray_menu(app, &lang)
    {
        let _ = tray.set_menu(Some(menu));
    }
}

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let menu = tray_menu(app, lang)?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(APP_NAME)
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "open" => show_main(app),
            "quick" => quick::open(app),
            quit::MENU_ID => quit::ask(app),
            updater::MENU_CHECK => updater::check_now(app),
            updater::MENU_RESTART => {
                updater::restart(app);
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// SIGTERM · SIGINT 도 RunEvent::Exit 로 끝내 서버를 남기지 않는다. 설치 스크립트가 앱을 바꿀 때 보내므로
/// 트레이의 「끝내기」와 달리 에이전트 CLI 는 그대로 둔다.
fn exit_on_signal(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tting_task_manager_platform::shutdown_signal().await;
        tracing::info!("exit signal received");
        quit::keep_work();
        app.exit(0);
    });
}

pub fn run() {
    tting_task_manager_server_kit::init_tracing(
        "tting-task-manager-desktop",
        Some(&tting_task_manager_config::Paths::from_env().logs_dir()),
    );

    tutorial::mark_first_run(&tting_task_manager_config::Paths::from_env());
    let lang = current_language();
    let api = Api::new(lang.clone());
    let wd = Watchdog::new(api.screen());
    let shell = Shell {
        catalog: Arc::new(tting_task_manager_i18n::Catalog::embedded()),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(api)
        .manage(wd)
        .manage(legacy::Notice::default())
        .manage(shell)
        .manage(updater::Updates::default())
        .manage(quick::Quick::default())
        .manage(desk::Desk::default())
        .manage(cli::Runs::default())
        .manage(term::Term::default())
        .manage(voice::engine())
        .register_asynchronous_uri_scheme_protocol(plugin_scheme::SCHEME, plugin_scheme::handle)
        .register_asynchronous_uri_scheme_protocol(page_scheme::SCHEME, page_scheme::handle)
        .on_window_event(|w, ev| {
            desk::on_window_event(w, ev);
            // 창을 닫아도 트레이에 남아 서버가 돈다.
            if let WindowEvent::CloseRequested { api, .. } = ev {
                match w.label() {
                    "main" => {
                        let _ = w.hide();
                        // 창이 보이지 않는데 마이크가 열려 있지 않게 한다.
                        w.state::<tting_task_manager_voice::Voice>().stop();
                    }
                    quick::LABEL => quick::hide(w.app_handle()),
                    _ => return,
                }
                api.prevent_close();
            }
        })
        .invoke_handler(guard::main_only(tauri::generate_handler![
            app_version,
            tting_task_manager_call,
            tting_task_manager_batch,
            watchdog_state,
            legacy_data_notice,
            restart_servers,
            open_url,
            reveal_path,
            open_file,
            open_preview,
            open_local_path,
            open_chat_file,
            quit::quit_answer,
            pick_folder,
            set_theme,
            autostart_set,
            set_language,
            tutorial_get,
            tutorial_set,
            updater::update_state,
            updater::update_check,
            updater::update_restart,
            plugin_drop::plugin_drop_file,
            quick::quick_shortcut,
            quick::quick_shortcut_pause,
            quick::quick_hide,
            quick::quick_open_app,
            desk::desk_hits,
            desk::desk_state,
            desk::desk_out,
            desk::desk_focus,
            desk::desk_stretch,
            desk::desk_open_app,
            desk::desk_log,
            cli::cli_run,
            cli::cli_cancel,
            term::term_open,
            term::term_write,
            term::term_ack,
            term::term_resize,
            term::term_run,
            term::term_close,
            voice::voice_status,
            voice::voice_model_download,
            voice::voice_start,
            voice::voice_stop
        ]))
        .setup(move |app| {
            let handle = app.handle().clone();
            handle.state::<Watchdog>().spawn(handle.clone());
            // 옛 폴더 지우기는 수백 MB 일 수 있어 창을 막지 않게 따로 돈다.
            let h = handle.clone();
            std::thread::spawn(move || legacy::run(&h));
            sync_autostart(&handle);
            events::open_on_click(&handle);
            quick::sync(&handle);
            desk::sync(&handle);
            desk::spawn(handle.clone());
            events::spawn(handle.clone());
            updater::spawn(handle.clone());
            exit_on_signal(handle.clone());
            sync_quit_menu(&handle, &lang);
            if let Err(e) = build_tray(&handle, &lang) {
                tracing::warn!(error = %e, "tray failed");
            }
            if std::env::args().any(|a| a == "--minimized")
                && let Some(w) = app.get_webview_window("main")
            {
                let _ = w.hide();
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("tauri app");

    app.run(|handle, ev| match ev {
        RunEvent::Exit => {
            handle.state::<tting_task_manager_voice::Voice>().stop();
            handle.state::<term::Term>().shutdown();
            handle.state::<cli::Runs>().shutdown();
            handle.state::<Watchdog>().shutdown();
            quit::end_work();
            updater::install_before_restart(handle);
        }
        // macOS 독 아이콘을 누르면 창을 다시 연다.
        #[cfg(target_os = "macos")] // cfg-allow: Reopen 은 macOS 에만 있는 Tauri 이벤트다
        RunEvent::Reopen { .. } => show_main(handle),
        _ => {}
    });
}
