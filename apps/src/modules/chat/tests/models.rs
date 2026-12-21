//! 모델 목록을 가짜 CLI 에서 읽는다.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::testing::read_catalog;
use tting_task_manager_chat::{Accounts, Home, Out, Runner};
use tting_task_manager_model::catalog::Catalog;
use tting_task_manager_secrets::MemoryStore;

const CLAUDE: &str = "{\"type\":\"system\"}\n{\"type\":\"control_response\",\"response\":{\"response\":{\"models\":[{\"value\":\"default\",\"resolvedModel\":\"claude-opus-5-5\"},{\"value\":\"opus\",\"resolvedModel\":\"claude-opus-5-5\"},{\"value\":\"haiku\",\"resolvedModel\":\"claude-haiku-5-5\"}]}}}\n";

#[derive(Default)]
struct Cli {
    out: Mutex<BTreeMap<&'static str, AppResult<String>>>,
    calls: Mutex<Vec<(String, Option<String>)>>,
}

impl Cli {
    fn set(&self, bin: &'static str, out: &str) {
        let out = match out {
            "" => Err(AppError::unavailable("not signed in")),
            o => Ok(o.to_string()),
        };
        self.out.lock().unwrap().insert(bin, out);
    }
}

#[async_trait]
impl Runner for Cli {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        self.calls
            .lock()
            .unwrap()
            .push((format!("{bin} {}", args.join(" ")), stdin.map(Into::into)));
        match self.out.lock().unwrap().get(bin) {
            Some(Ok(s)) => Ok(Out {
                ok: true,
                stdout: s.clone(),
                stderr: String::new(),
            }),
            _ => Err(AppError::unavailable("not signed in")),
        }
    }
    fn has(&self, bin: &str) -> bool {
        self.out.lock().unwrap().contains_key(bin)
    }
}

#[tokio::test]
async fn the_list_follows_what_the_installed_clis_say() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = Arc::new(Cli::default());
    let acc = Accounts::new(
        Home::new(tmp.path().join("home")),
        cli.clone(),
        Arc::new(MemoryStore::default()),
    );
    cli.set("claude", CLAUDE);
    cli.set("agy", "gemini-4-neon-high\tGemini 4 Neon (High)\n");
    let (first, errors) = read_catalog(&acc, &Catalog::default(), None).await;
    assert!(errors.is_empty());
    let ids = |c: &Catalog| {
        [&c.claude, &c.agy].map(|e| e.as_ref().map(|e| e.models.clone()).unwrap_or_default())
    };
    assert_eq!(
        ids(&first),
        [
            vec!["claude-opus-5-5".to_string(), "claude-haiku-5-5".into()],
            vec!["agy:gemini-4-neon-high".into()]
        ]
    );
    let calls = cli.calls.lock().unwrap().clone();
    assert!(calls[0].0.contains("disableAllHooks"));
    assert!(calls[0].1.as_ref().unwrap().contains("initialize"));
    assert_eq!(calls[1].0, "agy models");

    // 로그인이 풀린 쪽은 전에 읽은 것을 두고 까닭을 준다
    cli.set("agy", "");
    let (second, errors) = read_catalog(&acc, &first, None).await;
    assert_eq!(ids(&second), ids(&first));
    assert!(errors["agy"].as_str().unwrap().contains("not signed in"));

    // 하나만 읽으면 다른 쪽은 그대로, 지운 CLI 는 목록에서 빠진다
    cli.out.lock().unwrap().remove("agy");
    let (third, _) = read_catalog(&acc, &second, Some("claude")).await;
    assert_eq!(third.agy, second.agy);
    let (fourth, errors) = read_catalog(&acc, &third, None).await;
    assert_eq!((fourth.agy, errors.len()), (None, 0));
}
