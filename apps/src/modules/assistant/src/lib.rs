//! AI 비서 (`assistant.*`): Ctrl 을 눌러 부른 비서에게 앱 전체를 두고 시킨 말을 일반 대화 하나로 받는다.
//!
//! 비서가 연 대화도 일반 대화다. 다른 것은 이름과 persona 를 담은 규칙이 더 붙는 것뿐이고,
//! 지금 보는 화면을 알려 주는 도구와 화면을 여는 도구는 모든 앱 대화가 같이 쓴다.
//! 캐릭터는 persona 와 거기 넣은 이미지 · 동영상으로 만든다.

mod character;
mod library;
mod schema;
mod store;
mod tools;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::{SessionExtras, create_room, engine};
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_model::{JsonModel, SeeingModel};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc, require_screen};
use tting_task_manager_skills::slots;

const RULES: &str = "app-sessions/assistant-rules";
const DEFAULT_NAME: &str = "Tting";
const DEFAULT_PERSONA: &str = "Friendly, brief and to the point.";
const SCOPE: &str = "assistant";

pub(crate) struct Assistant {
    screen: Mutex<Value>,
    dir: PathBuf,
    /// 캐릭터를 그리는 모델. 시험은 가짜를 끼운다
    painter: Arc<dyn JsonModel>,
    /// 파일 목록을 고치는 일은 하나씩 한다
    library: tokio::sync::Mutex<()>,
    making: AtomicBool,
    /// 마지막 캐릭터 만들기가 실패한 까닭
    failed: Mutex<Option<String>>,
}

static SERVICES: OnceLock<Mutex<Vec<(usize, Arc<Assistant>)>>> = OnceLock::new();

/// Ctx 하나에 하나. 처음 만들 때 chat 엔진에 비서 대화의 규칙 훅을 단다.
pub(crate) fn service(ctx: &Arc<Ctx>) -> Arc<Assistant> {
    let dir = ctx.paths.assistant_dir();
    service_with(ctx, Arc::new(SeeingModel { dir }))
}

/// 캐릭터를 그리는 모델을 정한다(시험은 가짜 모델). `rpc` 보다 먼저 부른다.
pub fn with_painter(ctx: &Arc<Ctx>, painter: Arc<dyn JsonModel>) {
    service_with(ctx, painter);
}

fn service_with(ctx: &Arc<Ctx>, painter: Arc<dyn JsonModel>) -> Arc<Assistant> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = SERVICES
        .get_or_init(Default::default)
        .lock()
        .expect("services lock");
    if let Some((_, s)) = all.iter().find(|(k, _)| *k == key) {
        return s.clone();
    }
    let c = ctx.clone();
    engine(ctx).add_hook(Arc::new(move |sess| {
        let c = c.clone();
        Box::pin(async move {
            if sess.kind != "app" || !store::has(c.app_sqlite()?, &sess.id).await? {
                return Ok(None);
            }
            Ok(Some(SessionExtras {
                rules: Some(rules(&c, &engine(&c).app_rules(&sess)?)?),
                ..Default::default()
            }))
        })
    }));
    let s = Arc::new(Assistant {
        screen: Mutex::new(Value::Null),
        dir: ctx.paths.assistant_dir(),
        painter,
        library: tokio::sync::Mutex::new(()),
        making: AtomicBool::new(false),
        failed: Mutex::new(None),
    });
    all.push((key, s.clone()));
    s
}

fn rules(ctx: &Ctx, app_rules: &str) -> AppResult<String> {
    let a = ctx.config().assistant;
    let filled = |v: Option<String>, d: &str| {
        v.map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| d.to_string())
    };
    let ours = ctx.skills.get().render(
        RULES,
        "rules",
        &slots! {"name" => filled(a.name, DEFAULT_NAME), "persona" => filled(a.persona, DEFAULT_PERSONA)},
    )?;
    Ok(format!("{app_rules}\n\n{ours}"))
}

#[derive(Deserialize)]
struct SendArgs {
    session: Option<String>,
    #[serde(default)]
    text: String,
    workspace: Option<String>,
    /// 함께 보내는 첨부 (`files.put` 이 돌려준 id)
    #[serde(default)]
    files: Vec<String>,
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize)]
struct ScreenArgs {
    screen: Value,
}

async fn send(ctx: &Arc<Ctx>, a: SendArgs) -> AppResult<Value> {
    let db = ctx.app_sqlite()?;
    let id = match a.session.filter(|s| !s.is_empty()) {
        Some(id) if store::has(db, &id).await? => id,
        Some(id) => {
            return Err(AppError::invalid(format!(
                "not an assistant conversation: {id}"
            )));
        }
        None => {
            let s = create_room(ctx, None, None, None, a.workspace.as_deref()).await?;
            store::insert(db, &s.id).await?;
            s.id
        }
    };
    engine(ctx)
        .send_with(&id, &a.text, json!({"assistant": true}), &a.files)
        .await?;
    Ok(json!({"session": id}))
}

async fn get(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let svc = service(ctx);
    // 파일보다 먼저 읽는다: 다 만들었다고 답할 때는 만든 캐릭터가 함께 있다
    let making = svc.making.load(Ordering::SeqCst);
    let error = svc.failed.lock().expect("failed lock").clone();
    let m = library::load(&svc.dir).await?;
    Ok(json!({
        "sources": m.sources,
        "character": m.character,
        "making": making,
        "error": error,
    }))
}

/// 캐릭터를 만들기 시작한다. 끝나면 `changed` 로 알린다 (모델이 그리는 데 몇 분이 걸릴 수 있다).
fn make_character(ctx: &Arc<Ctx>) -> AppResult<Value> {
    require_screen()?;
    let svc = service(ctx);
    if svc.making.swap(true, Ordering::SeqCst) {
        return Err(AppError::conflict("the character is already being made"));
    }
    *svc.failed.lock().expect("failed lock") = None;
    ctx.events.changed(SCOPE);
    let c = ctx.clone();
    tokio::spawn(async move {
        let done = character::make(&c, svc.painter.as_ref(), &svc.dir).await;
        if let Err(e) = &done {
            tracing::warn!(error = %e, "assistant character was not made");
        }
        *svc.failed.lock().expect("failed lock") = done.err().map(|e| e.to_string());
        svc.making.store(false, Ordering::SeqCst);
        c.events.changed(SCOPE);
    });
    Ok(json!({"ok": true}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    service(&ctx);
    let mut r = Rpc::new();
    r.handle(&ctx, "assistant.send", |c, a: SendArgs| async move {
        send(&c, a).await
    });
    r.handle(&ctx, "assistant.screen", |c, a: ScreenArgs| async move {
        *service(&c).screen.lock().expect("screen lock") = a.screen;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "assistant.get", |c, _: NoArgs| async move {
        get(&c).await
    });
    r.handle(
        &ctx,
        "assistant.source_put",
        |c, a: library::PutArgs| async move {
            let svc = service(&c);
            let _g = svc.library.lock().await;
            let s = library::put(&svc.dir, a).await?;
            c.events.changed(SCOPE);
            Ok(json!(s))
        },
    );
    r.handle(&ctx, "assistant.source_delete", |c, a: IdArgs| async move {
        let svc = service(&c);
        let _g = svc.library.lock().await;
        library::delete(&svc.dir, &a.id).await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(
        &ctx,
        "assistant.media_read",
        |c, a: library::ReadArgs| async move {
            Ok(json!(library::read(&service(&c).dir, a).await?))
        },
    );
    r.handle(
        &ctx,
        "assistant.make_character",
        |c, _: NoArgs| async move { make_character(&c) },
    );
    r
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::tools(ctx, reg)
}

#[cfg(test)]
mod tests {
    use tting_task_manager_testkit::TestCtx;

    use super::*;

    #[test]
    fn rules_carry_the_name_and_persona_after_the_app_rules() {
        let t = TestCtx::new("assistant:\n  name: 띵이\n  persona: 짧은 존댓말로 말한다.\n");
        let got = rules(&t.ctx, "APP RULES").unwrap();
        assert!(got.starts_with("APP RULES\n\n"));
        assert!(got.contains("Your name is 띵이."));
        assert!(got.contains("짧은 존댓말로 말한다."));
    }

    #[test]
    fn an_empty_name_and_persona_fall_back_to_defaults() {
        let t = TestCtx::new("assistant:\n  name: '  '\n");
        let got = rules(&t.ctx, "").unwrap();
        assert!(got.contains(&format!("Your name is {DEFAULT_NAME}.")));
        assert!(got.contains(DEFAULT_PERSONA));
    }

    #[tokio::test]
    async fn a_marked_conversation_is_recognised() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        assert!(!store::has(db, "S1").await.unwrap());
        store::insert(db, "S1").await.unwrap();
        store::insert(db, "S1").await.unwrap();
        assert!(store::has(db, "S1").await.unwrap());
    }
}
