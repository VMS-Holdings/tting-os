//! 메일 초안 → 화면에서 확인 → 보내기. 로컬 SMTP 서버와 녹화한 Gmail · Graph 응답으로 돈다.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_mail::compose::{Attachment, Outgoing, address};
use tting_task_manager_mail::fake::{FakeSmtp, SmtpMode};
use tting_task_manager_mail::smtp::{LiveSmtp, SendError};
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_outputs::testing::{Job, Route, deliver};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::{SecretKey, SecretString};
use tting_task_manager_server_kit::{Rpc, as_screen};
use tting_task_manager_testkit::TestCtx;

fn config(smtp: &str) -> String {
    format!(
        "people:
  - {{handle: me, name: 진, me: true}}
connections:
  work: {{name: 회사, provider: imap, setup: app_password, username: jin@acme.com}}
  naver: {{name: 개인, provider: naver, setup: app_password, username: jin}}
accounts:
  work_imap: {{source: imap, connection: work, server: '127.0.0.1:1'}}
  work_smtp: {{source: smtp, connection: work, server: '{smtp}', write: true}}
  naver_smtp: {{source: smtp, connection: naver, server: '{smtp}'}}
"
    )
}

type Log = Arc<std::sync::Mutex<Vec<Value>>>;

/// 답장할 메일 하나를 주고 보낸 기록을 남겨 두는 memory 쪽 RPC.
fn memory(c: &Arc<Ctx>) -> (Arc<Rpc>, Log) {
    let log: Log = Arc::default();
    let mut r = Rpc::new();
    r.handle(c, "memory.mail", |_c, _a: Value| async move {
        Ok(json!({
            "id": "m1", "kind": "mail", "title": "견적 요청", "account": "work_imap", "source_id": "q1@partner.com",
            "meta": {"from": {"email": "kim@partner.com", "name": "김철수"}, "message_id": "q1@partner.com", "references": ["q0@partner.com"]}
        }))
    });
    let seen = log.clone();
    r.handle(c, "memory.record_sent", move |_c, a: Value| {
        seen.lock().unwrap().push(a);
        async move { Ok(json!({"ok": true})) }
    });
    let r = Arc::new(r);
    c.set_rpc(&r);
    (r, log)
}

struct Rig {
    t: TestCtx,
    rpc: Rpc,
    smtp: FakeSmtp,
    recorded: Log,
    _memory: Arc<Rpc>,
}

impl Rig {
    async fn new(mode: SmtpMode) -> Self {
        let smtp = FakeSmtp::start(mode).await;
        let t = TestCtx::sqlite(&config(&smtp.address())).await;
        let (memory, recorded) = memory(&t.ctx);
        let key = SecretKey::parse("connections/work/password").unwrap();
        t.ctx
            .secrets
            .set(&key, SecretString::new("pw"))
            .await
            .unwrap();
        let rpc = tting_task_manager_outputs::rpc(t.ctx.clone());
        Self {
            t,
            rpc,
            smtp,
            recorded,
            _memory: memory,
        }
    }

    fn ctx(&self) -> &Arc<Ctx> {
        &self.t.ctx
    }

    async fn call(&self, m: &str, a: Value) -> AppResult<Value> {
        self.rpc.call(m, a).await
    }

    async fn press(&self, row: &Value, more: Value) -> AppResult<Value> {
        let mut a = json!({"id": row["id"], "revision": row["revision"]});
        a.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        as_screen(self.call("outputs.release", a)).await
    }

    /// 보내는 중이 끝날 때까지 기다린 뒤의 줄.
    async fn settled(&self, id: &Value) -> Value {
        for _ in 0..200 {
            let v = self.call("mail.list", json!({})).await.unwrap();
            let row = v["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == *id)
                .cloned()
                .unwrap();
            if row["state"] != "sending" {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("still sending");
    }

    async fn draft(&self) -> Value {
        self.call(
            "mail.save",
            json!({"to": ["Kim <kim@partner.com>"], "cc": ["lee@partner.com"], "bcc": ["boss@acme.com"], "subject": "자료", "body": "보냅니다."}),
        )
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn only_a_person_on_screen_sends() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let row = rig.draft().await;
    assert_eq!(
        (&row["state"], &row["connection"]),
        (&json!("held"), &json!("회사"))
    );
    assert_eq!(row["from"], json!({"email": "jin@acme.com", "name": "진"}));
    let a = json!({"id": row["id"], "revision": row["revision"]});
    let e = rig.call("outputs.release", a).await.unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.screen_only"),
        "에이전트 · 자동화"
    );
    let e = rig
        .press(&row, json!({"_via": {"plugin": "x", "origin": "screen"}}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.screen_only"), "플러그인 화면");
    tting_task_manager_outputs::Outbox::new()
        .tick(rig.ctx())
        .await
        .unwrap();
    assert_eq!(
        rig.settled(&row["id"]).await["state"],
        "held",
        "루프가 보내지 않는다"
    );

    let edited = rig
        .call(
            "mail.save",
            json!({"id": row["id"], "to": ["evil@x.com"], "subject": "자료", "body": "보냅니다."}),
        )
        .await
        .unwrap();
    let e = rig.press(&row, json!({})).await.unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.mail_changed"),
        "본 내용과 다르면 보내지 않는다"
    );
    assert!(rig.smtp.log().is_empty());
    rig.press(&edited, json!({})).await.unwrap();
    assert_eq!(rig.settled(&row["id"]).await["state"], "sent");
}

#[tokio::test]
async fn an_agent_changes_a_draft_but_does_not_send_it() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let skills = ["app-sessions/app-mcp-tools-outputs"];
    let mut reg = tting_task_manager_mcp::ToolRegistry::new("t", &skills);
    tting_task_manager_outputs::tools(rig.ctx().clone(), &mut reg).unwrap();
    let edit = async |a: Value| {
        let out = reg.call("edit_output", a, Default::default()).await;
        out.map(|o| o.result)
    };
    let row = rig.draft().await;
    let id = row["id"].clone();
    let new = edit(json!({"action": "update_mail", "id": id, "subject": "Later"}))
        .await
        .unwrap();
    assert_eq!(new["subject"], "Later");
    for k in ["to", "cc", "bcc", "body", "account"] {
        assert_eq!(new[k], row[k], "{k} was not given, so it stays");
    }
    let key = format!("{}_{}", "ghp", "a1".repeat(18));
    let leak = json!({"action": "update_mail", "id": id, "body": key});
    assert!(edit(leak).await.is_err());

    let own = rig.t.paths().home.join("notes.txt");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "x").unwrap();
    let attach = json!({"action": "attach", "id": id, "path": own});
    assert!(edit(attach).await.is_err(), "the app's own data stays here");

    edit(json!({"action": "cancel", "id": id})).await.unwrap();
    let left = rig.call("mail.list", json!({})).await.unwrap();
    assert_eq!(left["items"], json!([]));
    assert_eq!(rig.smtp.log(), "", "nothing was sent");
}

#[tokio::test]
async fn sends_once_with_files_and_records() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let row = rig.draft().await;
    let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "첨부 내용");
    let row = rig
        .call(
            "mail.attach",
            json!({"id": row["id"], "name": "../보고서.txt", "mime": "text/plain", "data": data}),
        )
        .await
        .unwrap();
    assert_eq!(row["attachments"][0]["name"], "보고서.txt");
    let (a, b) = tokio::join!(rig.press(&row, json!({})), rig.press(&row, json!({})));
    assert_eq!(
        u8::from(a.is_ok()) + u8::from(b.is_ok()),
        1,
        "두 번 눌러도 한 번"
    );
    let sent = rig.settled(&row["id"]).await;
    assert_eq!(sent["state"], "sent");
    assert!(rig.press(&row, json!({"again": true})).await.is_err());
    let log = rig.smtp.log();
    assert_eq!(log.matches("\r\nDATA\r\n").count(), 1);
    for want in [
        "RCPT TO:<kim@partner.com>",
        "RCPT TO:<lee@partner.com>",
        "RCPT TO:<boss@acme.com>",
        "Message-ID: <",
    ] {
        assert!(log.contains(want), "{want}");
    }
    let outbox = rig.t.paths().data_dir().join("outbox");
    for _ in 0..100 {
        if !rig.recorded.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let rec = rig.recorded.lock().unwrap().clone();
    assert_eq!(rec.len(), 1);
    assert_eq!(
        (&rec[0]["account"], &rec[0]["text"]),
        (&json!("work_smtp"), &json!("보냅니다."))
    );
    assert!(
        std::fs::read_dir(outbox).unwrap().next().is_none(),
        "보낸 첨부는 지운다"
    );
}

#[tokio::test]
async fn failures_never_resend_by_themselves() {
    let rig = Rig::new(SmtpMode::Reject("lee@partner.com")).await;
    let row = rig.draft().await;
    rig.press(&row, json!({})).await.unwrap();
    let back = rig.settled(&row["id"]).await;
    assert_eq!(
        (&back["state"], &back["uncertain"]),
        (&json!("held"), &json!(false))
    );
    assert_eq!(back["error"]["key"], "server.error.mail_refused");
    assert!(
        !rig.smtp.log().contains("DATA"),
        "한 사람이라도 거절되면 아무에게도"
    );

    rig.smtp.set(SmtpMode::DropAfterData);
    rig.press(&back, json!({})).await.unwrap();
    let lost = rig.settled(&row["id"]).await;
    assert_eq!(
        (&lost["state"], &lost["uncertain"]),
        (&json!("failed"), &json!(true))
    );
    let e = rig.press(&lost, json!({})).await.unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.mail_not_editable"),
        "그냥 누르면 안 나간다"
    );
    let edit = rig.call(
        "mail.save",
        json!({"id": row["id"], "to": ["a@b.c"], "subject": "x", "body": "y"}),
    );
    assert!(edit.await.is_err());
    rig.smtp.set(SmtpMode::Accept);
    rig.press(&lost, json!({"again": true})).await.unwrap();
    assert_eq!(rig.settled(&row["id"]).await["state"], "sent");
    let log = rig.smtp.log();
    let ids: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("Message-ID:"))
        .collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0], ids[1], "다시 보내도 메시지 ID 가 같다");
}

#[tokio::test]
async fn interrupted_send_is_uncertain_after_restart() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let row = rig.draft().await;
    let id = row["id"].as_str().unwrap().to_string();
    let db = rig.ctx().app_sqlite().unwrap();
    db.write(move |tx| {
        tting_task_manager_db::exec(tx, "UPDATE outputs SET state='sending' WHERE id=?1", [id])
    })
    .await
    .unwrap();
    tting_task_manager_outputs::boot(rig.ctx()).await;
    let lost = rig.settled(&row["id"]).await;
    assert_eq!(
        (&lost["state"], &lost["uncertain"]),
        (&json!("failed"), &json!(true))
    );
    as_screen(rig.call("mail.mark_sent", json!({"id": row["id"]})))
        .await
        .unwrap();
    assert_eq!(rig.settled(&row["id"]).await["state"], "sent");
    assert!(rig.smtp.log().is_empty());
}

#[tokio::test]
async fn replies_keep_the_thread_and_the_connection() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let row = rig
        .call(
            "mail.save",
            json!({"reply_to": "m1", "body": "답장입니다."}),
        )
        .await
        .unwrap();
    assert_eq!(row["subject"], "Re: 견적 요청");
    assert_eq!(row["to"][0]["email"], "kim@partner.com");
    assert_eq!(row["in_reply_to"], "q1@partner.com");
    assert_eq!(
        row["references"],
        json!(["q0@partner.com", "q1@partner.com"])
    );
    let e = rig
        .call(
            "mail.save",
            json!({"reply_to": "m1", "body": "x", "account": "개인"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.mail_reply_account"));
    rig.press(&row, json!({})).await.unwrap();
    assert_eq!(rig.settled(&row["id"]).await["state"], "sent");
    let log = rig.smtp.log();
    assert!(log.contains("In-Reply-To: <q1@partner.com>"));
    assert!(log.contains("References: <q0@partner.com>"));
}

#[tokio::test]
async fn refuses_bad_drafts() {
    let rig = Rig::new(SmtpMode::Accept).await;
    let key = |r: AppResult<Value>| r.unwrap_err().key().unwrap_or_default().to_string();
    let save = |a: Value| rig.call("mail.save", a);
    assert_eq!(
        key(save(json!({"to": ["a@b.c\r\nBcc: x@y.z"]})).await),
        "server.error.mail_address_invalid"
    );
    assert_eq!(
        key(save(json!({"to": ["a@b.c"], "subject": "a\r\nBcc: x@y.z"})).await),
        "server.error.mail_text_invalid"
    );
    assert_eq!(
        key(save(json!({"to": ["a@b.c"], "account": "개인"})).await),
        "server.error.mail_send_off"
    );
    assert_eq!(
        key(save(json!({"to": ["a@b.c"], "account": "없는 이름"})).await),
        "server.error.connection_not_found"
    );
    let empty = save(json!({"body": "x"})).await.unwrap();
    assert_eq!(
        key(rig.press(&empty, json!({})).await),
        "server.error.mail_no_recipient"
    );
    let big = "A".repeat(28 * 1024 * 1024);
    assert_eq!(
        key(rig
            .call(
                "mail.attach",
                json!({"id": empty["id"], "name": "x", "data": big})
            )
            .await),
        "server.error.mail_too_big"
    );
    rig.call("mail.discard", json!({"id": empty["id"]}))
        .await
        .unwrap();
    assert_eq!(
        rig.call("mail.list", json!({})).await.unwrap()["items"],
        json!([])
    );
}

fn outgoing() -> Outgoing {
    Outgoing {
        from: address("jin@acme.com").unwrap(),
        to: vec![address("kim@partner.com").unwrap()],
        cc: vec![],
        bcc: vec![address("boss@acme.com").unwrap()],
        subject: "자료".into(),
        text: "본문".into(),
        message_id: "d1.tting-task-manager@acme.com".into(),
        in_reply_to: None,
        references: vec![],
        date: Utc::now(),
        attachments: vec![Attachment {
            name: "a.txt".into(),
            mime: "text/plain".into(),
            data: b"hi".to_vec(),
        }],
    }
}

async fn run(http: &FakeHttp, route: Route, prior: Value) -> (Result<Value, SendError>, Value) {
    let t = TestCtx::sqlite("").await;
    let db = t.ctx.app_sqlite().unwrap();
    let o = tting_task_manager_outputs::NewOutput {
        target: "mail".into(),
        kind: "mail_send".into(),
        task_id: None,
        run_id: None,
        account: None,
        payload: json!({}),
        idempotency_key: "k".into(),
        held: true,
    };
    let id = tting_task_manager_outputs::enqueue(db, &o).await.unwrap();
    let mail = outgoing();
    let job = Job {
        db,
        id: &id,
        mail: &mail,
        reply_ref: Some("g-1"),
        prior,
    };
    let out = deliver(http, &LiveSmtp, &route, &job).await;
    let kept = tting_task_manager_outputs::get(db, &id)
        .await
        .unwrap()
        .result;
    (out, kept.unwrap_or(Value::Null))
}

fn mcp(v: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "result": v})
}

fn failed(why: &str) -> Value {
    mcp(json!({"isError": true, "content": [{"type": "text", "text": why}]}))
}

fn gmail() -> Route {
    Route::Gmail {
        url: "https://gmail.test/mcp".into(),
        token: "t".into(),
    }
}

fn gmail_http(send: Value, draft: Value) -> FakeHttp {
    FakeHttp::default()
        .route("POST", "\"method\":\"initialize\"", mcp(json!({})))
        .route(
            "POST",
            "notifications/initialized",
            json!({"__status": 202}),
        )
        .route(
            "POST",
            "\"create_draft\"",
            mcp(json!({"structuredContent": {"id": "r-1"}})),
        )
        .route("POST", "\"send_message\"", send)
        .route("POST", "\"get_draft\"", draft)
}

#[tokio::test]
async fn gmail_sends_its_own_draft() {
    let sent = mcp(json!({"structuredContent": {"id": "g-9"}}));
    let http = gmail_http(sent, failed("not found"));
    let (out, kept) = run(&http, gmail(), Value::Null).await;
    assert_eq!(out.unwrap()["id"], "g-9");
    assert_eq!(kept["draft_id"], "r-1");
    let calls = http.calls.lock().unwrap().join("\n");
    assert!(
        calls.contains("\"replyToMessageId\":\"g-1\"")
            && calls.contains("\"bcc\":[\"boss@acme.com\"]")
    );
    assert!(calls.contains("\"content\":\"aGk=\""));

    let http = gmail_http(failed("backend error"), failed("Draft not found"));
    assert!(
        run(&http, gmail(), Value::Null).await.0.is_ok(),
        "초안이 없어졌으면 나간 것이다"
    );
    let alive = mcp(json!({"structuredContent": {"id": "r-1"}}));
    let http = gmail_http(failed("backend error"), alive);
    let (out, _) = run(&http, gmail(), Value::Null).await;
    assert!(matches!(out, Err(SendError::NotSent(_))));
    let http = gmail_http(failed("backend error"), failed("backend error"));
    let (out, kept) = run(&http, gmail(), Value::Null).await;
    assert!(matches!(out, Err(SendError::Unknown(_))));

    let http = gmail_http(json!({}), failed("not found"));
    assert!(run(&http, gmail(), kept).await.0.is_ok());
    let calls = http.calls.lock().unwrap().join("\n");
    assert!(
        !calls.contains("send_message"),
        "이미 나간 초안을 다시 보내지 않는다"
    );
}

#[tokio::test]
async fn graph_checks_sent_items() {
    let route = || Route::Graph { token: "t".into() };
    let none = || json!({"value": []});
    let http = FakeHttp::default().route("GET", "sentitems", none()).route(
        "POST",
        "/me/sendMail",
        json!({"__status": 202}),
    );
    run(&http, route(), Value::Null).await.0.unwrap();
    let calls = http.calls.lock().unwrap().clone();
    let raw = calls
        .last()
        .unwrap()
        .rsplit(' ')
        .next()
        .unwrap()
        .to_string();
    let raw = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, raw).unwrap();
    let raw = String::from_utf8(raw).unwrap();
    assert!(
        raw.starts_with("Bcc: boss@acme.com\r\n")
            && raw.contains("Message-ID: <d1.tting-task-manager@acme.com>")
    );

    let http = FakeHttp::default().route("GET", "sentitems", json!({"value": [{"id": "AAM"}]}));
    assert_eq!(
        run(&http, route(), Value::Null).await.0.unwrap()["id"],
        "AAM"
    );
    assert_eq!(
        http.calls.lock().unwrap().len(),
        1,
        "이미 나간 메일은 보내지 않는다"
    );

    let denied = json!({"__status": 403, "__body": {"error": {"message": "denied"}}});
    let http =
        FakeHttp::default()
            .route("GET", "sentitems", none())
            .route("POST", "/me/sendMail", denied);
    let (out, _) = run(&http, route(), Value::Null).await;
    assert!(matches!(out, Err(SendError::NotSent(_))));
    let http = FakeHttp::default().route("GET", "sentitems", none()).route(
        "POST",
        "/me/sendMail",
        json!({"__status": 504}),
    );
    let (out, _) = run(&http, route(), Value::Null).await;
    assert!(matches!(out, Err(SendError::Unknown(_))));
}
