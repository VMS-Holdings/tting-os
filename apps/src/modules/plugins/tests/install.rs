//! 로컬 픽스처 서버(GitHub 릴리스 흉내)로 레지스트리 검증 · 설치 · 실행 · 거절을 본다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use serde_json::{Value, json};
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_plugins::PluginService;
use tting_task_manager_plugins::registry::Remote;
use tting_task_manager_runtime::{Approved, PluginTools};
use tting_task_manager_secrets::{SecretKey, SecretString};

const REPO: &str = "VMS-Holdings/tting-task-manager-plugin";
const ID: &str = "fixture";
/// 이 버전만 지금 앱보다 높은 앱을 요구한다.
const NEEDS_NEWER_APP: &str = "0.9.0";

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

struct Fixture {
    base: String,
    files: Files,
    keys: minisign::KeyPair,
    _home: tempfile::TempDir,
    paths: Paths,
    ctx: Arc<tting_task_manager_runtime::Ctx>,
    svc: Arc<PluginService>,
    /// 소개 꾸러미 (언어 → 자산). 있으면 레지스트리에 싣는다
    about: Mutex<Option<Value>>,
}

async fn releases(
    State(f): State<Files>,
    Path((_o, _r)): Path<(String, String)>,
) -> impl IntoResponse {
    let files = f.lock().unwrap();
    if files.contains_key("__limited") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut tags: Vec<&str> = files
        .keys()
        .filter_map(|k| k.split('/').nth(4))
        .filter(|t| t.starts_with("registry-v"))
        .collect();
    tags.sort();
    tags.dedup();
    let base = files.get("__base").cloned().unwrap_or_default();
    let base = String::from_utf8(base).unwrap();
    let list: Vec<Value> = tags
        .iter()
        .map(|t| {
            let assets: Vec<Value> = ["registry.json", "registry.json.minisig"]
                .iter()
                .map(|n| json!({"name": n, "browser_download_url": format!("{base}/dl/{REPO}/releases/download/{t}/{n}")}))
                .collect();
            json!({"tag_name": t, "assets": assets})
        })
        .collect();
    axum::Json(list).into_response()
}

async fn download(State(f): State<Files>, Path(rest): Path<String>) -> impl IntoResponse {
    if rest.ends_with("/releases/latest")
        && let Some(tag) = f.lock().unwrap().get("__latest")
    {
        let tag = String::from_utf8_lossy(tag);
        return axum::response::Redirect::to(&format!("/dl/{REPO}/releases/tag/{tag}"))
            .into_response();
    }
    match f.lock().unwrap().get(&rest) {
        Some(b) => (StatusCode::OK, b.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn tgz(entries: &[(&str, Vec<u8>, u32)]) -> Vec<u8> {
    let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    for (name, data, mode) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(*mode);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        b.append_data(&mut h, format!("./{name}"), data.as_slice())
            .unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn manifest(version: &str, network: &[&str]) -> Value {
    json!({
        "id": ID, "version": version, "manifestVersion": 1, "minAppVersion": "0.1.0",
        "name": "$t:name", "description": "$t:description", "category": "developer",
        "publisher": "tting official", "channel": "stable",
        "server": {"bin": "bin/fixture", "args": []}, "ui": "ui/index.html",
        "menu": {"section": "tools", "label": "$t:name"},
        "settings": [
            {"key": "greeting", "type": "text", "label": "$t:s.greeting", "default": "", "maxLength": 40},
            {"key": "token", "type": "secret", "label": "$t:s.token"}
        ],
        "mcp": {"name": "fixture", "args": ["mcp"]},
        "permissions": {"network": network, "filesystem": ["data"], "run": [],
                        "app": ["tasks:read", "app.finish", "memory:read"]},
        "contributes": {"views": [{"slot": "tasks.view", "id": "folder", "label": "$t:name", "entry": "ui/index.html", "order": 40}]},
        "platforms": [tting_task_manager_platform::platform_name()]
    })
}

fn bundle(version: &str, network: &[&str]) -> Vec<u8> {
    bundle_of(&manifest(version, network))
}

fn bundle_of(manifest: &Value) -> Vec<u8> {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_tting-task-manager-plugin-fixture")).unwrap();
    let bin = format!("bin/fixture{}", std::env::consts::EXE_SUFFIX);
    tgz(&[
        ("plugin.json", manifest.to_string().into_bytes(), 0o644),
        (&bin, exe, 0o755),
        ("locales/en.json", br#"{"name":"Fixture","description":"Test","s":{"greeting":"Greeting","token":"Token"}}"#.to_vec(), 0o644),
        ("locales/ko.json", r#"{"name":"픽스처","description":"시험","s":{"greeting":"인사","token":"토큰"}}"#.as_bytes().to_vec(), 0o644),
        ("ui/index.html", b"<!doctype html><script></script>".to_vec(), 0o644),
        ("migrations/0001_init.sql", b"CREATE TABLE notes (body TEXT NOT NULL) STRICT;".to_vec(), 0o644),
    ])
}

impl Fixture {
    async fn new() -> Self {
        Self::with_db(None).await
    }

    async fn with_db(app_db: Option<tting_task_manager_db::Store>) -> Self {
        tting_task_manager_platform::sandbox::use_launcher(
            env!("CARGO_BIN_EXE_tting-task-manager-plugin-fixture").into(),
        );
        let files: Files = Arc::default();
        let app = Router::new()
            .route("/api/repos/{o}/{r}/releases", get(releases))
            .route("/dl/{*rest}", get(download))
            .with_state(files.clone());
        let base = tting_task_manager_testkit::serve(app).await;
        files
            .lock()
            .unwrap()
            .insert("__base".into(), base.clone().into_bytes());
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), tting_task_manager_testkit::repo_root());
        paths.ensure().unwrap();
        let mut config = Config::default();
        config.tting.api_url = format!("{base}/dl");
        config.tting.mcp_url = format!("{base}/mcp");
        let ctx = tting_task_manager_runtime::Ctx::for_test(
            paths.clone(),
            config,
            tting_task_manager_runtime::Stores {
                app: app_db,
                memory: None,
            },
        );
        let keys = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519)
            .unwrap();
        let svc = PluginService::new(
            ctx.clone(),
            Remote::new(&format!("{base}/api"), &format!("{base}/dl")),
            vec![keys.pk.to_base64()],
        );
        Self {
            base,
            files,
            keys,
            _home: home,
            paths,
            ctx,
            svc,
            about: Mutex::new(None),
        }
    }

    fn put(&self, path: &str, body: Vec<u8>) {
        self.files.lock().unwrap().insert(path.into(), body);
    }

    fn asset_url(&self, version: &str) -> String {
        let p = tting_task_manager_platform::platform_name();
        format!(
            "{}/dl/{REPO}/releases/download/{ID}-v{version}/{ID}-{version}-{p}.tar.gz",
            self.base
        )
    }

    /// 묶음을 올리고 (sha 를 덮어쓸 수 있다) 그 버전들로 레지스트리를 서명해 낸다.
    fn publish(
        &self,
        serial: u64,
        versions: &[(&str, Vec<u8>, Option<&str>)],
        delisted: Value,
        sign_with: Option<&minisign::KeyPair>,
    ) {
        let p = tting_task_manager_platform::platform_name();
        let mut vs = Vec::new();
        for (v, body, sha) in versions {
            let url = self.asset_url(v);
            self.put(
                url.strip_prefix(&format!("{}/dl/", self.base)).unwrap(),
                body.clone(),
            );
            let sha = sha
                .map(str::to_string)
                .unwrap_or_else(|| tting_task_manager_base::hash::sha256_hex(body));
            let min_app = if *v == NEEDS_NEWER_APP {
                "9.0.0"
            } else {
                "0.1.0"
            };
            vs.push(
                json!({"version": v, "manifestVersion": 1, "minAppVersion": min_app,
                "releasedAt": "2026-12-20T00:00:00Z", "notes": format!("- What {v} changes."),
                "assets": {p: {"url": url, "sha256": sha, "size": body.len()}}}),
            );
        }
        let mut plugin = json!({"id": ID, "channel": "stable", "category": "developer", "publisher": "tting official",
            "name": {"en": "Fixture", "ko": "픽스처"}, "description": {"en": "Test"}, "versions": vs});
        if let Some(packs) = self.about.lock().unwrap().clone() {
            plugin["about"] = json!({"version": serial, "packs": packs});
        }
        let reg = json!({"schema": 1, "serial": serial, "generated_at": "2026-12-14T00:00:00Z", "repo": REPO,
            "plugins": [plugin,
                {"id": "folders", "channel": "stable", "name": {"en": "Folders"}, "description": {"en": "Old"}, "versions": []}],
            "delisted": delisted}).to_string();
        let kp = sign_with.unwrap_or(&self.keys);
        let sig = minisign::sign(
            Some(&kp.pk),
            &kp.sk,
            reg.as_bytes(),
            Some("tting-task-manager plugin registry"),
            None,
        )
        .unwrap();
        let tag = format!("{REPO}/releases/download/registry-v{serial:04}");
        self.put(&format!("{tag}/registry.json"), reg.into_bytes());
        self.put(
            &format!("{tag}/registry.json.minisig"),
            sig.to_string().into_bytes(),
        );
    }

    /// 언어마다 글 하나와 그림 하나가 든 소개 꾸러미를 올린다.
    fn put_about(&self, langs: &[&str], sha: Option<&str>) {
        let mut packs = serde_json::Map::new();
        for lang in langs {
            let body = tgz(&[
                (
                    "about.json",
                    json!({"screens": [{"image": "now", "title": lang}]})
                        .to_string()
                        .into_bytes(),
                    0o644,
                ),
                ("now-light.webp", lang.as_bytes().to_vec(), 0o644),
            ]);
            let path = format!("{REPO}/releases/download/{ID}-about-v1/{ID}-about-{lang}.tar.gz");
            let sha = sha
                .map(str::to_string)
                .unwrap_or_else(|| tting_task_manager_base::hash::sha256_hex(&body));
            packs.insert(lang.to_string(), json!({"url": format!("{}/dl/{path}", self.base), "sha256": sha, "size": body.len()}));
            self.put(&path, body);
        }
        *self.about.lock().unwrap() = Some(Value::Object(packs));
    }

    fn clear_registries(&self) {
        self.files
            .lock()
            .unwrap()
            .retain(|k, _| !k.contains("/registry-v"));
    }
}

#[tokio::test]
async fn install_run_configure_and_remove() {
    let f = Fixture::new().await;
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);

    let first = f.svc.install(ID, None, None).await.unwrap();
    assert_eq!(first["status"], "consent_required");
    assert!(
        !f.paths.plugins_dir().join(ID).exists(),
        "동의 전에는 설치하지 않는다"
    );
    let consent = first["consent"].as_str().unwrap().to_string();
    assert_eq!(
        f.svc.install(ID, None, Some("wrong")).await.unwrap()["status"],
        "consent_required"
    );

    // SAFETY: 이 시험 프로세스 안에서만 쓰는 값. 플러그인에 물려지지 않는지 본다.
    unsafe { std::env::set_var("TTING_TASK_MANAGER_FIXTURE_LEAK", "x") };
    let done = f.svc.install(ID, None, Some(&consent)).await.unwrap();
    assert_eq!(done["status"], "installed");
    assert!(
        f.paths
            .plugins_dir()
            .join(ID)
            .join("0.1.0/bin")
            .join(format!("fixture{}", std::env::consts::EXE_SUFFIX))
            .is_file()
    );

    let r = f
        .svc
        .call(ID, "greet", json!({"name": "Ana"}))
        .await
        .unwrap();
    assert_eq!(r["text"], "Hello, Ana!");
    let env = f.svc.call(ID, "env", json!({})).await.unwrap();
    assert_eq!(env["id"], ID);
    assert!(env["leak"].is_null(), "앱 서버 환경변수는 넘기지 않는다");

    std::fs::write(f.paths.config_file(), "language: en\n").unwrap();
    let rev = tting_task_manager_config::revision_of("language: en\n");
    f.svc
        .configure(ID, "greeting", json!("Hi"), Some(&rev))
        .await
        .unwrap();
    assert_eq!(
        f.svc
            .call(ID, "greet", json!({"name": "Ana"}))
            .await
            .unwrap()["text"],
        "Hi, Ana!"
    );
    let e = f
        .svc
        .configure(ID, "token", json!("x"), None)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_secret_via_configure"));
    assert!(
        !std::fs::read_to_string(f.paths.config_file())
            .unwrap()
            .contains("token")
    );

    f.svc
        .set_secret(ID, "token", SecretString::new("s3"))
        .await
        .unwrap();
    let got = f
        .svc
        .call(ID, "secret", json!({"key": "token"}))
        .await
        .unwrap();
    assert_eq!(got["result"]["value"], "s3");
    let shim = tting_task_manager_plugins::internal_rpc(f.ctx.clone())
        .call(
            tting_task_manager_plugins::SECRETS_METHOD,
            json!({"id": ID}),
        )
        .await
        .unwrap();
    assert_eq!(
        shim,
        json!({"token": "s3"}),
        "CLI 심은 선언한 비밀만 내부 RPC 로 받는다"
    );
    let denied = f
        .svc
        .call(ID, "secret", json!({"key": "other"}))
        .await
        .unwrap();
    assert!(
        denied["error"]["message"]
            .as_str()
            .unwrap()
            .contains("forbidden")
    );
    let run = f.svc.call(ID, "run", json!({"cmd": "ls"})).await.unwrap();
    assert!(
        run["error"]["message"]
            .as_str()
            .unwrap()
            .contains("forbidden")
    );

    let list = f.svc.list().await.unwrap();
    let item = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == ID)
        .unwrap();
    assert_eq!(item["name"], "Fixture");
    assert_eq!(item["secrets"][0]["set"], true);
    assert!(
        item["mcp"]["commands"]["claude"]
            .as_str()
            .unwrap()
            .ends_with("tting-task-manager plugin-mcp fixture")
    );
    assert_eq!(list["items"].as_array().unwrap().len(), 1);

    f.svc.remove(ID).await.unwrap();
    assert!(!f.paths.plugins_dir().join(ID).exists());
    assert!(tting_task_manager_plugins::state::read(&f.paths).is_empty());
    let e = f.svc.call(ID, "greet", json!({})).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_not_running"));
}

#[tokio::test]
async fn wrong_signature_keeps_previous_registry() {
    let f = Fixture::new().await;
    let other =
        minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
    f.publish(
        1,
        &[("0.1.0", bundle("0.1.0", &[]), None)],
        json!([]),
        Some(&other),
    );
    let c = f.svc.catalog(true).await.unwrap();
    assert_eq!(c["items"].as_array().unwrap().len(), 0);
    assert_eq!(
        c["registry"]["error"]["key"],
        "server.error.plugin_registry_signature"
    );
    let e = f.svc.install(ID, None, None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_registry_signature"));

    f.clear_registries();
    f.publish(2, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    assert_eq!(f.svc.catalog(true).await.unwrap()["registry"]["serial"], 2);
    f.publish(
        3,
        &[("0.2.0", bundle("0.2.0", &[]), None)],
        json!([]),
        Some(&other),
    );
    let c = f.svc.catalog(true).await.unwrap();
    assert_eq!(c["registry"]["serial"], 2, "서명이 틀리면 이전 것을 쓴다");
    assert!(
        c["registry"]["stale"]
            .as_str()
            .unwrap()
            .contains("signature")
    );
}

#[tokio::test]
async fn serial_rollback_is_rejected() {
    let f = Fixture::new().await;
    f.publish(5, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    assert_eq!(f.svc.registry(true).await.unwrap().serial, 5);
    f.clear_registries();
    f.publish(4, &[("0.0.9", bundle("0.0.9", &[]), None)], json!([]), None);
    let reg = f.svc.registry(true).await.unwrap();
    assert_eq!(reg.serial, 5);
    assert!(f.svc.registry_error().unwrap().contains("older"));
}

#[tokio::test]
async fn sha_mismatch_leaves_nothing_on_disk() {
    let f = Fixture::new().await;
    let wrong = "0".repeat(64);
    f.publish(
        1,
        &[("0.1.0", bundle("0.1.0", &[]), Some(wrong.as_str()))],
        json!([]),
        None,
    );
    let e = f.svc.install(ID, None, None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_hash_mismatch"));
    assert!(!f.paths.plugins_dir().join(ID).exists());
    let staging = f.paths.plugins_dir().join(".staging");
    assert!(!staging.exists() || std::fs::read_dir(staging).unwrap().next().is_none());
}

#[tokio::test]
async fn update_asks_again_when_permissions_grow_and_security_delist_disables() {
    let f = Fixture::new().await;
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    let c = f.svc.install(ID, None, None).await.unwrap()["consent"]
        .as_str()
        .unwrap()
        .to_string();
    f.svc.install(ID, None, Some(&c)).await.unwrap();

    f.publish(
        2,
        &[("0.2.0", bundle("0.2.0", &["api.example.com"]), None)],
        json!([]),
        None,
    );
    let u = f.svc.update(ID, None).await.unwrap();
    assert_eq!(u["status"], "consent_required");
    assert_eq!(u["permissions"]["network"][0], "api.example.com");
    let st = tting_task_manager_plugins::state::read(&f.paths);
    assert_eq!(st[ID].version.as_deref(), Some("0.1.0"));
    let u = f.svc.update(ID, u["consent"].as_str()).await.unwrap();
    assert_eq!(u["version"], "0.2.0");
    assert_eq!(
        f.svc.call(ID, "greet", json!({"name": "B"})).await.unwrap()["text"],
        "Hello, B!"
    );

    f.publish(3, &[], json!([{"id": ID, "reason": "security"}]), None);
    f.svc.registry(true).await.unwrap();
    let st = tting_task_manager_plugins::state::read(&f.paths);
    assert_eq!(st[ID].delisted.as_deref(), Some("security"));
    assert!(!st[ID].enabled);
    let e = f.svc.toggle(ID, true).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_delisted"));
    f.svc.shutdown_all().await;
}

/// DB 캐시: 서버를 다시 띄워도 이미 믿은 serial 보다 작은 레지스트리는 거절한다.
#[tokio::test]
async fn cached_serial_survives_restart() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
    let f = Fixture::with_db(Some(db.store.clone())).await;
    f.publish(7, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    assert_eq!(f.svc.registry(true).await.unwrap().serial, 7);
    let again = tting_task_manager_plugins::PluginService::new(
        tting_task_manager_runtime::Ctx::for_test(
            f.paths.clone(),
            Config::default(),
            tting_task_manager_runtime::Stores {
                app: Some(db.store.clone()),
                memory: None,
            },
        ),
        Remote::new(&format!("{}/api", f.base), &format!("{}/dl", f.base)),
        vec![f.keys.pk.to_base64()],
    );
    f.clear_registries();
    f.publish(6, &[("0.0.9", bundle("0.0.9", &[]), None)], json!([]), None);
    assert_eq!(again.registry(true).await.unwrap().serial, 7);
    assert!(again.registry_error().unwrap().contains("older"));
}

/// GitHub API 한도에 걸려도 맨 앞 릴리스가 레지스트리면 받는다.
#[tokio::test]
async fn registry_does_not_need_the_github_api() {
    let f = Fixture::new().await;
    f.publish(3, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    f.put("__limited", vec![]);
    f.put("__latest", b"registry-v0003".to_vec());
    assert_eq!(f.svc.registry(true).await.unwrap().serial, 3);
    assert_eq!(f.svc.registry_error(), None);
    f.put("__latest", b"hello-v0.1.0".to_vec());
    assert_eq!(f.svc.registry(true).await.unwrap().serial, 3);
    assert!(f.svc.registry_error().unwrap().contains("403"));
}

async fn installed(network: &[&str]) -> Fixture {
    installed_as(manifest("0.1.0", network)).await
}

async fn installed_as(manifest: Value) -> Fixture {
    let f = Fixture::new().await;
    f.publish(1, &[("0.1.0", bundle_of(&manifest), None)], json!([]), None);
    let ask = f.svc.install(ID, None, None).await.unwrap();
    let done = match f.svc.install(ID, None, ask["consent"].as_str()).await {
        Ok(v) => v,
        // 플러그인이 곧바로 끝나면 까닭은 플러그인 로그(stderr)에만 남는다.
        Err(e) => {
            let log = f.paths.logs_dir().join(format!("plugin-{ID}.log"));
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            panic!("install: {e:?}\n--- {} ---\n{text}", log.display());
        }
    };
    assert_eq!(done["status"], "installed");
    f
}

fn listener() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || for _ in l.incoming() {});
    addr
}

#[tokio::test]
async fn sandbox_keeps_the_plugin_in_its_own_folder() {
    if !tting_task_manager_platform::sandbox::is_enforced() {
        return;
    }
    let f = installed(&[]).await;
    let data = f.paths.data_dir();
    let other = f.paths.plugin_data_dir("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::create_dir_all(f.paths.index_dir()).unwrap();
    for p in [
        f.paths.app_db_file(),
        f.paths.memory_db_file(),
        f.paths.index_dir().join("graph.sqlite"),
        other.join("other.sqlite"),
    ] {
        std::fs::write(p, "secret").unwrap();
    }
    std::fs::write(f.paths.config_file(), "language: en\n").unwrap();
    let own = f.paths.plugin_data_dir(ID);
    let home = dirs::home_dir().unwrap();
    let hidden = [
        f.paths.app_db_file(),
        f.paths.memory_db_file(),
        f.paths.index_dir(),
        other.join("other.sqlite"),
        f.paths.config_file(),
        home.clone(),
        home.join("Library/Keychains"),
    ];
    let s = |p: &std::path::Path| p.to_string_lossy().to_string();
    let r = f
        .svc
        .call(
            ID,
            "probe",
            json!({
                "read": hidden.iter().map(|p| s(p)).chain([s(&own.join("fixture.sqlite"))]).collect::<Vec<_>>(),
                "write": [s(&data.join("app.sqlite")), s(&other.join("x")), s(&own.join("mine.txt"))],
                "connect": listener(),
            }),
        )
        .await
        .unwrap();
    let read = r["read"].as_array().unwrap();
    for (p, ok) in hidden.iter().zip(read) {
        assert_eq!(ok, false, "{} must be hidden", p.display());
    }
    assert_eq!(read.last().unwrap(), true, "own storage is readable");
    assert_eq!(r["write"], json!([false, false, true]));
    assert_eq!(
        std::fs::read_to_string(f.paths.app_db_file()).unwrap(),
        "secret"
    );
    assert_eq!(
        r["connect"], false,
        "no permissions.network means no network"
    );
    assert_eq!(r["db"], 1, "bundle migrations ran on the plugin's own file");
    let again = f.svc.call(ID, "probe", json!({})).await.unwrap();
    assert_eq!(again["db"], 2);
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn declared_network_is_open() {
    if !tting_task_manager_platform::sandbox::is_enforced() {
        return;
    }
    let f = installed(&["*"]).await;
    let r = f
        .svc
        .call(ID, "probe", json!({"connect": listener()}))
        .await
        .unwrap();
    assert_eq!(
        r["connect"],
        tting_task_manager_platform::sandbox::NETWORK_REACHES_LOOPBACK
    );
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn host_call_follows_scopes_origin_and_approval() {
    use tting_task_manager_plugins::access::Origin;
    let f = installed(&[]).await;
    let mut rpc = tting_task_manager_server_kit::Rpc::new();
    for m in [
        "app.tasks",
        "app.finish",
        "settings.get",
        "knowledge.search",
        "app.update",
        "skillhub.install",
    ] {
        rpc.on(
            m,
            move |a| async move { Ok(json!({"called": m, "args": a})) },
        );
    }
    let rpc = Arc::new(rpc);
    f.svc.bind_app_rpc(&rpc);

    let via = |method: &str| json!({"method": method, "args": {}});
    let r = f.svc.call(ID, "host", via("app.tasks")).await.unwrap();
    assert_eq!(r["result"]["called"], "app.tasks");
    assert_eq!(
        r["result"]["args"]["_via"],
        json!({"plugin": ID, "origin": "process"})
    );
    for m in [
        "app.finish",
        "settings.get",
        "app.update",
        "skillhub.install",
    ] {
        let r = f.svc.call(ID, "host", via(m)).await.unwrap();
        assert!(
            r["error"].is_object(),
            "{m} must be refused from the process"
        );
    }
    let screen = f
        .svc
        .host_call(
            ID,
            "app.finish",
            json!({"_via": {"plugin": "other", "origin": "process"}}),
            Origin::Screen,
        )
        .await
        .unwrap();
    assert_eq!(screen["called"], "app.finish");
    assert_eq!(
        screen["args"]["_via"],
        json!({"plugin": ID, "origin": "screen"}),
        "a plugin cannot claim another source"
    );

    let e = f
        .svc
        .host_call(
            ID,
            "skillhub.install",
            json!({"name": "notes", "provider": "codex"}),
            Origin::Screen,
        )
        .await
        .unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.plugin_forbidden"),
        "writing into agent folders is never open to plugins, even from their screen"
    );

    let mut events = f.ctx.events.subscribe();
    let svc = f.svc.clone();
    let asking = tokio::spawn(async move {
        svc.host_call(ID, "knowledge.search", json!({}), Origin::Screen)
            .await
    });
    let ev = events.recv().await.unwrap();
    assert_eq!(
        (ev.kind.as_str(), ev.data["scope"].as_str()),
        ("plugin_ask", Some("memory:read"))
    );
    f.svc.grant(ID, "memory:read", Some("allow")).await.unwrap();
    assert_eq!(asking.await.unwrap().unwrap()["called"], "knowledge.search");

    f.svc.grant(ID, "app.finish", Some("deny")).await.unwrap();
    let e = f
        .svc
        .host_call(ID, "app.finish", json!({}), Origin::Screen)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_forbidden"));
    assert!(
        f.svc.grant(ID, "app.finish", Some("allow")).await.is_err(),
        "actions are screen or deny"
    );

    let perms = f.svc.permissions(ID).await.unwrap();
    assert_eq!(perms["items"].as_array().unwrap().len(), 3);
    let views = f.svc.views("tasks.view").await.unwrap();
    assert!(
        views["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["key"] == "fixture.folder")
    );
    let frame = f.svc.frame(ID, Some("folder")).await.unwrap();
    assert_eq!(frame["entry"], "index.html");
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn builtin_window_draws_through_the_same_view_and_host_call_path() {
    use tting_task_manager_plugins::access::Origin;
    let f = installed(&[]).await;
    let mut rpc = tting_task_manager_server_kit::Rpc::new();
    for m in [
        "app.tasks",
        "app.move",
        "app.delete",
        "settings.get",
        "app.people",
        "knowledge.pending",
        "chat.send",
        "note.purge",
    ] {
        rpc.on(
            m,
            move |a| async move { Ok(json!({"called": m, "args": a})) },
        );
    }
    let rpc = Arc::new(rpc);
    f.svc.bind_app_rpc(&rpc);

    let views = f.svc.views("tasks.view").await.unwrap();
    let keys: Vec<&str> = views["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["builtin"] == true)
        .map(|v| v["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["window.board", "window.list"]);

    let frame = f.svc.frame("window", Some("board")).await.unwrap();
    assert_eq!(
        (
            frame["entry"].as_str(),
            frame["builtin"].as_bool(),
            frame["files"].as_bool()
        ),
        (Some("index.html"), Some(true), Some(false))
    );
    assert!(
        frame["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "tasks:read")
    );
    assert!(
        f.svc.ui_root("window").await.is_err(),
        "nothing on disk to serve"
    );

    let call = |m: &'static str, o| {
        let svc = f.svc.clone();
        async move { svc.host_call("window", m, json!({}), o).await }
    };
    assert_eq!(
        call("app.tasks", Origin::Screen).await.unwrap()["called"],
        "app.tasks"
    );
    assert_eq!(
        call("app.move", Origin::Screen).await.unwrap()["called"],
        "app.move"
    );
    assert_eq!(
        call("app.delete", Origin::Screen).await.unwrap()["called"],
        "app.delete"
    );
    assert!(call("app.delete", Origin::Process).await.is_err());
    assert!(call("settings.get", Origin::Screen).await.is_err());
    assert!(f.svc.drop_target("window", "a.txt").await.is_err());

    for (slot, key) in [
        ("today.view", "window.today"),
        ("people.view", "window.people"),
    ] {
        let v = f.svc.views(slot).await.unwrap();
        assert_eq!(v["items"][0]["key"], key, "{slot}");
    }
    assert_eq!(
        call("app.people", Origin::Screen).await.unwrap()["called"],
        "app.people"
    );
    // 처음 쓸 때 묻는 범위도 내장 window 는 묻지 않는다
    assert_eq!(
        call("knowledge.pending", Origin::Screen).await.unwrap()["called"],
        "knowledge.pending"
    );
    assert!(call("chat.send", Origin::Screen).await.is_ok());
    assert!(call("chat.send", Origin::Process).await.is_err());
    assert!(call("note.purge", Origin::Screen).await.is_ok());
    assert!(call("note.purge", Origin::Process).await.is_err());
    let frame = f.svc.frame("window", Some("today")).await.unwrap();
    assert!(
        frame["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "memory:read")
    );
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn dropped_files_land_in_the_plugin_data_folder() {
    let f = installed(&[]).await;
    let r = f.svc.drop_target(ID, "../../보고서.pdf").await.unwrap();
    let path = std::path::PathBuf::from(r["path"].as_str().unwrap());
    assert!(path.starts_with(f.ctx.paths.plugin_data_dir(ID).join("drops")));
    assert_eq!(path.file_name().unwrap(), "보고서.pdf");
    assert!(path.parent().unwrap().is_dir());
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn a_file_made_by_the_plugin_is_copied_out_of_its_folder_only() {
    let f = installed(&[]).await;
    let data = f.paths.plugin_data_dir(ID);
    let downloads = tempfile::tempdir().unwrap();
    let save = |file: &'static str| {
        let (svc, dir) = (f.svc.clone(), downloads.path().to_path_buf());
        async move { svc.save_file_to(ID, file, dir).await }
    };
    std::fs::create_dir_all(data.join("tmp/export")).unwrap();
    std::fs::write(data.join("tmp/export/발주서.xlsx"), "one").unwrap();
    for name in ["발주서.xlsx", "발주서 (2).xlsx"] {
        let r = save("tmp/export/발주서.xlsx").await.unwrap();
        let to = downloads.path().join(name);
        assert_eq!(r, json!({"path": to, "name": name}));
        assert_eq!(std::fs::read_to_string(to).unwrap(), "one");
    }

    let dir = downloads.path().join("tools");
    let mut done = json!({"summary": "ok", "files": ["tmp/export/발주서.xlsx"], "result": ["a"]});
    let r = f.svc.hand_over(ID, &mut done, dir.clone()).await;
    r.unwrap();
    let want = json!({"result": ["a"], "saved_files": [dir.join("발주서.xlsx")]});
    assert_eq!(done["result"], want);
    let mut bad = json!({"files": ["../../config.yml"], "result": {}});
    let r = f.svc.hand_over(ID, &mut bad, dir.clone()).await;
    assert_eq!(
        r.unwrap_err().key(),
        Some("server.error.plugin_save_missing")
    );
    std::fs::remove_dir_all(dir).unwrap();

    std::fs::write(f.paths.config_file(), "language: en\n").unwrap();
    let link = data.join("tmp/linked.yml");
    tting_task_manager_platform::symlink_file(&f.paths.config_file(), &link).unwrap();
    assert!(link.is_file());
    for bad in ["../../config.yml", "tmp/linked.yml", "tmp/export", "none"] {
        let e = save(bad).await.unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_save_missing"), "{bad}");
    }
    let absolute = f.paths.config_file().to_string_lossy().to_string();
    let dir = downloads.path().to_path_buf();
    assert!(f.svc.save_file_to(ID, &absolute, dir).await.is_err());
    assert_eq!(std::fs::read_dir(downloads.path()).unwrap().count(), 2);

    let dir = downloads.path().to_path_buf();
    let e = f.svc.save_file_to("window", "x", dir).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_no_save"));
    f.svc.toggle(ID, false).await.unwrap();
    let e = save("tmp/export/발주서.xlsx").await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_not_running"));
}

#[tokio::test]
async fn a_plugin_without_the_data_permission_cannot_save_and_may_own_its_header() {
    let mut m = manifest("0.1.0", &[]);
    m["permissions"]["filesystem"] = json!([]);
    m["menu"]["header"] = json!("own");
    let f = installed_as(m).await;
    std::fs::write(f.paths.plugin_data_dir(ID).join("a.csv"), "a").unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let dir = downloads.path().to_path_buf();
    let e = f.svc.save_file_to(ID, "a.csv", dir).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_no_save"));
    assert_eq!(std::fs::read_dir(downloads.path()).unwrap().count(), 0);

    assert_eq!(f.svc.frame(ID, None).await.unwrap()["header"], "own");
    let window = f.svc.frame("window", Some("board")).await.unwrap();
    assert_eq!(window["header"], "app");
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn a_plugin_keeps_its_own_dotted_secrets() {
    let f = installed(&[]).await;
    let key = "inlet.0190f3c2-7a1b.access_key";
    let theirs = SecretKey::parse(&format!("plugins/other/{key}")).unwrap();
    f.ctx
        .secrets
        .set(&theirs, SecretString::new("theirs"))
        .await
        .unwrap();
    let get = async |key: &str| {
        let r = f.svc.call(ID, "secret", json!({"key": key})).await;
        r.unwrap()
    };
    let set = async |args: Value| f.svc.call(ID, "set_secret", args).await.unwrap();

    assert_eq!(get(key).await["result"], json!({"value": null}));
    let r = set(json!({"key": key, "value": "mine-1"})).await;
    assert_eq!(r["result"], json!({"set": true}));
    assert_eq!(get(key).await["result"], json!({"value": "mine-1"}));
    let r = set(json!({"key": key, "value": null})).await;
    assert_eq!(r["result"], json!({"set": false}));
    assert_eq!(get(key).await["result"], json!({"value": null}));

    let longest = format!("a.{}", "b".repeat(126));
    let largest = "v".repeat(16 * 1024);
    for args in [
        json!({"key": longest, "value": "x"}),
        json!({"key": key, "value": largest}),
    ] {
        assert_eq!(set(args).await["result"], json!({"set": true}));
    }
    for bad in [
        "token",
        "other",
        "",
        ".a",
        "a.",
        "a..b",
        "Inlet.key",
        "../other/inlet.key",
        "../other.inlet",
        "other/inlet.key",
        "inlet.a/../../other",
        "inlet.key\n",
        &format!("{longest}b"),
    ] {
        let r = set(json!({"key": bad, "value": "hunter2"})).await;
        let said = r["error"]["message"].as_str().unwrap();
        assert!(!said.contains("hunter2"), "{said}");
        if bad != "token" {
            assert!(get(bad).await["error"].is_object(), "{bad}");
        }
    }
    for value in [json!(""), json!(1), json!(format!("{largest}v"))] {
        let r = set(json!({"key": key, "value": value})).await;
        assert!(r["error"].is_object());
    }
    assert!(set(json!({"key": key})).await["error"].is_object());
    assert_eq!(get(key).await["result"]["value"], largest);

    let shim = tting_task_manager_plugins::internal_rpc(f.ctx.clone())
        .call(
            tting_task_manager_plugins::SECRETS_METHOD,
            json!({"id": ID}),
        )
        .await
        .unwrap();
    assert_eq!(shim, json!({}));
    f.svc.remove(ID).await.unwrap();
    let left = f.ctx.secrets.list("plugins/").await.unwrap();
    assert_eq!(left, [theirs], "지운 플러그인의 비밀만 모두 사라진다");
}

#[tokio::test]
async fn the_account_country_is_all_a_plugin_learns_about_the_person() {
    use tting_task_manager_accounts::{oauth::TokenBundle, store};
    let f = installed(&[]).await;
    let answer = br#"{"country":"KR","email":"ana@example.com"}"#;
    f.put("v1/task-manager/account", answer.to_vec());
    let ask = async || {
        let r = f.svc.call(ID, "account", json!({})).await;
        r.unwrap()["result"].clone()
    };
    assert_eq!(ask().await, json!({"country": null}), "로그인 전");
    let b = TokenBundle {
        access_token: "at-1".into(),
        expires_at: Some("2099-01-01T00:00:00Z".into()),
        resource: format!("{}/mcp", f.base),
        provider: "tting".into(),
        ..Default::default()
    };
    store::save_bundle(f.ctx.secrets.as_ref(), &store::Owner::account("tting"), &b)
        .await
        .unwrap();
    assert_eq!(ask().await, json!({"country": "KR"}));
    f.svc.shutdown_all().await;
}

/// 앱이 낮아서 못 까는 판은 플랫폼이 없다고 하지 않고 필요한 앱 버전을 알린다. 개발 빌드는 최소 앱 버전을 보지 않는다.
#[tokio::test]
async fn too_old_app_names_the_needed_version() {
    let f = Fixture::new().await;
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    let old = PluginService::with_app_version(
        f.ctx.clone(),
        Remote::new(&format!("{}/api", f.base), &format!("{}/dl", f.base)),
        vec![f.keys.pk.to_base64()],
        Some("0.0.9".into()),
    );
    let c = old.catalog(true).await.unwrap();
    let it = &c["items"][0];
    assert_eq!(it["available"], false);
    assert_eq!(it["unavailable"], "app_version");
    assert_eq!(it["min_app_version"], "0.1.0");
    let e = old.install(ID, None, None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_needs_app"));

    let c = f.svc.catalog(true).await.unwrap();
    assert_eq!(c["items"][0]["available"], true);
    assert_eq!(c["items"][0]["unavailable"], Value::Null);
}

#[tokio::test]
async fn plugins_built_into_the_app_are_not_installed_or_enabled() {
    let f = Fixture::new().await;
    let e = f.svc.install("folders", None, None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_superseded"));
    let e = f.svc.update("folders", None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_superseded"));
}

/// 앱의 기본 기능은 플러그인 목록에 없다. 전에 깐 `folders` 는 기동 때 지우고 그 자료는 둔다.
#[tokio::test]
async fn basic_features_are_not_listed_and_an_old_folders_install_is_removed() {
    use tting_task_manager_plugins::state;
    let f = installed(&[]).await;
    let dir = f.paths.plugins_dir().join("folders");
    std::fs::create_dir_all(dir.join("0.1.2")).unwrap();
    let data = f.paths.plugin_db_file("folders");
    std::fs::create_dir_all(data.parent().unwrap()).unwrap();
    std::fs::write(&data, b"kept").unwrap();
    let mut st = state::read(&f.paths);
    st.insert("folders".into(), st[ID].clone());
    state::write(&f.paths, &st).unwrap();

    for v in [f.svc.list().await, f.svc.catalog(true).await] {
        let v = v.unwrap();
        let ids: Vec<_> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| &i["id"])
            .collect();
        assert_eq!(ids, [ID]);
    }

    f.svc.load_all().await;
    assert!(!dir.exists());
    assert!(!state::read(&f.paths).contains_key("folders"));
    assert!(state::read(&f.paths).contains_key(ID));
    assert_eq!(std::fs::read(&data).unwrap(), b"kept");
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn about_comes_in_the_language_of_the_screen_and_is_kept() {
    let f = Fixture::new().await;
    f.put_about(&["en", "ko"], None);
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    let item = f.svc.catalog(false).await.unwrap()["items"][0].clone();
    assert_eq!(item["about"], true);

    let want = f.ctx.lang();
    assert_eq!(f.svc.about(ID).await.unwrap()["screens"][0]["title"], want);
    let img = f.svc.about_image(ID, "now-light").await.unwrap();
    assert!(
        img["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/webp;base64,")
    );
    for bad in ["now-dark", "../about", "about.json", ""] {
        assert!(f.svc.about_image(ID, bad).await.is_err(), "{bad}");
    }
    assert!(
        !f.svc.list().await.unwrap().to_string().contains(".about"),
        "소개 폴더는 설치된 플러그인이 아니다"
    );

    f.files
        .lock()
        .unwrap()
        .retain(|k, _| !k.contains("-about-v"));
    assert!(
        f.svc.about(ID).await.is_ok(),
        "받아 둔 소개는 다시 받지 않는다"
    );
}

#[tokio::test]
async fn about_falls_back_to_english_and_refuses_a_wrong_hash() {
    let f = Fixture::new().await;
    f.put_about(&["en"], None);
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    assert_eq!(f.svc.about(ID).await.unwrap()["screens"][0]["title"], "en");
    assert!(f.svc.about("folders").await.unwrap().is_null());

    let f = Fixture::new().await;
    f.put_about(&["en"], Some(&"0".repeat(64)));
    f.publish(1, &[("0.1.0", bundle("0.1.0", &[]), None)], json!([]), None);
    let e = f.svc.about(ID).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.plugin_hash_mismatch"));
    assert!(!f.paths.plugins_dir().join(".about").join(ID).exists());
}

/// 지금까지 나온 알림: (key, vars, route).
fn told(
    rx: &mut tokio::sync::broadcast::Receiver<tting_task_manager_server_kit::ServerEvent>,
) -> Vec<Value> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter(|e| e.kind == "notice")
        .map(|e| e.data)
        .collect()
}

fn item(list: &Value) -> Value {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == ID)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn a_new_version_is_told_once_and_waits_for_the_person() {
    let f = installed(&[]).await;
    let mut rx = f.ctx.events.subscribe();
    let all: Vec<_> = ["0.1.0", "0.2.0", "0.3.0"]
        .iter()
        .map(|v| (*v, bundle(v, &[]), None))
        .collect();
    f.publish(2, &all, json!([]), None);

    f.svc.check_updates().await.unwrap();
    let news = told(&mut rx);
    assert_eq!(news.len(), 1, "{news:?}");
    assert_eq!(news[0]["key"], "plugins.notice_update");
    assert_eq!(news[0]["vars"]["version"], "0.3.0");
    assert_eq!(
        news[0]["route"],
        json!({"screen": "plugins", "key": ID, "tab": "changes"})
    );
    f.svc.check_updates().await.unwrap();
    f.svc.catalog(true).await.unwrap();
    assert!(told(&mut rx).is_empty(), "같은 버전은 한 번만 알린다");
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(
        (&it["version"], &it["update"]),
        (&json!("0.1.0"), &json!("0.3.0"))
    );

    let c = f.svc.changes(ID).await.unwrap();
    let rows: Vec<_> = c["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["version"].as_str().unwrap(),
                v["new"].as_bool().unwrap(),
                v["installed"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("0.3.0", true, false),
            ("0.2.0", true, false),
            ("0.1.0", false, true)
        ],
        "건너뛴 버전도 함께 보인다"
    );
    assert_eq!(c["items"][1]["notes"], "- What 0.2.0 changes.");
    assert!(
        c["items"][0]["url"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/{REPO}/releases/tag/{ID}-v0.3.0"))
    );

    f.svc.update(ID, None).await.unwrap();
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(
        (&it["version"], &it["update"]),
        (&json!("0.3.0"), &Value::Null)
    );
    let c = f.svc.changes(ID).await.unwrap();
    assert_eq!(c["items"][0]["installed"], true);
    assert!(
        c["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["new"] == false)
    );
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn a_switched_off_plugin_is_not_told_and_stays_off_after_an_update() {
    let f = installed(&[]).await;
    f.svc.toggle(ID, false).await.unwrap();
    let mut rx = f.ctx.events.subscribe();
    f.publish(2, &[("0.2.0", bundle("0.2.0", &[]), None)], json!([]), None);
    f.svc.check_updates().await.unwrap();
    assert!(told(&mut rx).is_empty());
    assert_eq!(item(&f.svc.list().await.unwrap())["update"], "0.2.0");
    f.svc.update(ID, None).await.unwrap();
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(
        (&it["version"], &it["enabled"], &it["active"]),
        (&json!("0.2.0"), &json!(false), &json!(false))
    );

    f.svc.toggle(ID, true).await.unwrap();
    f.publish(3, &[], json!([{"id": ID, "reason": "i18n"}]), None);
    f.svc.check_updates().await.unwrap();
    assert!(told(&mut rx).is_empty(), "배포가 끝난 것은 알리지 않는다");
    assert_eq!(item(&f.svc.list().await.unwrap())["update"], Value::Null);
    assert_eq!(f.svc.changes(ID).await.unwrap(), json!({"items": []}));
    f.svc.shutdown_all().await;
}

#[tokio::test]
async fn a_failed_update_keeps_the_old_version_running_and_says_why() {
    let f = installed(&[]).await;
    let wrong = "0".repeat(64);
    f.publish(
        2,
        &[("0.2.0", bundle("0.2.0", &[]), Some(wrong.as_str()))],
        json!([]),
        None,
    );
    f.svc.update(ID, None).await.unwrap_err();
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(it["version"], "0.1.0");
    assert_eq!(it["active"], true);
    assert_eq!(it["update"], "0.2.0");
    assert_eq!(
        it["update_error"]["key"],
        "server.error.plugin_hash_mismatch"
    );

    let exe = std::fs::read(env!("CARGO_BIN_EXE_tting-task-manager-plugin-fixture")).unwrap();
    let bin = format!("bin/fixture{}", std::env::consts::EXE_SUFFIX);
    let body = tgz(&[
        (
            "plugin.json",
            manifest("0.3.0", &[]).to_string().into_bytes(),
            0o644,
        ),
        (&bin, exe, 0o755),
        ("ui/index.html", b"<!doctype html>".to_vec(), 0o644),
        (
            "migrations/0001_init.sql",
            b"CREATE TABLE notes (body TEXT NOT NULL) STRICT;".to_vec(),
            0o644,
        ),
        ("migrations/0002_bad.sql", b"NOT SQL;".to_vec(), 0o644),
    ]);
    f.publish(3, &[("0.3.0", body, None)], json!([]), None);
    f.svc.update(ID, None).await.unwrap_err();
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(
        (&it["version"], &it["active"]),
        (&json!("0.1.0"), &json!(true))
    );
    assert!(it["update_error"].is_object());
    assert_eq!(it["error"], Value::Null, "돌아온 버전은 멀쩡하다");

    f.publish(4, &[("0.4.0", bundle("0.4.0", &[]), None)], json!([]), None);
    f.svc.update(ID, None).await.unwrap();
    let it = item(&f.svc.list().await.unwrap());
    assert_eq!(
        (&it["version"], &it["update_error"]),
        (&json!("0.4.0"), &Value::Null)
    );
    f.svc.shutdown_all().await;
}

/// 앱을 먼저 올려야 하는 버전은 알리지 않고, 변경 사항에 필요한 앱 버전과 함께 보인다.
#[tokio::test]
async fn a_version_for_a_newer_app_is_listed_but_not_offered() {
    let f = installed(&[]).await;
    let svc = PluginService::with_app_version(
        f.ctx.clone(),
        Remote::new(&format!("{}/api", f.base), &format!("{}/dl", f.base)),
        vec![f.keys.pk.to_base64()],
        Some("0.2.0".into()),
    );
    f.publish(
        2,
        &[
            ("0.1.0", bundle("0.1.0", &[]), None),
            (NEEDS_NEWER_APP, bundle(NEEDS_NEWER_APP, &[]), None),
        ],
        json!([]),
        None,
    );
    let mut rx = f.ctx.events.subscribe();
    svc.check_updates().await.unwrap();
    assert!(told(&mut rx).is_empty());
    let c = svc.changes(ID).await.unwrap();
    assert_eq!(c["items"][0]["version"], NEEDS_NEWER_APP);
    assert_eq!(c["items"][0]["needs_app"], "9.0.0");
    assert_eq!(c["items"][0]["new"], false);
    assert_eq!(c["items"][1]["needs_app"], Value::Null);
    f.svc.shutdown_all().await;
}

/// 켜진 플러그인의 도구를 모델이 부르는 길 그대로 부른다.
async fn call_tool(f: &Fixture, session: &str, tool: &str, args: Value) -> Result<Value, String> {
    let ctx = tting_task_manager_mcp::ToolCtx {
        session_id: Some(session.into()),
        ..Default::default()
    };
    let server = f.svc.tool_server(ID).expect("tool server");
    let out = server.call(tool, args, ctx).await;
    out.map(|o| o.result).map_err(|e| e.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_offers_tools_and_risky_ones_wait_for_the_person() {
    let f = installed(&[]).await;
    let tools: Arc<dyn PluginTools> = f.svc.clone();
    f.ctx.set_plugin_tools(&tools);
    let servers = f.ctx.plugin_servers();
    assert_eq!(servers[0].server_name(), "plugin-fixture");
    assert_eq!(servers[0].name, "Fixture");
    // 모양이 틀린 선언은 빠진다
    let names: Vec<&str> = servers[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["fixture_orders", "edit_fixture_order"]);

    let got = call_tool(&f, "S1", "fixture_orders", json!({"search": "a"})).await;
    let sent = json!({"name": "fixture_orders", "args": {"search": "a"}});
    assert_eq!(got.unwrap(), sent);
    let wrong = call_tool(&f, "S1", "fixture_orders", json!({"query": "a"})).await;
    let wrong = wrong.unwrap_err();
    assert!(
        wrong.contains("query") && wrong.contains("search"),
        "{wrong}"
    );

    let edit = "edit_fixture_order";
    let note = call_tool(&f, "S1", edit, json!({"action": "note", "id": "7"})).await;
    assert!(note.is_ok(), "{note:?}");
    let send = json!({"action": "send", "id": "7"});
    let held = call_tool(&f, "S1", edit, send.clone()).await.unwrap_err();
    assert!(held.contains("approval"), "{held}");
    let gone = json!({"action": "send", "id": "gone"});
    let gone = call_tool(&f, "S1", edit, gone).await.unwrap_err();
    assert!(gone.contains("no such order"), "{gone}");

    let card = tools.card(ID, edit, &send).await.unwrap();
    assert_eq!(
        (card.from.as_str(), card.title.as_str()),
        ("Fixture", "Send it?")
    );
    assert_eq!(card.rows[0].value, "7");
    tools.approve(Approved {
        session: "S1".into(),
        plugin: ID.into(),
        tool: edit.into(),
        args: send.clone(),
        stamp: card.stamp,
    });
    let other = json!({"action": "send", "id": "8"});
    assert!(call_tool(&f, "S1", edit, other).await.is_err());
    let done = call_tool(&f, "S1", edit, send.clone()).await.unwrap();
    assert_eq!(done["stamp"], "s1");
    assert!(call_tool(&f, "S1", edit, send).await.is_err(), "한 번만");

    f.svc.toggle(ID, false).await.unwrap();
    assert!(f.svc.tool_server(ID).is_none() && f.ctx.plugin_servers().is_empty());
    f.svc.toggle(ID, true).await.unwrap();
    assert!(f.svc.tool_server(ID).is_some());
}
