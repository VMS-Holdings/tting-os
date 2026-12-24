//! 여러 계정 시험 — 임시 HOME + 가짜 CLI(메모리 키체인). 실제 키체인·홈은 건드리지 않는다.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::sync::Notify;
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::testing::{ClaudeWatch, Holder, providers_view};
use tting_task_manager_chat::{Accounts, Home, Out, Runner, UsageCache, UsagePoller};
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore};

const CLAUDE: &str = "Claude Code-credentials";

/// 가짜 CLI. 브라우저 로그인은 `next` 의 사람으로 끝난다 (없으면 취소할 때까지 기다린다).
#[derive(Default)]
struct Fake {
    home: std::path::PathBuf,
    keychain: Mutex<BTreeMap<String, String>>,
    calls: Mutex<Vec<String>>,
    next: Mutex<Option<&'static str>>,
    /// `claude auth status` 가 늘 이 사람이라고 한다
    stuck: Mutex<Option<&'static str>>,
    signed_out: Mutex<bool>,
    /// 키체인 쓰기의 앞 몇 번을 건너뛴 뒤 몇 번 실패하는가
    bad_writes: Mutex<(usize, usize)>,
    missing: Mutex<Vec<&'static str>>,
    desktop: Mutex<Vec<&'static str>>,
    waiting: Notify,
}

fn claude_login(token: &str) -> Value {
    json!({"accessToken": token, "refreshToken": format!("r-{token}")})
}

fn profile(who: &str) -> Value {
    json!({"accountUuid": format!("u-{who}"), "organizationUuid": "o", "organizationName": format!("{who} Inc"), "emailAddress": format!("{who}@x.com")})
}

fn arg<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).map(String::as_str)
}

fn ok(s: impl Into<String>) -> AppResult<Out> {
    Ok(Out {
        ok: true,
        stdout: s.into(),
        stderr: String::new(),
    })
}

impl Fake {
    fn put(&self, service: &str, v: impl Into<String>) {
        self.keychain
            .lock()
            .unwrap()
            .insert(service.into(), v.into());
    }
    fn item(&self, service: &str) -> Option<Value> {
        let v = self.keychain.lock().unwrap().get(service).cloned()?;
        Some(serde_json::from_str(&v).unwrap_or(json!(v)))
    }
    fn called(&self, what: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.contains(what)).count()
    }
    fn write_fails(&self) -> bool {
        let mut w = self.bad_writes.lock().unwrap();
        match *w {
            (0, 0) => false,
            (0, n) => {
                w.1 = n - 1;
                true
            }
            (skip, _) => {
                w.0 = skip - 1;
                false
            }
        }
    }
    async fn browser(&self) -> &'static str {
        let next = self.next.lock().unwrap().take();
        match next {
            Some(who) => who,
            None => {
                self.waiting.notify_one();
                std::future::pending().await
            }
        }
    }
}

#[async_trait]
impl Runner for Fake {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        let line = format!("{bin} {}", args.join(" "));
        self.calls.lock().unwrap().push(line.clone());
        match (bin, args[0].as_str()) {
            ("security", "find-generic-password") => {
                match self.keychain.lock().unwrap().get(arg(args, "-s").unwrap()) {
                    Some(v) if args.iter().any(|a| a == "-w") => ok(format!("{v}\n")),
                    Some(_) => ok("    \"acct\"<blob>=\"tester\"\n"),
                    None => Ok(Out::default()),
                }
            }
            ("security", "-i") => {
                let parts: Vec<&str> = stdin.unwrap().split('"').collect();
                assert_eq!(parts[1], "tester", "기존 항목의 계정 이름을 그대로 쓴다");
                if self.write_fails() {
                    return Ok(Out::default());
                }
                let bytes = (0..parts[5].len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&parts[5][i..i + 2], 16).unwrap());
                self.put(parts[3], String::from_utf8(bytes.collect()).unwrap());
                ok("")
            }
            ("security", "delete-generic-password") => {
                let mut kc = self.keychain.lock().unwrap();
                kc.remove(arg(args, "-s").unwrap());
                ok("")
            }
            ("claude", "auth") => {
                let home = Home::new(&self.home);
                let now = read_json(&home.claude_json())["oauthAccount"]["emailAddress"].clone();
                let stuck = self.stuck.lock().unwrap().map(|s| json!(s));
                let signed_in = !*self.signed_out.lock().unwrap();
                ok(json!({"loggedIn": signed_in, "email": stuck.unwrap_or(now)}).to_string())
            }
            ("claude", "-p") => ok(
                "Current session: 12% used\n  Resets 5pm\nCurrent week (all models): 48% used\nCurrent week (Quartz): 7%\n\nWhat's contributing to your usage?\n  91%  Start fresh when you switch tasks\n",
            ),
            ("agy", "login") => match self.item("gemini") {
                Some(t) => ok(format!(
                    "Signed in as {}@g.com (Google OAuth).\n",
                    t.as_str().unwrap().split('-').nth(1).unwrap()
                )),
                None => Ok(Out::default()),
            },
            ("agy", "usage") => ok(json!({
                "response": "Model Group A\tWeekly Limit Remaining\t58%\t2026-03-10T08:15:00Z\nModel Group A\tFive Hour Limit Remaining\t97%\t\n",
            })
            .to_string()),
            ("codex", "app-server") => ok(format!(
                "{}\n",
                json!({"id":2,"result":{"rateLimits":{"primary":{"usedPercent":30.0,"windowDurationMins":300},"secondary":{"usedPercent":10.0,"windowDurationMins":10080}}}})
            )),
            _ => Err(AppError::unavailable(format!("fake: {line}"))),
        }
    }
    async fn run_env(
        &self,
        bin: &str,
        args: &[String],
        env: &[(&str, String)],
        _t: Duration,
    ) -> AppResult<Out> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("sign in: {bin} {}", args.join(" ")));
        let who = self.browser().await;
        match (bin, env) {
            ("claude", [("CLAUDE_CONFIG_DIR", dir)]) => {
                let item = json!({"claudeAiOauth": claude_login(who), "mcpOAuth": {}});
                self.put(
                    &format!("{CLAUDE}-{}", &sha256_hex(dir)[..8]),
                    item.to_string(),
                );
                write(
                    &std::path::Path::new(dir).join(".claude.json"),
                    &json!({"oauthAccount": profile(who)}).to_string(),
                );
            }
            ("codex", [("CODEX_HOME", dir)]) => write(
                &std::path::Path::new(dir).join("auth.json"),
                &codex_auth(who, 1),
            ),
            ("agy", []) => {
                assert!(self.item("gemini").is_none(), "비운 뒤에 로그인한다");
                self.put("gemini", format!("g-{who}-1"));
            }
            other => panic!("{other:?}"),
        }
        ok("")
    }
    fn has(&self, bin: &str) -> bool {
        !self.missing.lock().unwrap().contains(&bin)
    }
    fn has_desktop(&self, provider: &str) -> bool {
        self.desktop.lock().unwrap().contains(&provider)
    }
}

fn codex_auth(who: &str, v: i64) -> String {
    json!({"tokens": {"account_id": format!("acc-{who}")}, "v": v}).to_string()
}

#[derive(Default)]
struct FakeHolder {
    held: Vec<String>,
    log: Mutex<Vec<String>>,
}

#[async_trait]
impl Holder for FakeHolder {
    async fn hold(&self) -> Vec<String> {
        self.log.lock().unwrap().push("hold".into());
        self.held.clone()
    }
    async fn resume(&self, ids: &[String], message: &str) -> Vec<String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("resume {} {message}", ids.join(",")));
        ids.to_vec()
    }
}

fn write(p: &std::path::Path, v: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, v).unwrap();
}

fn read_json(p: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

struct Kit {
    tmp: tempfile::TempDir,
    acc: Accounts,
    fake: Arc<Fake>,
    secrets: Arc<MemoryStore>,
}

impl Kit {
    /// Claude 는 ann 으로 로그인돼 있다.
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path().join("home"));
        let fake = Arc::new(Fake {
            home: home.root.clone(),
            ..Default::default()
        });
        let secrets = Arc::new(MemoryStore::default());
        write(
            &home.claude_json(),
            &json!({"numStartups": 9, "oauthAccount": profile("ann")}).to_string(),
        );
        let item =
            json!({"claudeAiOauth": claude_login("ann"), "mcpOAuth": {"linear": {"t": "메모"}}});
        fake.put(CLAUDE, item.to_string());
        Self {
            acc: Accounts::new(home, fake.clone(), secrets.clone()),
            tmp,
            fake,
            secrets,
        }
    }
    async fn add(&self, provider: &'static str, who: &'static str) -> String {
        *self.fake.next.lock().unwrap() = Some(who);
        self.acc.begin_login(provider).unwrap();
        let kept = self.acc.sign_in(provider).await.unwrap().unwrap();
        self.acc.finish_login(provider, &kept).await.unwrap();
        kept.who.id
    }
    async fn saved(&self, provider: &str, id: &str) -> Option<Value> {
        let k = SecretKey::parse(&format!("agents/{provider}/{id}")).unwrap();
        let v = self.secrets.get(&k).await.unwrap()?;
        serde_json::from_str(v.expose()).ok()
    }
    fn view(&self, provider: &str) -> Value {
        let cache = UsageCache {
            path: self.tmp.path().join("data/agent-usage.json"),
        };
        let all = providers_view(&self.acc, &cache);
        all.into_iter().find(|p| p["id"] == provider).unwrap()
    }
    fn emails(&self, provider: &str) -> Vec<(String, bool)> {
        self.view(provider)["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["name"].as_str().unwrap().into(),
                    a["primary"] == json!(true),
                )
            })
            .collect()
    }
}

#[tokio::test]
async fn a_cli_can_be_used_once_it_is_installed_and_signed_in() {
    let k = Kit::new();
    let see = async || {
        let all = k.acc.clis().await.into_iter();
        all.map(|c| (c.installed, c.signed_in, c.account))
            .collect::<Vec<_>>()
    };
    let who = |s: &str| Some(s.to_string());
    let ann = (true, true, who("ann@x.com"));
    assert_eq!(see().await, [ann.clone(), (true, false, None)]);
    k.fake.put("gemini", "g-bo-1");
    let bo = (true, true, who("bo@g.com"));
    assert_eq!(see().await, [ann, bo.clone()]);
    assert_eq!(k.fake.called("claude auth"), 0, "계정을 알면 묻지 않는다");

    write(&k.acc.home.claude_json(), "{}");
    assert_eq!(
        see().await,
        [(true, true, None), bo.clone()],
        "API 키로 쓴다"
    );
    *k.fake.signed_out.lock().unwrap() = true;
    assert_eq!(see().await, [(true, false, None), bo]);
    *k.fake.missing.lock().unwrap() = vec!["claude", "agy"];
    assert_eq!(see().await, [(false, false, None), (false, false, None)]);
}

#[tokio::test]
async fn a_desktop_app_is_told_apart_from_its_cli() {
    let k = Kit::new();
    let see = async || {
        let all = k.acc.clis().await.into_iter();
        all.map(|c| (c.installed, c.desktop)).collect::<Vec<_>>()
    };
    assert_eq!(see().await, [(true, false), (true, false)]);
    *k.fake.missing.lock().unwrap() = vec!["claude", "agy"];
    *k.fake.desktop.lock().unwrap() = vec!["antigravity"];
    assert_eq!(see().await, [(false, false), (false, true)]);
    *k.fake.desktop.lock().unwrap() = vec!["claude", "antigravity"];
    assert_eq!(see().await, [(false, true), (false, true)]);
}

#[tokio::test]
async fn adding_a_claude_account_leaves_the_login_in_use_alone() {
    let k = Kit::new();
    let before = k.fake.item(CLAUDE).unwrap();
    assert_eq!(k.emails("claude"), [("ann@x.com".into(), true)]);
    let bob = k.add("claude", "bob").await;
    assert_eq!(
        k.emails("claude"),
        [("ann@x.com".into(), true), ("bob@x.com".into(), false)]
    );
    assert_eq!(k.fake.item(CLAUDE).unwrap(), before);
    assert_eq!(
        k.fake.keychain.lock().unwrap().len(),
        1,
        "따로 로그인한 항목은 지운다"
    );
    let saved = k.saved("claude", &bob).await.unwrap();
    assert_eq!(
        saved["login"],
        json!({"claudeAiOauth": claude_login("bob")}).to_string()
    );
    assert_eq!(k.view("claude")["accounts"][1]["org"], "bob Inc");
    // 다른 도구가 남긴 파일은 계정이 아니다
    write(
        &k.acc.home.root.join(".claude-auth/other-switch.json"),
        "{}",
    );
    assert_eq!(k.emails("claude").len(), 2);
    // 앱을 다시 켜도 남아 있다
    let again = Accounts::new(k.acc.home.clone(), k.fake.clone(), k.secrets.clone());
    again.load().await.unwrap();
    let cache = UsageCache {
        path: k.tmp.path().join("none.json"),
    };
    let view = providers_view(&again, &cache);
    assert_eq!(view[0]["accounts"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn switching_keeps_the_refreshed_login_and_the_other_parts_of_the_item() {
    let k = Kit::new();
    let bob = k.add("claude", "bob").await;
    // 쓰는 사이에 CLI 가 토큰을 갱신했다
    let mut item = k.fake.item(CLAUDE).unwrap();
    item["claudeAiOauth"] = claude_login("ann2");
    k.fake.put(CLAUDE, item.to_string());
    let holder = FakeHolder {
        held: vec!["s1".into(), "s2".into()],
        ..Default::default()
    };
    let out = k
        .acc
        .switch("claude", &bob, &holder, "이어 가")
        .await
        .unwrap();
    assert_eq!(out["resumed"], json!(["s1", "s2"]));
    assert_eq!(out["name"], "bob@x.com");
    assert_eq!(
        *holder.log.lock().unwrap(),
        ["hold", "resume s1,s2 이어 가"]
    );
    let now = k.fake.item(CLAUDE).unwrap();
    assert_eq!(now["claudeAiOauth"], claude_login("bob"));
    assert_eq!(now["mcpOAuth"]["linear"]["t"], "메모");
    let cj = read_json(&k.acc.home.claude_json());
    assert_eq!(cj["oauthAccount"], profile("bob"));
    assert_eq!(cj["numStartups"], 9, "다른 키는 그대로");
    // 되돌아가면 갱신된 토큰이 들어간다
    let ann = out["from"].as_str().unwrap().to_string();
    k.acc
        .switch("claude", &ann, &FakeHolder::default(), "m")
        .await
        .unwrap();
    assert_eq!(
        k.fake.item(CLAUDE).unwrap()["claudeAiOauth"],
        claude_login("ann2")
    );
    assert_eq!(
        k.emails("claude"),
        [("ann@x.com".into(), true), ("bob@x.com".into(), false)]
    );
    let calls = k.fake.calls.lock().unwrap().join("\n");
    assert!(!calls.contains("accessToken") && !calls.contains(" -X "));
}

#[tokio::test]
async fn a_switch_the_cli_does_not_confirm_is_undone() {
    let k = Kit::new();
    let bob = k.add("claude", "bob").await;
    let (item, cj) = (
        k.fake.item(CLAUDE).unwrap(),
        read_json(&k.acc.home.claude_json()),
    );
    *k.fake.stuck.lock().unwrap() = Some("ann@x.com");
    let holder = FakeHolder {
        held: vec!["s1".into()],
        ..Default::default()
    };
    let e = k
        .acc
        .switch("claude", &bob, &holder, "m")
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_switch_undone"));
    assert_eq!(k.fake.item(CLAUDE).unwrap(), item);
    assert_eq!(read_json(&k.acc.home.claude_json()), cj);
    assert_eq!(
        holder.log.lock().unwrap().len(),
        2,
        "실패해도 끊은 세션은 이어 간다"
    );
    // 보관하지 않은 계정이면 끊기 전에 거절한다
    let h = FakeHolder::default();
    let e = k.acc.switch("claude", "nope", &h, "m").await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_account_missing"));
    assert!(h.log.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_failed_keychain_write_is_tried_again_and_then_undone() {
    let k = Kit::new();
    let bob = k.add("claude", "bob").await;
    let (item, cj) = (
        k.fake.item(CLAUDE).unwrap(),
        read_json(&k.acc.home.claude_json()),
    );
    let switch = async |fails: usize| {
        *k.fake.bad_writes.lock().unwrap() = (0, fails);
        let h = FakeHolder {
            held: vec!["s1".into()],
            ..Default::default()
        };
        let out = k.acc.switch("claude", &bob, &h, "m").await;
        assert_eq!(*h.log.lock().unwrap(), ["hold", "resume s1 m"]);
        out
    };
    // 바꾸지 못하면 원래 계정으로 돌아가고, 까닭이 남는다
    let e = switch(3).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_switch_failed"));
    assert_eq!(e.vars()["account"], "bob@x.com");
    assert!(
        e.text().contains("security failed without a message"),
        "{e}"
    );
    assert_eq!(k.fake.item(CLAUDE).unwrap(), item);
    assert_eq!(read_json(&k.acc.home.claude_json()), cj);
    // 되돌리기가 한 차례 실패해도 다시 되돌린다
    let e = switch(6).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_switch_failed"));
    assert_eq!(k.fake.item(CLAUDE).unwrap(), item);
    // 끝내 되돌리지 못하면 로그인을 확인하라고 한다
    let e = switch(100).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_switch_signed_out"));
    // 잠깐의 실패는 다시 써서 넘긴다
    switch(2).await.unwrap();
    assert_eq!(
        k.fake.item(CLAUDE).unwrap()["claudeAiOauth"],
        claude_login("bob")
    );
}

#[tokio::test]
async fn only_accounts_not_in_use_are_removed() {
    let k = Kit::new();
    let bob = k.add("claude", "bob").await;
    let ann = k.view("claude")["accounts"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let e = k.acc.remove_account("claude", &ann).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_account_in_use"));
    k.acc.remove_account("claude", &bob).await.unwrap();
    assert_eq!(k.emails("claude"), [("ann@x.com".into(), true)]);
    assert!(k.saved("claude", &bob).await.is_none());
}

#[tokio::test]
async fn a_sign_in_can_be_cancelled_and_runs_one_at_a_time() {
    let k = Kit::new();
    k.acc.begin_login("claude").unwrap();
    let e = k.acc.begin_login("claude").unwrap_err();
    assert_eq!(e.key(), Some("server.error.agent_login_busy"));
    assert!(k.view("claude")["login_since"].is_string());
    let acc = k.acc.clone();
    let waiting = tokio::spawn(async move { acc.sign_in("claude").await });
    k.fake.waiting.notified().await;
    k.acc.cancel_login("claude");
    assert!(waiting.await.unwrap().unwrap().is_none());
    assert!(k.view("claude")["login_since"].is_null());
    assert_eq!(k.emails("claude").len(), 1);
}

#[tokio::test]
async fn the_first_login_is_used_right_away() {
    let k = Kit::new();
    write(&k.acc.home.claude_json(), "{}");
    k.fake.keychain.lock().unwrap().clear();
    // 항목이 없으면 계정 이름은 `$USER` 다
    k.fake.put(CLAUDE, "{}");
    k.add("claude", "bob").await;
    assert_eq!(k.emails("claude"), [("bob@x.com".into(), true)]);
    assert_eq!(
        k.fake.item(CLAUDE).unwrap()["claudeAiOauth"],
        claude_login("bob")
    );
}

#[tokio::test]
async fn agy_signs_in_beside_the_current_login_and_switches() {
    let k = Kit::new();
    k.fake.put("gemini", "g-ann-1");
    assert!(k.acc.refresh_who("antigravity").await.unwrap());
    let bob = k.add("antigravity", "bob").await;
    assert_eq!(
        k.fake.item("gemini").unwrap(),
        "g-ann-1",
        "원래 로그인을 돌려놓는다"
    );
    assert_eq!(
        k.emails("agy"),
        [("ann@g.com".into(), true), ("bob@g.com".into(), false)]
    );
    k.fake.put("gemini", "g-ann-2");
    let h = FakeHolder::default();
    let out = k.acc.switch("antigravity", &bob, &h, "m").await.unwrap();
    assert_eq!(k.fake.item("gemini").unwrap(), "g-bob-1");
    assert_eq!(
        k.emails("agy"),
        [("ann@g.com".into(), false), ("bob@g.com".into(), true)]
    );
    assert!(
        h.log.lock().unwrap().is_empty(),
        "agy 는 세션을 끊지 않는다"
    );
    let ann = out["from"].as_str().unwrap().to_string();
    assert_eq!(k.saved("agy", &ann).await.unwrap()["login"], "g-ann-2");
    assert_eq!(k.fake.called("logout"), 0);
}

#[tokio::test]
async fn an_agy_login_cut_by_a_quit_is_put_back_at_the_next_start() {
    let k = Kit::new();
    k.fake.put("gemini", "g-ann-1");
    k.acc.begin_login("antigravity").unwrap();
    let acc = k.acc.clone();
    let waiting = tokio::spawn(async move { acc.sign_in("antigravity").await });
    k.fake.waiting.notified().await;
    waiting.abort();
    assert!(k.fake.item("gemini").is_none());
    let again = Accounts::new(k.acc.home.clone(), k.fake.clone(), k.secrets.clone());
    k.fake.put("other", "x");
    again.load().await.unwrap();
    assert_eq!(k.fake.item("gemini").unwrap(), "g-ann-1");
}

#[tokio::test]
async fn codex_switches_only_when_its_login_is_a_file() {
    let k = Kit::new();
    let dir = k.acc.home.codex_dir();
    assert_eq!(k.view("codex")["keyring"], true);
    assert!(k.acc.begin_login("codex").is_err());
    write(&dir.join("auth.json"), &codex_auth("ann", 1));
    assert_eq!(k.view("codex")["switchable"], true);
    let bob = k.add("codex", "bob").await;
    write(&dir.join("auth.json"), &codex_auth("ann", 2));
    let out = k
        .acc
        .switch("codex", &bob, &FakeHolder::default(), "m")
        .await
        .unwrap();
    assert_eq!(
        read_json(&dir.join("auth.json"))["tokens"]["account_id"],
        "acc-bob"
    );
    let ann = k
        .saved("codex", out["from"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(ann["login"], codex_auth("ann", 2));
    write(
        &dir.join("config.toml"),
        "model = \"o\"\ncli_auth_credentials_store = \"keyring\" # OS\n",
    );
    assert_eq!(k.view("codex")["switchable"], false);
}

#[tokio::test]
async fn usage_is_read_for_the_account_in_use_and_cached_for_the_others() {
    let k = Kit::new();
    k.fake.put("gemini", "g-ann-1");
    let bob = k.add("claude", "bob").await;
    let usage = UsagePoller::new(
        Arc::new(k.acc.clone()),
        UsageCache {
            path: k.tmp.path().join("data/agent-usage.json"),
        },
    );
    let out = usage
        .refresh(&["claude", "antigravity", "codex", "grok"])
        .await;
    assert_eq!(out["claude"]["account"], "ann@x.com");
    let w = out["claude"]["usage"].as_array().unwrap();
    assert_eq!(w.len(), 3, "아래쪽 통계 줄은 한도가 아니다");
    assert_eq!(w[0]["percent"], 12.0);
    assert_eq!(w[0]["resets"], "5pm");
    assert_eq!(w[1]["percent"], 48.0);
    assert_eq!(
        out["agy"]["usage"][0],
        json!({"label": "Model Group A · Weekly Limit", "percent": 42.0, "resets_at": "2026-03-10T08:15:00Z"})
    );
    assert_eq!(out["codex"]["usage"][1]["label"], "Weekly limit");
    assert!(out["codex"]["usage_at"].is_string());
    assert_eq!(k.fake.called("claude -p"), 1, "지금 쓰는 계정만 부른다");
    k.acc
        .switch("claude", &bob, &FakeHolder::default(), "m")
        .await
        .unwrap();
    let claude = k.view("claude");
    assert_eq!(claude["primary"], "bob@x.com");
    assert!(claude["accounts"][0]["usage_cached_at"].is_string());
    assert!(claude["usage"].is_null(), "새 계정은 아직 조회 전");
    assert!(claude["usage_at"].is_null());
    let agy = k.view("agy");
    assert_eq!(agy["primary"], "ann@g.com");
    assert_eq!(agy["usage"].as_array().unwrap().len(), 2);
    assert_eq!(agy["usage"][1]["percent"], 3.0);
}

#[tokio::test]
async fn a_switch_outside_the_app_is_noticed_and_our_own_is_not() {
    let k = Kit::new();
    let bob = k.add("claude", "bob").await;
    let mut w = ClaudeWatch::default();
    assert!(w.poll(&k.acc).is_none(), "첫 호출은 기준만");
    assert!(w.poll(&k.acc).is_none());
    k.acc
        .switch("claude", &bob, &FakeHolder::default(), "m")
        .await
        .unwrap();
    assert!(w.poll(&k.acc).is_none(), "앱이 바꾼 것");
    write(
        &k.acc.home.claude_json(),
        &json!({"oauthAccount": profile("cho")}).to_string(),
    );
    let (from, to) = w.poll(&k.acc).unwrap();
    assert_eq!(from.as_deref(), Some(bob.as_str()));
    assert_ne!(from, to);
    assert!(w.poll(&k.acc).is_none());
}
