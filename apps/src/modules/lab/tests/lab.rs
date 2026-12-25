//! 프롬프트/스킬 테스트 RPC 통합 시험 — 가짜 모델로 돌리고, 보관함 · 내 디렉토리는 임시 폴더를 쓴다.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_lab::{Models, lab_with};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput, TextCall, TextModel};
use tting_task_manager_server_kit::{Rpc, as_screen};
use tting_task_manager_skillhub::{Homes, Outside, hub_with};
use tting_task_manager_testkit::TestCtx;

/// 시스템 프롬프트의 `SCORE <n>` 을 답에 적고, 채점은 답에 적힌 점수를 그대로 준다. 없으면 70.
#[derive(Default)]
struct Fake {
    asked: Mutex<Vec<(String, String, String)>>,
    judged: Mutex<Vec<String>>,
    down: AtomicBool,
    /// 있으면 이만큼만 답한다
    gate: Option<Semaphore>,
}

fn score_in(text: &str) -> i64 {
    let after = text.split("SCORE ").nth(1).unwrap_or("70");
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap()
}

#[async_trait::async_trait]
impl TextModel for Fake {
    async fn answer(&self, c: TextCall<'_>) -> AppResult<String> {
        if let Some(gate) = &self.gate {
            gate.acquire().await.unwrap().forget();
        }
        let call = (c.model.into(), c.system.into(), c.input.into());
        self.asked.lock().unwrap().push(call);
        if self.down.load(Ordering::Relaxed) {
            return Err(AppError::unavailable("usage limit reached"));
        }
        Ok(format!("답 SCORE {}", score_in(c.system)))
    }
}

#[async_trait::async_trait]
impl JsonModel for Fake {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        self.judged.lock().unwrap().push(c.input.to_string());
        let answer = c.input.split("<answer>").nth(1).unwrap();
        Ok(ModelOutput {
            value: json!({"score": score_in(answer), "reason": "기대한 것이 있다"}),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

struct Rig {
    t: TestCtx,
    rpc: Rpc,
    fake: Arc<Fake>,
}

const CONFIG: &str = "language: ko\nmodels:\n  conversation: claude-opus-5-5\n  run: claude-haiku-5-5\n  judge: claude-sonnet-5-5\n";

impl Rig {
    async fn new() -> Self {
        Self::with(CONFIG, Fake::default()).await
    }

    async fn with(config: &str, fake: Fake) -> Self {
        let t = TestCtx::sqlite(config).await;
        let fake = Arc::new(fake);
        let out = Outside {
            homes: Homes::at(t.home.path().join("agents")),
            model: fake.clone(),
            reveal: Arc::new(|_| Ok(())),
            cli: PathBuf::from("tting-task-manager"),
        };
        hub_with(&t.ctx, out);
        let models = Models {
            answer: fake.clone(),
            judge: fake.clone(),
        };
        lab_with(&t.ctx, models);
        Self {
            rpc: tting_task_manager_lab::rpc(t.ctx.clone()),
            t,
            fake,
        }
    }

    async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        as_screen(self.rpc.call(&format!("lab.{method}"), args)).await
    }

    async fn get(&self, id: &str) -> Value {
        self.call("get", json!({ "id": id })).await.unwrap()
    }

    /// 실행하고 끝날 때까지 기다린다.
    async fn run(&self, id: &str) -> Value {
        self.call("run", json!({ "id": id })).await.unwrap();
        self.until(id, |b| b["running"].is_null()).await
    }

    async fn until(&self, id: &str, ok: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let b = self.get(id).await;
            if ok(&b) {
                return b;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{id} did not get there: {}", self.get(id).await);
    }

    fn asked(&self) -> Vec<(String, String, String)> {
        std::mem::take(&mut self.fake.asked.lock().unwrap())
    }
}

fn candidate(id: &str, text: &str) -> Value {
    json!({"id": id, "name": id, "text": text})
}

fn case(id: &str, input: &str) -> Value {
    json!({"id": id, "title": id, "input": input, "expect": "표가 있다"})
}

fn score_of(b: &Value, candidate: &str, model: &str) -> Value {
    let cells = b["cells"].as_array().unwrap();
    let cell = cells
        .iter()
        .find(|c| c["candidate"] == candidate && c["model"] == model);
    cell.map(|c| c["score"].clone()).unwrap_or(json!("none"))
}

#[tokio::test]
async fn lists_prompts_and_skills_that_instruct_a_model() {
    let r = Rig::new().await;
    let list = r.call("list", json!({})).await.unwrap();
    let items = list["items"].as_array().unwrap();
    let ids: Vec<&str> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
    let prompts = [
        "area:chat",
        "area:task_chat",
        "area:run",
        "role:developer",
        "role:designer",
        "role:planner",
    ];
    assert_eq!(ids[..6], prompts);
    assert!(ids.contains(&"skill:enrich/day-digest"));
    // 도구 설명 · 보내는 글 · 시험에 쓰는 글 자신은 대상이 아니다
    for out in [
        "work-mcp-tools",
        "run-start-message",
        "prompt-test",
        "role-planner",
    ] {
        assert!(!ids.iter().any(|i| i.contains(out)), "{out}");
    }
    for id in prompts {
        let b = r.get(id).await;
        assert_eq!(b["cases"].as_array().unwrap().len(), 3, "{id}");
        assert_eq!(
            (&b["total"], &b["missing"]),
            (&json!(12), &json!(12)),
            "{id}"
        );
        assert_eq!(b["target"], 90);
    }
    assert_eq!(
        r.get("area:chat").await["models"],
        json!(["claude-opus-5-5"])
    );
    assert_eq!(
        r.get("role:planner").await["models"],
        json!(["claude-haiku-5-5"])
    );
    assert_eq!(r.get("skill:enrich/day-digest").await["cases"], json!([]));
    assert!(r.call("get", json!({"id": "role:nobody"})).await.is_err());
}

#[tokio::test]
async fn a_prompt_is_tested_where_it_really_goes_and_judged_blind() {
    let r = Rig::new().await;
    let b = r.run("role:planner").await;
    assert_eq!(
        (&b["missing"], &b["current"]),
        (&json!(0), &json!(70)),
        "{b}"
    );
    assert_eq!(b["best"]["candidate"], "now");
    let asked = r.asked();
    assert_eq!(asked.len(), 12);
    let (model, system, input) = &asked[0];
    assert_eq!(model, "claude-haiku-5-5");
    let run_rules = system.find("assigned to task #sample").unwrap();
    let role = system.find("[Role: planner]").unwrap();
    let limits = system.find("You have no tools").unwrap();
    assert!(run_rules < role && role < limits);
    assert!(!system.contains("{{"), "{system}");
    assert!(input.contains("결제 화면"));
    let judged = r.fake.judged.lock().unwrap().clone();
    assert_eq!(judged.len(), 12);
    assert!(judged[0].contains("출처") && judged[0].contains("답 SCORE 70"));
    assert!(!judged[0].contains("claude-haiku") && !judged[0].contains("[Role: planner]"));

    let at = json!({"id": "role:planner", "candidate": "now", "model": "claude-haiku-5-5", "case": "sample-1", "turn": 3});
    let a = r.call("answer", at).await.unwrap();
    assert_eq!(a["output"], "답 SCORE 70");
    assert_eq!(a["reason"], "기대한 것이 있다");

    // 모두 채점했으면 처음부터 다시 돌린다
    r.run("role:planner").await;
    assert_eq!(r.asked().len(), 12);
}

#[tokio::test]
async fn a_role_gets_its_skill_list_and_task_chat_follows_the_chat_rules() {
    let r = Rig::new().await;
    r.run("role:designer").await;
    let design = r.asked().remove(0).1;
    assert!(design.contains("[Role: designer]") && design.contains("[Skills of this role]"));
    assert!(design.contains("- design-checks: ") && !design.contains("{{"));
    r.run("area:task_chat").await;
    let chat = r.asked().remove(0).1;
    let base = chat
        .find("You are the tting-task-manager work assistant")
        .unwrap();
    assert!(base < chat.find("cockpit").unwrap());
}

#[tokio::test]
async fn only_missing_answers_run_and_the_closest_average_wins() {
    let r = Rig::new().await;
    let id = "role:planner";
    r.run(id).await;
    r.asked();
    let save = |v: Value| {
        let mut v = v;
        v["id"] = json!(id);
        r.call("save", v)
    };
    let b = save(json!({
        "target": 80,
        "models": ["claude-haiku-5-5", "claude-opus-5-5"],
        "candidates": [candidate("high", "SCORE 100"), candidate("near", "SCORE 83")],
    }))
    .await
    .unwrap();
    assert_eq!((&b["total"], &b["missing"]), (&json!(72), &json!(60)));
    let b = r.run(id).await;
    assert_eq!(r.asked().len(), 60);
    assert_eq!(b["best"]["candidate"], "near", "{b}");
    assert_eq!(score_of(&b, "high", "claude-opus-5-5"), 100);

    // 글을 고치면 그 후보의 점수만 빠지고, 되돌리면 돌아온다
    let edited =
        json!({"candidates": [candidate("high", "SCORE 100"), candidate("near", "SCORE 81")]});
    let b = save(edited).await.unwrap();
    assert_eq!(b["missing"], 24);
    assert_eq!(score_of(&b, "near", "claude-opus-5-5"), "none");
    let back =
        json!({"candidates": [candidate("high", "SCORE 100"), candidate("near", "SCORE 83")]});
    assert_eq!(save(back).await.unwrap()["missing"], 0);

    // 문제를 더하면 그 문제만 돌린다. 그때까지는 견주지 않는다
    let mut cases = b["cases"].as_array().unwrap().clone();
    cases.push(case("extra", "하나 더"));
    let b = save(json!({ "cases": cases })).await.unwrap();
    assert_eq!((&b["missing"], &b["best"]), (&json!(24), &Value::Null));
    r.run(id).await;
    assert!(r.asked().iter().all(|(_, _, input)| input == "하나 더"));
}

#[tokio::test]
async fn failures_are_shown_and_stop_the_rest() {
    let r = Rig::new().await;
    r.fake.down.store(true, Ordering::Relaxed);
    let b = r.run("role:developer").await;
    assert_eq!(b["missing"], 12);
    assert!(b["error"].as_str().unwrap().contains("usage limit reached"));
    assert!(b["best"].is_null() && b["cells"][0]["score"].is_null());
    let tried = r.asked().len();
    assert!(tried < 24, "{tried}");

    r.fake.down.store(false, Ordering::Relaxed);
    let b = r.run("role:developer").await;
    assert_eq!((&b["missing"], &b["error"]), (&json!(0), &Value::Null));
}

#[tokio::test]
async fn stopping_keeps_the_answers_already_scored() {
    let gate = Fake {
        gate: Some(Semaphore::new(5)),
        ..Default::default()
    };
    let r = Rig::with(CONFIG, gate).await;
    let id = json!({"id": "role:planner"});
    let b = r.call("run", id.clone()).await.unwrap();
    assert_eq!(b["running"]["total"], 12);
    r.until("role:planner", |b| b["missing"] == 7).await;
    let b = r.call("stop", id.clone()).await.unwrap();
    assert_eq!((&b["running"], &b["missing"]), (&Value::Null, &json!(7)));
    r.fake.gate.as_ref().unwrap().add_permits(100);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(r.get("role:planner").await["missing"], 7);
    r.asked();
    r.run("role:planner").await;
    assert_eq!(r.asked().len(), 7);
}

#[tokio::test]
async fn switching_changes_what_tting_task_manager_uses_and_keeps_the_old_text() {
    let r = Rig::new().await;
    let id = "role:planner";
    let prompt = || {
        let skills = r.t.ctx.skills.get();
        skills
            .section("roles/role-planner", "rules")
            .unwrap()
            .to_string()
    };
    let before = prompt();
    r.run(id).await;
    let next = json!({"id": id, "candidates": [candidate("b", "[Role: planner] SCORE 90")]});
    r.call("save", next).await.unwrap();
    let b = r
        .call("apply", json!({"id": id, "candidate": "b"}))
        .await
        .unwrap();
    assert_eq!(prompt(), "[Role: planner] SCORE 90");
    let list = b["candidates"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list[0]["name"].as_str().unwrap().ends_with("까지 쓰던 것"));
    assert_eq!(
        (&list[0]["current"], &list[1]["current"]),
        (&json!(false), &json!(true))
    );
    let old = list[0]["id"].as_str().unwrap();
    assert_eq!(score_of(&b, old, "claude-haiku-5-5"), 70);
    let back = json!({"id": id, "candidate": old});
    r.call("apply", back).await.unwrap();
    assert_eq!(prompt(), before);
    assert!(
        r.call("apply", json!({"id": id, "candidate": "gone"}))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_skill_in_my_directory_is_tested_and_rewritten_below_its_front_matter() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("weekly/SKILL.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let head = "---\nname: weekly\ndescription: Weekly report.\n---\n";
    std::fs::write(
        &file,
        format!("{head}\n# Weekly\n\n## Steps\nFill {{{{week}}}}.\n"),
    )
    .unwrap();
    let config = format!(
        "{CONFIG}skills:\n  dirs: [{:?}]\n",
        dir.path().display().to_string()
    );
    let r = Rig::with(&config, Fake::default()).await;
    let list = r.call("list", json!({})).await.unwrap();
    let mine = list["items"].as_array().unwrap().iter();
    let mine = mine.filter(|i| i["kind"] == "mine").collect::<Vec<_>>();
    assert_eq!((mine.len(), &mine[0]["name"]), (1, &json!("weekly")));
    let id = mine[0]["id"].as_str().unwrap();
    let text = "# Weekly\n\n## Steps\nSCORE 90 {{week}}";
    let set = json!({"id": id, "cases": [case("c", "지난주를 정리해 줘")], "candidates": [candidate("b", text)]});
    r.call("save", set).await.unwrap();
    let b = r.run(id).await;
    assert_eq!(b["best"]["candidate"], "b");
    assert!(
        r.asked()
            .iter()
            .any(|(_, system, _)| system.starts_with(text))
    );

    let apply = json!({"id": id, "candidate": "b"});
    r.call("apply", apply).await.unwrap();
    let now = std::fs::read_to_string(&file).unwrap();
    assert_eq!(now, format!("{head}\n{text}\n"));
    assert!(std::fs::read_dir(file.parent().unwrap()).unwrap().count() == 1);
}

#[tokio::test]
async fn bad_input_and_callers_off_the_screen_are_refused() {
    let r = Rig::new().await;
    let save = |v: Value| {
        let mut v = v;
        v["id"] = json!("role:planner");
        r.call("save", v)
    };
    for bad in [
        json!({"target": 101}),
        json!({"models": ["claude opus"]}),
        json!({"models": ["a", "a"]}),
        json!({"candidates": [candidate("a", "  ")]}),
        json!({"candidates": [candidate("a", "use {{secret}}")]}),
        json!({"candidates": [candidate("a", "x\n## Steps\ny")]}),
        json!({"cases": [case("a", "")]}),
    ] {
        assert!(save(bad.clone()).await.is_err(), "{bad}");
    }
    save(json!({"cases": []})).await.unwrap();
    assert!(r.call("run", json!({"id": "role:planner"})).await.is_err());
    for (method, args) in [
        ("lab.run", json!({"id": "area:chat"})),
        ("lab.apply", json!({"id": "area:chat", "candidate": "now"})),
    ] {
        assert!(r.rpc.call(method, args).await.is_err(), "{method}");
    }
    assert!(r.asked().is_empty());
}
