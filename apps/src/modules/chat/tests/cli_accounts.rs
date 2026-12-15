//! 멀티 계정 전환 시험 — 임시 HOME + 가짜 Runner(메모리 키체인). 실제 키체인·홈은 건드리지 않는다.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_chat::testing::{ClaudeWatch, Holder, providers_view};
use tting_os_chat::{Accounts, Home, Out, Runner, UsageCache, UsagePoller};

#[derive(Default)]
struct Fake {
    keychain: Mutex<BTreeMap<String, String>>,
    calls: Mutex<Vec<String>>,
    /// 이 서비스에 쓰면 실패
    fail_write: Mutex<Option<String>>,
    /// agy 토큰 → 이메일 (login --status)
    agy_emails: BTreeMap<String, String>,
    bins: Vec<&'static str>,
}

fn arg<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

#[async_trait]
impl Runner for Fake {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        _stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        let line = format!("{bin} {}", args.join(" "));
        self.calls.lock().unwrap().push(line.clone());
        let ok = |s: &str| Out {
            ok: true,
            stdout: s.into(),
            stderr: String::new(),
        };
        let fail = Out::default();
        match (bin, args.first().map(String::as_str)) {
            ("security", Some("find-generic-password")) => {
                let svc = arg(args, "-s").unwrap();
                Ok(match self.keychain.lock().unwrap().get(svc) {
                    Some(v) if args.iter().any(|a| a == "-w") => ok(&format!("{v}\n")),
                    Some(_) => ok("keychain: \"login\"\n    \"acct\"<blob>=\"tester\"\n"),
                    None => fail,
                })
            }
            ("security", Some("add-generic-password")) => {
                let svc = arg(args, "-s").unwrap().to_string();
                assert_eq!(
                    arg(args, "-a"),
                    Some("tester"),
                    "기존 계정 이름 유지: {line}"
                );
                if self.fail_write.lock().unwrap().as_deref() == Some(svc.as_str()) {
                    return Ok(fail);
                }
                self.keychain
                    .lock()
                    .unwrap()
                    .insert(svc, arg(args, "-w").unwrap().into());
                Ok(ok(""))
            }
            ("security", Some("delete-generic-password")) => {
                self.keychain
                    .lock()
                    .unwrap()
                    .remove(arg(args, "-s").unwrap());
                Ok(ok(""))
            }
            ("agy", Some("login")) => {
                assert!(args.iter().any(|a| a == "--status"));
                let tok = self.keychain.lock().unwrap().get("gemini").cloned();
                let email = tok.and_then(|t| self.agy_emails.get(&t).cloned());
                Ok(ok(&format!(
                    "Logged in as {}\n",
                    email.unwrap_or_else(|| "nobody".into())
                )))
            }
            ("agy", Some("usage")) => Ok(ok(&json!({
                "status": "SUCCESS",
                "response": "Model Group A\tWeekly Limit Remaining\t58%\t2026-03-10T08:15:00Z\nModel Group A\tFive Hour Limit Remaining\t97%\t\n",
            })
            .to_string())),
            ("claude", Some("-p")) => Ok(ok(
                "Current session: 12% used\n  Resets 5pm\nCurrent week (all models): 48% used\nCurrent week (Quartz): 7%\n\nWhat's contributing to your usage?\n  91%  Start fresh when you switch tasks\n",
            )),
            ("codex", Some("app-server")) => Ok(ok(&format!(
                "{}\n{}\n",
                json!({"id":1,"result":{}}),
                json!({"id":2,"result":{"rateLimits":{"primary":{"usedPercent":30.0,"windowDurationMins":300},"secondary":{"usedPercent":10.0,"windowDurationMins":10080}}}})
            ))),
            _ => Err(AppError::unavailable(format!("fake: {line}"))),
        }
    }
    fn has(&self, bin: &str) -> bool {
        self.bins.contains(&bin)
    }
}

#[derive(Default)]
struct FakeHolder {
    held: Vec<String>,
    log: Mutex<Vec<String>>,
    marker: Mutex<Option<std::path::PathBuf>>,
}

#[async_trait]
impl Holder for FakeHolder {
    async fn hold(&self) -> Vec<String> {
        self.log.lock().unwrap().push("hold".into());
        self.held.clone()
    }
    async fn resume(&self, ids: &[String], message: &str) -> Vec<String> {
        let m = self.marker.lock().unwrap().clone().unwrap();
        assert!(!m.exists(), "이어 가기 전에 표식을 지운다");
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

fn setup(fake: Fake) -> (tempfile::TempDir, Accounts, Arc<Fake>) {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::new(tmp.path().join("home"));
    let fake = Arc::new(fake);
    let acc = Accounts {
        home,
        runner: fake.clone(),
    };
    (tmp, acc, fake)
}

fn claude_fixture(acc: &Accounts, fake: &Fake) {
    let h = &acc.home;
    write(
        &h.claude_json(),
        &json!({"numStartups": 9, "oauthAccount": {"accountUuid": "uuid-a", "emailAddress": "a@x.com"}})
            .to_string(),
    );
    write(
        &h.claude_auth().join("work.json"),
        &json!({"oauthAccount": {"accountUuid": "uuid-a", "emailAddress": "a@x.com"}}).to_string(),
    );
    write(
        &h.claude_auth().join("home.json"),
        &json!({"oauthAccount": {"accountUuid": "uuid-b", "emailAddress": "b@x.com"}}).to_string(),
    );
    let mut kc = fake.keychain.lock().unwrap();
    kc.insert("Claude Code-credentials".into(), "tok-a-refreshed".into());
    kc.insert("Claude Code-credentials@work".into(), "tok-a-old".into());
    kc.insert("Claude Code-credentials@home".into(), "tok-b".into());
}

#[tokio::test]
async fn claude_switch_holds_swaps_and_resumes() {
    let (_t, acc, fake) = setup(Fake::default());
    claude_fixture(&acc, &fake);
    assert_eq!(acc.claude_primary().as_deref(), Some("work"));
    let holder = FakeHolder {
        held: vec!["s1".into(), "s2".into()],
        ..Default::default()
    };
    *holder.marker.lock().unwrap() = Some(acc.home.marker());
    let out = acc
        .switch("claude", "home", &holder, "이어 가")
        .await
        .unwrap();
    assert_eq!(out["resumed"], json!(["s1", "s2"]));
    assert_eq!(out["from"], "work");
    let kc = fake.keychain.lock().unwrap().clone();
    assert_eq!(kc["Claude Code-credentials"], "tok-b");
    assert_eq!(
        kc["Claude Code-credentials@work"], "tok-a-refreshed",
        "갱신된 토큰을 원래 사본에 보존"
    );
    let cj = read_json(&acc.home.claude_json());
    assert_eq!(cj["oauthAccount"]["accountUuid"], "uuid-b");
    assert_eq!(cj["numStartups"], 9, "다른 키는 그대로");
    assert_eq!(acc.claude_primary().as_deref(), Some("home"));
    assert!(!acc.home.marker().exists());
    assert_eq!(
        *holder.log.lock().unwrap(),
        vec!["hold".to_string(), "resume s1,s2 이어 가".to_string()]
    );
}

#[tokio::test]
async fn claude_switch_rolls_back_and_still_resumes() {
    let (_t, acc, fake) = setup(Fake::default());
    claude_fixture(&acc, &fake);
    *fake.fail_write.lock().unwrap() = Some("Claude Code-credentials".into());
    let before = std::fs::read_to_string(acc.home.claude_json()).unwrap();
    let holder = FakeHolder {
        held: vec!["s1".into()],
        ..Default::default()
    };
    *holder.marker.lock().unwrap() = Some(acc.home.marker());
    let err = acc
        .switch("claude", "home", &holder, "m")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("keychain"), "{err}");
    assert_eq!(
        fake.keychain.lock().unwrap()["Claude Code-credentials"],
        "tok-a-refreshed"
    );
    assert_eq!(
        std::fs::read_to_string(acc.home.claude_json()).unwrap(),
        before
    );
    assert_eq!(
        holder.log.lock().unwrap().len(),
        2,
        "실패해도 끊은 세션은 이어 간다"
    );
    assert!(!acc.home.marker().exists());
    // 없는 사본이면 끊기 전에 거절
    let h2 = FakeHolder::default();
    assert!(acc.switch("claude", "nope", &h2, "m").await.is_err());
    assert!(h2.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn claude_add_and_remove_profile() {
    let (_t, acc, fake) = setup(Fake::default());
    claude_fixture(&acc, &fake);
    // 같은 로그인을 두 번 저장하지 않는다
    assert!(acc.add_account("claude", "third").await.is_err());
    // 새 계정으로 로그인한 뒤 저장 (`claude /login` 을 흉내)
    write(
        &acc.home.claude_json(),
        &json!({"oauthAccount": {"accountUuid": "uuid-c", "emailAddress": "c@x.com"}}).to_string(),
    );
    acc.add_account("claude", "third").await.unwrap();
    assert_eq!(acc.claude_primary().as_deref(), Some("third"));
    assert_eq!(
        fake.keychain.lock().unwrap()["Claude Code-credentials@third"],
        "tok-a-refreshed"
    );
    assert_eq!(
        acc.claude_profile("third").unwrap()["accountUuid"],
        "uuid-c"
    );
    assert!(acc.add_account("claude", "../x").await.is_err());
    // 지금 쓰는 계정(third)은 지울 수 없다
    assert!(acc.remove_account("claude", "third").await.is_err());
    acc.remove_account("claude", "home").await.unwrap();
    assert!(
        !fake
            .keychain
            .lock()
            .unwrap()
            .contains_key("Claude Code-credentials@home")
    );
    assert!(acc.claude_profile("home").is_none());
}

fn agy_setup(status_ok: bool) -> (tempfile::TempDir, Accounts, Arc<Fake>) {
    let mut emails = BTreeMap::new();
    emails.insert("g-tok-a2".into(), "a@g.com".into());
    emails.insert(
        "g-tok-b".into(),
        if status_ok { "b@g.com" } else { "wrong@g.com" }.into(),
    );
    let (t, acc, fake) = setup(Fake {
        agy_emails: emails,
        bins: vec!["agy"],
        ..Default::default()
    });
    let a = acc.home.agy_auth();
    write(&a.join("current"), "a\n");
    write(&a.join("profiles/a/account.json"), r#"{"email":"a@g.com"}"#);
    write(&a.join("profiles/b/account.json"), r#"{"email":"B@g.com"}"#);
    {
        let mut kc = fake.keychain.lock().unwrap();
        kc.insert("gemini".into(), "g-tok-a2".into());
        kc.insert("gemini@a".into(), "g-tok-a1".into());
        kc.insert("gemini@b".into(), "g-tok-b".into());
    }
    (t, acc, fake)
}

#[tokio::test]
async fn agy_switch_backs_up_injects_verifies() {
    let (_t, acc, fake) = agy_setup(true);
    let h = FakeHolder::default();
    acc.switch("antigravity", "b", &h, "m").await.unwrap();
    let kc = fake.keychain.lock().unwrap().clone();
    assert_eq!(kc["gemini"], "g-tok-b");
    assert_eq!(kc["gemini@a"], "g-tok-a2", "현재 토큰을 먼저 백업");
    assert_eq!(acc.agy_current().as_deref(), Some("b"));
    assert!(
        h.log.lock().unwrap().is_empty(),
        "agy 는 세션을 끊지 않는다"
    );
    assert!(
        !fake
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.contains("logout")),
        "agy logout 금지"
    );
}

#[tokio::test]
async fn agy_switch_rolls_back_on_email_mismatch() {
    let (_t, acc, fake) = agy_setup(false);
    let err = acc
        .switch("antigravity", "b", &FakeHolder::default(), "m")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("wrong@g.com"), "{err}");
    assert_eq!(fake.keychain.lock().unwrap()["gemini"], "g-tok-a2");
    assert_eq!(acc.agy_current().as_deref(), Some("a"));
    let calls = fake.calls.lock().unwrap();
    assert!(calls.iter().any(|c| c == "agy login --status"));
    assert!(!calls.iter().any(|c| c.contains("logout")));
}

#[tokio::test]
async fn codex_file_mode_only() {
    let (_t, acc, _fake) = setup(Fake::default());
    let h = acc.home.clone();
    write(
        &h.codex_dir().join("auth.json"),
        r#"{"tokens":{"account_id":"acc-1"},"v":1}"#,
    );
    // keyring(기본) → 거절 + 안내
    let err = acc
        .switch("codex", "x", &FakeHolder::default(), "m")
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("cli_auth_credentials_store"),
        "{err}"
    );
    assert!(acc.add_account("codex", "one").await.is_err());
    write(
        &h.codex_dir().join("config.toml"),
        "model = \"o\"\ncli_auth_credentials_store = \"file\" # 파일\n",
    );
    acc.add_account("codex", "one").await.unwrap();
    write(
        &h.codex_auth().join("profiles/two/auth.json"),
        r#"{"tokens":{"account_id":"acc-2"}}"#,
    );
    // 지금 로그인이 갱신됐다고 치고 전환
    write(
        &h.codex_dir().join("auth.json"),
        r#"{"tokens":{"account_id":"acc-1"},"v":2}"#,
    );
    acc.switch("codex", "two", &FakeHolder::default(), "m")
        .await
        .unwrap();
    assert_eq!(
        read_json(&h.codex_dir().join("auth.json"))["tokens"]["account_id"],
        "acc-2"
    );
    assert_eq!(
        read_json(&h.codex_auth().join("profiles/one/auth.json"))["v"],
        2
    );
    assert_eq!(acc.codex_primary().as_deref(), Some("two"));
}

#[tokio::test]
async fn usage_primary_only_and_cached_with_as_of() {
    let (t, acc, fake) = setup(Fake {
        bins: vec!["claude", "agy", "codex"],
        ..Default::default()
    });
    claude_fixture(&acc, &fake);
    let a = acc.home.agy_auth();
    write(&a.join("current"), "a");
    write(&a.join("profiles/a/account.json"), r#"{"email":"a@g.com"}"#);
    let cache = UsageCache {
        path: t.path().join("apps/data/agent-usage.json"),
    };
    let usage = UsagePoller::new(Arc::new(acc.clone()), cache);
    let out = usage
        .refresh(&["claude", "antigravity", "codex", "grok"])
        .await;
    assert_eq!(out["claude"]["account"], "work");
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
    // 조회는 provider 마다 한 번 (Primary 만)
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(calls.iter().filter(|c| c.starts_with("claude ")).count(), 1);
    // 계정을 바꾼 뒤: 비활성(work) 은 캐시 그대로 as_of 와 함께
    let h = FakeHolder::default();
    *h.marker.lock().unwrap() = Some(acc.home.marker());
    acc.switch("claude", "home", &h, "m").await.unwrap();
    let view = providers_view(&acc, usage.cache());
    let claude = view.iter().find(|p| p["id"] == "claude").unwrap();
    assert_eq!(claude["primary"], "home");
    let work = claude["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "work")
        .unwrap();
    assert!(work["usage_cached_at"].is_string());
    assert_eq!(work["primary"], false);
    assert!(claude["usage"].is_null(), "새 Primary 는 아직 조회 전");
    assert!(claude["usage_at"].is_null());
    // 화면이 읽는 모양: 제공자 id 는 `agy`, 한도는 목록, 읽은 시각은 따로
    let agy = view.iter().find(|p| p["id"] == "agy").unwrap();
    assert_eq!(agy["usage"].as_array().unwrap().len(), 2);
    assert_eq!(agy["usage"][1]["percent"], 3.0);
    assert!(agy["usage_at"].is_string());
    assert!(view.iter().all(|p| p["id"] != "antigravity"));
}

#[tokio::test]
async fn external_switch_detected_unless_marker() {
    let (_t, acc, fake) = setup(Fake::default());
    claude_fixture(&acc, &fake);
    let mut w = ClaudeWatch::default();
    assert!(w.poll(&acc).is_none(), "첫 호출은 기준만");
    assert!(w.poll(&acc).is_none());
    let set = |uuid: &str| {
        write(
            &acc.home.claude_json(),
            &json!({"oauthAccount": {"accountUuid": uuid}}).to_string(),
        )
    };
    set("uuid-b");
    assert_eq!(
        w.poll(&acc),
        Some((Some("uuid-a".into()), Some("uuid-b".into())))
    );
    assert!(w.poll(&acc).is_none());
    // 우리 전환 중(표식 있음)은 무시
    write(&acc.home.marker(), "{}");
    set("uuid-a");
    assert!(w.poll(&acc).is_none());
}
