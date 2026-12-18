//! AI 비서 (`assistant.*`): ⌘ · Ctrl 을 눌러 부른 비서에게 앱 전체를 두고 시킨 말을 일반 대화 하나로 받는다.
//!
//! 비서가 연 대화도 일반 대화다. 다른 것은 이름과 persona 를 담은 규칙이 더 붙는 것뿐이고,
//! 지금 보는 화면을 알려 주는 도구와 화면을 여는 도구는 모든 앱 대화가 같이 쓴다.

mod store;
mod tools;

use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_chat::{SessionExtras, create_room, engine};
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;
use tting_os_skills::slots;

const RULES: &str = "app-sessions/assistant-rules";
const DEFAULT_NAME: &str = "Tting";
const DEFAULT_PERSONA: &str = "Friendly, brief and to the point.";

pub(crate) struct Assistant {
    screen: Mutex<Value>,
}

static SERVICES: OnceLock<Mutex<Vec<(usize, Arc<Assistant>)>>> = OnceLock::new();

/// Ctx 하나에 하나. 처음 만들 때 chat 엔진에 비서 대화의 규칙 훅을 단다.
pub(crate) fn service(ctx: &Arc<Ctx>) -> Arc<Assistant> {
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
    text: String,
    workspace: Option<String>,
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
        .send(&id, &a.text, json!({"assistant": true}))
        .await?;
    Ok(json!({"session": id}))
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
    r
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::tools(ctx, reg)
}

#[cfg(test)]
mod tests {
    use tting_os_testkit::TestCtx;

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
