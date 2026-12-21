//! 새 할 일 정리: 어느 길로 만들어도 걸리고, 그 사이 고친 칸을 지키고, 실패하거나 앱이 꺼져도 할 일과 원문이 남는다.
//! 모델은 가짜다. 요인(길 · 글 · 고친 칸 · 모델의 답 · 재시작)의 조합은 pairwise 로 뽑았다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use proptest::prelude::*;
use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::testing::tidy::{
    Answer, Draft, Heads, Job, Reference, Tidier, compose, drain, work,
};
use tting_task_manager_runs::testing::{Recur, schedules};
use tting_task_manager_runs::{TICKET_WAIT, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;
use tting_task_manager_watch::Watcher;

const TITLE: &str = "정리한 제목";
const FOUND: &str = "https://docs.test/guide";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Model {
    Ok,
    Empty,
    Error,
}

struct Fake {
    model: Model,
    jobs: Mutex<Vec<Job>>,
}

impl Fake {
    fn new(model: Model) -> Self {
        Self {
            model,
            jobs: Default::default(),
        }
    }
}

fn refer(r: &str) -> Reference {
    Reference {
        r: r.into(),
        title: "안내 문서".into(),
        why: "같은 설정을 다룬다".into(),
    }
}

#[async_trait]
impl Tidier for Fake {
    async fn tidy(&self, _: &Arc<Ctx>, job: &Job) -> AppResult<Answer> {
        self.jobs.lock().unwrap().push(job.clone());
        let title = TITLE.to_string();
        let draft = match self.model {
            Model::Error => return Err(AppError::unavailable("not signed in")),
            Model::Empty => Draft {
                title,
                ..Default::default()
            },
            Model::Ok => Draft {
                title,
                goal: "견적을 제때 보낸다".into(),
                todo: vec!["견적서를 쓴다".into()],
                references: vec![refer(FOUND), refer("https://made.up/page")],
                ..Default::default()
            },
        };
        Ok(Answer {
            draft,
            seen: format!(r#"{{"url":"{FOUND}"}}"#),
        })
    }
}

/// 끝나지 않는 모델 (정리하는 중에 앱이 꺼지는 때).
struct Stuck;

#[async_trait]
impl Tidier for Stuck {
    async fn tidy(&self, _: &Arc<Ctx>, _: &Job) -> AppResult<Answer> {
        std::future::pending().await
    }
}

struct Rig {
    t: TestCtx,
    rpc: Arc<Rpc>,
}

impl Rig {
    async fn new() -> Self {
        let t =
            TestCtx::sqlite("language: ko\npeople: [{handle: alex, name: Alex, me: true}]").await;
        service_with(&t.ctx, Arc::new(FakeDriver::default()), TICKET_WAIT);
        let mut rpc = tting_task_manager_app::rpc(t.ctx.clone());
        rpc.handle(&t.ctx, "memory.mail", |_c, a: Value| async move {
            // `id` 에 메일 본문을 넣어 보낸다
            Ok(json!({"id": a["id"], "kind": "mail", "title": "견적 부탁", "body": a["id"], "meta": {"from": {}}}))
        });
        let rpc = Arc::new(rpc);
        t.ctx.set_rpc(&rpc);
        Self { t, rpc }
    }

    async fn call(&self, m: &str, a: Value) -> Value {
        let r = self.rpc.call(m, a).await;
        r.unwrap_or_else(|e| panic!("{m}: {e}"))
    }

    async fn item(&self, r: &Value) -> Value {
        self.call("app.item", json!({"ref": r})).await
    }

    async fn drain(&self, model: Model) -> usize {
        drain(&self.t.ctx, &Fake::new(model)).await.unwrap()
    }

    /// 길마다 할 일 하나를 만든다.
    async fn make(&self, route: &str, title: &str, body: Option<&str>) -> Value {
        let draft = json!([{"title": title, "body": body}]);
        let from = match route {
            "capture_app" | "capture_remote" => {
                let via = json!({"remote": route == "capture_remote"});
                let a = json!({"title": title, "body": body, "_via": via});
                return self.call("app.capture", a).await;
            }
            "to_task_memo" => {
                let a = json!({"kind": "note", "title": title, "body": body});
                let memo = self.call("app.capture", a).await;
                assert!(
                    memo["meta"].get("tidy").is_none(),
                    "메모 자체는 정리하지 않는다"
                );
                let a = json!({"from": {"kind": "memo", "ref": memo["ref"]}});
                return self.call("app.to_task", a).await["items"][0].clone();
            }
            "to_task_mail" => json!({"kind": "mail", "id": body.unwrap_or_default()}),
            _ => {
                let a = json!({"title": "회의"});
                let page = tting_task_manager_note::rpc(self.t.ctx.clone())
                    .call("note.create", a)
                    .await
                    .unwrap();
                json!({"kind": "note", "path": page["path"]})
            }
        };
        let made = self
            .call("app.to_task", json!({"from": from, "tasks": draft}))
            .await;
        made["items"][0].clone()
    }
}

const ONE: &str = "거래처에 보낼 견적서를 이번 주 안에 어떻게든 마무리해서 보내기";
const LINKED: &str = "https://github.com/acme/web/issues/7";

/// (길, 글, 고친 칸, 모델, 재시작)
const CASES: [(&str, &str, &str, Model, bool); 20] = [
    ("capture_app", "title_only", "none", Model::Ok, false),
    ("capture_app", "title_and_body", "title", Model::Empty, true),
    (
        "capture_app",
        "multiline_with_link",
        "body",
        Model::Error,
        false,
    ),
    ("capture_remote", "title_only", "title", Model::Empty, false),
    ("capture_remote", "title_and_body", "both", Model::Ok, true),
    (
        "capture_remote",
        "multiline_with_link",
        "none",
        Model::Empty,
        true,
    ),
    ("to_task_memo", "title_only", "body", Model::Ok, true),
    (
        "to_task_memo",
        "title_and_body",
        "none",
        Model::Error,
        false,
    ),
    (
        "to_task_memo",
        "multiline_with_link",
        "title",
        Model::Ok,
        false,
    ),
    ("to_task_mail", "title_only", "both", Model::Error, false),
    ("to_task_mail", "title_and_body", "body", Model::Empty, true),
    (
        "to_task_mail",
        "multiline_with_link",
        "none",
        Model::Ok,
        false,
    ),
    ("to_task_note", "title_only", "none", Model::Ok, false),
    (
        "to_task_note",
        "title_and_body",
        "title",
        Model::Error,
        true,
    ),
    (
        "to_task_note",
        "multiline_with_link",
        "both",
        Model::Empty,
        false,
    ),
    ("capture_app", "title_only", "both", Model::Ok, false),
    ("capture_remote", "title_only", "body", Model::Error, false),
    ("to_task_memo", "title_only", "both", Model::Empty, false),
    ("to_task_mail", "title_only", "title", Model::Ok, false),
    ("to_task_note", "title_only", "body", Model::Ok, false),
];

#[tokio::test]
async fn every_route_is_tidied_and_what_was_edited_meanwhile_stays() {
    let r = Rig::new().await;
    for (route, text, edited, model, restart) in CASES {
        let case = format!("{route} · {text} · {edited} · {model:?} · restart {restart}");
        let long = format!("{ONE}\n{LINKED} 참고");
        let body = match text {
            "title_only" => None,
            "title_and_body" => Some("금액은 지난번과 같게"),
            _ => Some(long.as_str()),
        };
        let made = r.make(route, ONE, body).await;
        assert_eq!(made["title"], ONE, "{case}: 바로 만들어진다");
        assert_eq!(made["meta"]["tidy"]["state"], "waiting", "{case}");

        let mut patch = json!({"ref": made["ref"]});
        for (field, value) in [("title", "내가 고친 제목"), ("body", "내가 고친 본문")]
        {
            if edited == field || edited == "both" {
                patch[field] = json!(value);
            }
        }
        r.call("app.update", patch.clone()).await;
        let before = r.item(&made["ref"]).await["item"].clone();
        if restart {
            let worker = tokio::spawn(work(r.t.ctx.clone(), Arc::new(Stuck)));
            tokio::time::sleep(Duration::from_millis(30)).await;
            worker.abort();
        }
        if model == Model::Error {
            assert_eq!(r.drain(Model::Error).await, 1, "{case}");
            let v = r.item(&made["ref"]).await["item"].clone();
            assert_eq!(
                v["meta"]["tidy"],
                json!({"state": "failed", "error": "not signed in"})
            );
            assert_eq!(
                (&v["title"], &v["body"]),
                (&before["title"], &before["body"]),
                "{case}"
            );
            assert_eq!(
                r.drain(Model::Ok).await,
                0,
                "{case}: 실패한 것은 시켜야 다시 한다"
            );
            let again = r.call("app.tidy", json!({"ref": made["ref"]})).await;
            assert_eq!(again["meta"]["tidy"]["state"], "waiting", "{case}");
        }
        let model = if model == Model::Error {
            Model::Ok
        } else {
            model
        };
        assert_eq!(r.drain(model).await, 1, "{case}");

        let d = r.item(&made["ref"]).await;
        let v = &d["item"];
        assert!(
            v["meta"].get("tidy").is_none(),
            "{case}: 끝나면 표시가 없다"
        );
        if patch.get("title").is_some() {
            assert_eq!(v["title"], "내가 고친 제목", "{case}");
        } else {
            assert_eq!(v["title"], TITLE, "{case}");
        }
        let now = v["body"].as_str().unwrap();
        if patch.get("body").is_some() {
            assert_eq!(now, "내가 고친 본문", "{case}");
        } else {
            let wrote = match body {
                None => ONE.to_string(),
                Some(b) if b.starts_with(ONE) => b.to_string(),
                Some(b) => format!("{ONE}\n\n{b}"),
            };
            assert!(now.ends_with(&wrote), "{case}: {now}");
            let quoted = matches!(route, "to_task_mail" | "to_task_note");
            let head = if quoted {
                "## 원문\n"
            } else {
                "## 내가 쓴 원문\n"
            };
            assert!(now.contains(head), "{case}: {now}");
            assert_eq!(now.contains(FOUND), model == Model::Ok, "{case}");
            assert_eq!(now.contains("## 목표"), model == Model::Ok, "{case}");
            assert!(
                !now.contains("made.up"),
                "{case}: 도구가 주지 않은 주소는 버린다"
            );
        }
        for k in ["status", "due", "project", "priority_level"] {
            assert_eq!(v[k], before[k], "{case}: {k}");
        }
        let kept: Vec<&str> = [("title", "title"), ("body", "body")]
            .iter()
            .filter(|(f, _)| patch.get(*f).is_none())
            .map(|(f, _)| *f)
            .collect();
        let log = d["activity"].as_array().unwrap();
        let logged = log.iter().find(|a| a["detail"]["tidy"] == true);
        match kept.is_empty() {
            true => assert!(logged.is_none(), "{case}: 바꾼 것이 없으면 적지 않는다"),
            false => {
                let a = logged.unwrap_or_else(|| panic!("{case}: no activity"));
                assert_eq!(
                    (&a["actor"], &a["detail"]["fields"]),
                    (&json!("agent"), &json!(kept))
                );
            }
        }
    }
}

#[tokio::test]
async fn tasks_the_user_did_not_type_are_left_alone() {
    let r = Rig::new().await;
    let ctx = &r.t.ctx;
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-tasks"]);
    tting_task_manager_app::tools(ctx.clone(), &mut reg).unwrap();
    let capture = json!({"title": "AI 가 지은 제목", "body": "## 목표\n\n정리된 본문"});
    reg.call("capture", capture, ToolCtx::default())
        .await
        .unwrap();
    let plugin = json!({"plugin": "news", "origin": "process"});
    for via in [json!({"agent": true}), plugin] {
        let a = json!({"title": "밖에서 만든 일", "source": "plugin:news", "_via": via});
        r.call("app.capture", a).await;
    }
    let task = json!([{"title": "AI 가 메일에서 만든 일"}]);
    let from = json!({"kind": "mail", "id": "본문"});
    r.call(
        "app.to_task",
        json!({"from": from, "tasks": task, "_via": {"agent": true}}),
    )
    .await;
    // Task MCP · Watch · 트리거 · 넘겨받기는 모두 이 함수로 만든다
    let db = ctx.app_sqlite().unwrap();
    for source in ["linear", "watch", "trigger", "slack"] {
        let t = tasks::NewTask {
            title: "들어온 일".into(),
            source: Some(source.into()),
            ..Default::default()
        };
        tasks::create(db, t).await.unwrap();
    }
    let s = schedules::SaveArgs {
        id: None,
        title: "점검".into(),
        note: "큐 길이 확인".into(),
        enabled: true,
        role: None,
        model: None,
        recur: Recur::Every { minutes: 30 },
    };
    let due = schedules::save(ctx, s).await.unwrap().created_at + chrono::Duration::minutes(31);
    assert_eq!(schedules::tick(ctx, due).await.unwrap(), 1);

    let all = r.call("app.tasks", json!({})).await["items"].clone();
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 9);
    assert!(all.iter().all(|i| i["meta"].get("tidy").is_none()));
    assert_eq!(r.drain(Model::Ok).await, 0);
    let e = r.rpc.call("app.tidy", json!({"ref": all[0]["ref"]})).await;
    assert!(e.is_err(), "정리할 것이 아닌 할 일은 다시 정리하지 못한다");
}

struct NoModel;

#[async_trait]
impl JsonModel for NoModel {
    async fn run(&self, _: ModelCall<'_>) -> AppResult<ModelOutput> {
        Ok(ModelOutput {
            value: json!({}),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

#[tokio::test]
async fn links_added_as_references_are_never_watched() {
    let r = Rig::new().await;
    let watcher = Watcher::with_model(r.t.ctx.clone(), Arc::new(NoModel));
    let db = r.t.ctx.app_sqlite().unwrap();
    let mine = "http://127.0.0.1:9/mine";

    let plain = r.make("capture_app", ONE, None).await;
    let linked = r
        .make("capture_app", ONE, Some(&format!("{ONE}\n{mine}")))
        .await;
    assert_eq!(r.drain(Model::Ok).await, 2);
    // 사용자가 정리된 본문을 고쳐도 마찬가지다
    for t in [&plain, &linked] {
        let body = r.item(&t["ref"]).await["item"]["body"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(body.contains(FOUND));
        let a = json!({"ref": t["ref"], "body": format!("{body}\n한 줄 더")});
        r.call("app.update", a).await;
    }
    watcher.tick().await.unwrap();
    let id = |t: &Value| t["id"].as_str().unwrap().to_string();
    let none = tting_task_manager_watch::for_task(db, &id(&plain))
        .await
        .unwrap();
    assert!(none.is_none());
    let d = r.item(&linked["ref"]).await;
    assert_eq!(d["item"]["meta"]["links"], json!([mine]));
    let urls = d["watch"]["refs"].as_array().unwrap();
    assert_eq!(urls.len(), 1);
    assert_eq!(urls[0]["url"], mine, "원문에 적은 링크는 지금처럼 감시한다");

    // 사용자가 새로 적은 링크는 감시할 것에 든다
    let body = format!(
        "{} http://127.0.0.1:9/new",
        d["item"]["body"].as_str().unwrap()
    );
    let v = r
        .call("app.update", json!({"ref": linked["ref"], "body": body}))
        .await;
    let links = v["meta"]["links"].as_array().unwrap();
    assert!(links.contains(&json!("http://127.0.0.1:9/new")) && !links.contains(&json!(FOUND)));
}

#[tokio::test]
async fn the_worker_picks_up_new_tasks_and_what_was_left_behind() {
    let r = Rig::new().await;
    let mut seen = r.t.ctx.events.subscribe();
    let left = r.make("capture_app", "꺼지기 전에 적은 일", None).await;
    let fake = Arc::new(Fake::new(Model::Ok));
    let worker = tokio::spawn(work(r.t.ctx.clone(), fake.clone()));
    let mut made = vec![left];
    for i in 0..6 {
        made.push(
            r.make("capture_app", &format!("새로 적은 일 {i}"), None)
                .await,
        );
    }
    for t in &made {
        let done = async {
            while r.item(&t["ref"]).await["item"]["title"] != TITLE {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), done)
            .await
            .unwrap();
    }
    // 만들 때와 정리한 뒤에 화면이 다시 읽는다
    let told = async {
        let mut left = made.len() * 2;
        while left > 0 {
            let e = seen.recv().await.unwrap();
            left -= usize::from(e.kind == "changed" && e.data["scope"] == "tasks");
        }
    };
    tokio::time::timeout(Duration::from_secs(10), told)
        .await
        .unwrap();
    worker.abort();
    let asked = fake.jobs.lock().unwrap().len();
    assert_eq!(asked, made.len(), "할 일마다 한 번만 부른다");
}

#[tokio::test]
async fn the_text_as_typed_and_its_files_reach_the_model() {
    let r = Rig::new().await;
    let typed = "- [ ] **급함** 견적 token=xxxxxxxxxxxx 보내기";
    let a = json!({"title": "급함 견적 보내기", "text": typed, "files": ["F1"]});
    let made = r.call("app.capture", a).await;
    assert!(
        made["meta"]["tidy"].get("text").is_none(),
        "원문 사본은 화면에 보내지 않는다"
    );
    let fake = Fake::new(Model::Empty);
    drain(&r.t.ctx, &fake).await.unwrap();
    let job = fake.jobs.lock().unwrap()[0].clone();
    assert_eq!(job.files, ["F1"]);
    assert!(job.text.starts_with("- [ ] **급함** 견적") && job.text.contains("[REDACTED]"));
    let body = r.item(&made["ref"]).await["item"]["body"].clone();
    assert!(body.as_str().unwrap().ends_with(&job.text));
}

#[tokio::test]
async fn deleting_or_retitling_ends_the_wait() {
    let r = Rig::new().await;
    let gone = r.make("capture_app", "지울 일", None).await;
    r.call("app.delete", json!({"ref": gone["ref"]})).await;
    assert_eq!(r.drain(Model::Ok).await, 0);
    let mine = r.make("capture_app", "정리 못 한 일", None).await;
    r.drain(Model::Error).await;
    let a = json!({"ref": mine["ref"], "title": "내가 새로 지은 제목"});
    let v = r.call("app.update", a).await;
    assert!(
        v["meta"].get("tidy").is_none(),
        "제목을 직접 지었으면 더 묻지 않는다"
    );
}

fn heads() -> Heads {
    Heads {
        goal: "Goal".into(),
        todo: "To do".into(),
        done: "Done when".into(),
        open: "To decide".into(),
        references: "References".into(),
        original: "What I wrote".into(),
    }
}

fn job(text: &str) -> Job {
    Job {
        id: "OWN".into(),
        text: text.into(),
        files: vec![],
    }
}

#[test]
fn only_references_a_tool_returned_are_written() {
    let titles: HashMap<String, String> = [
        ("T1", "비슷한 일"),
        ("T2", "본 적 없는 일"),
        ("OWN", "이 일"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();
    let refs = [
        FOUND,
        "https://docs.test/gui",
        "https://mine.test/a",
        "#T1",
        "#T1",
        "#T2",
        "#T9",
        "#OWN",
        "업무/회의",
        "업무/없는 쪽",
    ];
    let answer = Answer {
        draft: Draft {
            title: "제목".into(),
            goal: "https://made.up/x 를 본다".into(),
            references: refs.iter().map(|r| refer(r)).collect(),
            ..Default::default()
        },
        seen: format!(
            r##"{{"url":"{FOUND}\nnext","ref":"#T1","own":"#OWN","x":"#T22","path":"업무/회의"}}"##
        ),
    };
    let (_, body) = compose(
        &job("https://mine.test/a 보고 정리"),
        &answer,
        &heads(),
        &titles,
    )
    .unwrap();
    assert_eq!(
        body,
        format!(
            "## Goal\n\n를 본다\n\n## References\n\n\
             - [안내 문서]({FOUND}) — 같은 설정을 다룬다\n\
             - [안내 문서](https://mine.test/a) — 같은 설정을 다룬다\n\
             - #T1 비슷한 일 — 같은 설정을 다룬다\n\
             - 안내 문서 (`업무/회의`) — 같은 설정을 다룬다\n\n\
             ## What I wrote\n\nhttps://mine.test/a 보고 정리"
        )
    );
}

#[test]
fn a_short_errand_stays_short() {
    let answer = Answer {
        draft: Draft {
            title: "커피 주문하기".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let made = compose(&job("커피 주문"), &answer, &heads(), &HashMap::new()).unwrap();
    assert_eq!(
        made,
        (
            "커피 주문하기".into(),
            "## What I wrote\n\n커피 주문".into()
        )
    );
    assert!(compose(&job("커피"), &Answer::default(), &heads(), &HashMap::new()).is_err());
}

fn any_draft() -> impl Strategy<Value = Draft> {
    let line = || "[ -~가-힣\n]{0,40}";
    let list = || prop::collection::vec("[ -~가-힣\n]{0,40}", 0..4);
    let url = "https://[a-z]{1,6}\\.test/[a-z]{0,6}";
    let refs = prop::collection::vec(prop_oneof![url, "#[A-Z0-9]{1,6}", "[a-z/]{0,8}"], 0..10);
    ("[!-~가-힣]{1,200}", line(), list(), list(), list(), refs).prop_map(
        |(title, goal, todo, done, open, refs)| Draft {
            title,
            goal,
            todo,
            done,
            open,
            references: refs.iter().map(|r| refer(r)).collect(),
        },
    )
}

proptest! {
    /// 모델이 무엇을 돌려주든 본문은 원문으로 끝나고, 원문 앞에는 원문과 도구에 나온 주소만 있고, 제목은 짧은 한 줄이다.
    #[test]
    fn the_original_always_ends_the_body(text in "[!-~가-힣][ -~가-힣\n]{0,200}", draft in any_draft(), seen in prop::collection::vec("https://[a-z]{1,6}\\.test/[a-z]{0,6}", 0..4)) {
        let answer = Answer { draft, seen: seen.join(" ") };
        let made = compose(&job(&text), &answer, &heads(), &HashMap::new());
        prop_assume!(made.is_ok());
        let (title, body) = made.unwrap();
        prop_assert!(body.ends_with(&text));
        prop_assert!(!title.contains('\n') && title.chars().count() <= 81);
        let written = &body[..body.len() - text.len()];
        let known: Vec<String> = tting_task_manager_app::links::extract(&format!("{text} {}", seen.join(" ")).replace('\\', " "))
            .iter().map(|u| u.trim_end_matches('/').to_string()).collect();
        for u in tting_task_manager_app::links::extract(written) {
            prop_assert!(known.contains(&u.trim_end_matches('/').to_string()), "{u}");
        }
        // 같은 답이면 같은 글이다
        prop_assert_eq!(compose(&job(&text), &answer, &heads(), &HashMap::new()).unwrap(), (title, body));
    }
}
