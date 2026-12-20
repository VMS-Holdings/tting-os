//! `app.find`: ⌘K 가 `app.search` 와 함께 부른다. 받은 메일 · 사람 · Explorer 폴더 · 자동화를 이름으로 찾는다.
//! 목록이 짧아 색인에 넣지 않고 원본에서 맞춘다. `app.search` 는 `tasks:read` 플러그인도 부를 수 있어 거기에 섞지 않는다.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_app::folders::NamedFolder;
use tting_os_base::text::clip;
use tting_os_base::{AppError, AppResult};
use tting_os_config::Person;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{AgentClient, Rpc};

/// 기억 서버가 늦으면 메일 없이 답한다.
const MEMORY_TIMEOUT: Duration = Duration::from_secs(2);
const PER_SECTION: usize = 8;
const PER_SECTION_MAX: usize = 50;
const SNIPPET_CHARS: usize = 120;

#[derive(Deserialize)]
struct FindArgs {
    q: String,
    workspace: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Serialize, PartialEq)]
struct Found {
    #[serde(rename = "ref")]
    key: String,
    title: String,
    snippet: String,
    route: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<&'static str>,
    /// 폴더가 든 자리
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<String>,
    #[serde(skip_serializing_if = "Value::is_null")]
    at: Value,
}

/// 낱말이 모두 들어 있으면 순위(작을수록 앞): 이름이 그 말로 시작 → 이름에 모두 있음 → 다른 칸까지 보아야 모두 있음.
fn rank(q: &str, name: &str, rest: &[&str]) -> Option<u8> {
    let q = q.trim().to_lowercase();
    let name = name.to_lowercase();
    let rest: Vec<String> = rest.iter().map(|s| s.to_lowercase()).collect();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    if name.starts_with(&q) {
        Some(0)
    } else if words.iter().all(|w| name.contains(w)) {
        Some(1)
    } else {
        words
            .iter()
            .all(|w| name.contains(w) || rest.iter().any(|r| r.contains(w)))
            .then_some(2)
    }
}

fn best(mut hits: Vec<(u8, Found)>, limit: usize) -> Vec<Found> {
    hits.sort_by_key(|(r, _)| *r);
    hits.into_iter().take(limit).map(|(_, h)| h).collect()
}

fn mail(m: &Value) -> Option<Found> {
    let id = m["id"].as_str()?;
    let from = &m["meta"]["from"];
    let who = [from["name"].as_str(), from["email"].as_str()];
    Some(Found {
        key: id.to_string(),
        title: m["title"].as_str().unwrap_or_default().to_string(),
        snippet: who.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        route: json!({"screen": "mail", "tab": "received", "key": id}),
        kind: None,
        context: None,
        at: m["created_at"].clone(),
    })
}

/// 제목 · 보낸 사람이 맞는 받은 메일, 새것부터. 기억 서버가 꺼져 있거나 늦으면 빈 목록.
async fn mails(ctx: &Ctx, q: &str, limit: usize) -> Vec<Found> {
    let found = AgentClient::new(&ctx.config().ports.memory_url(), MEMORY_TIMEOUT)
        .call_if_up(
            "memory.mails",
            json!({"q": q, "heads": true, "limit": limit}),
        )
        .await;
    match found {
        Ok(v) => v
            .and_then(|v| v["items"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(mail)
            .collect(),
        Err(e) => {
            tracing::warn!(error = %e, "mails not searched");
            Vec::new()
        }
    }
}

fn people(q: &str, roster: &[Person]) -> Vec<(u8, Found)> {
    let hit = |p: &Person| {
        let name = p.name.as_deref().unwrap_or(&p.handle);
        let ids = [&p.email, &p.github, &p.group];
        let mut rest: Vec<&str> = ids.into_iter().flatten().map(String::as_str).collect();
        rest.push(&p.handle);
        let r = rank(q, name, &rest)?;
        let handle = format!("@{}", p.handle);
        let line = [Some(handle.as_str()), p.group.as_deref()];
        Some((
            r,
            Found {
                key: p.handle.clone(),
                title: name.to_string(),
                snippet: line.into_iter().flatten().collect::<Vec<_>>().join(" · "),
                route: json!({"screen": "people", "key": p.handle}),
                kind: None,
                context: None,
                at: Value::Null,
            },
        ))
    };
    roster.iter().filter_map(hit).collect()
}

fn folders(q: &str, all: &[NamedFolder]) -> Vec<(u8, Found)> {
    let hit = |f: &NamedFolder| {
        let route = match &f.id {
            Some(id) => json!({"screen": "explorer", "key": id}),
            None => json!({"screen": "explorer"}),
        };
        Some((
            rank(q, &f.name, &[])?,
            Found {
                key: f.id.clone().unwrap_or_else(|| f.name.clone()),
                title: f.name.clone(),
                snippet: String::new(),
                route,
                kind: Some(if f.project { "project" } else { "folder" }),
                context: (!f.trail.is_empty()).then(|| f.trail.join(" / ")),
                at: Value::Null,
            },
        ))
    };
    all.iter().filter_map(hit).collect()
}

/// 지켜보기는 할 일 제목과 링크, 예약 Run 과 예약 프롬프트 작업은 제목과 지시로 찾는다.
fn automation(q: &str, kind: &'static str, v: &Value) -> Option<(u8, Found)> {
    let id = v["id"].as_str()?;
    let (title, rest, tab) = match kind {
        "watch" => {
            let urls = v["refs"].as_array().into_iter().flatten();
            let urls: Vec<&str> = urls.filter_map(|r| r["url"].as_str()).collect();
            let title = v["task"]["title"].as_str().or(v["task_id"].as_str());
            (title?, urls, "watch")
        }
        _ => {
            let text = v["note"].as_str().or(v["prompt"].as_str());
            (
                v["title"].as_str()?,
                text.into_iter().collect(),
                "scheduler",
            )
        }
    };
    Some((
        rank(q, title, &rest)?,
        Found {
            key: id.to_string(),
            title: title.to_string(),
            snippet: clip(&rest.join(" · "), SNIPPET_CHARS),
            route: json!({"screen": "trigger", "tab": tab, "ref": id}),
            kind: Some(kind),
            context: None,
            at: Value::Null,
        },
    ))
}

async fn automations(ctx: &Arc<Ctx>, q: &str) -> AppResult<Vec<(u8, Found)>> {
    let watches = tting_os_watch::list(ctx.app_sqlite()?, None).await?;
    let schedules = tting_os_runs::schedules(ctx).await?;
    let schedules: Vec<Value> = schedules.iter().map(|s| s.view()).collect();
    let jobs = tting_os_runs::prompt_jobs(ctx).await?;
    let groups = [
        ("watch", &watches),
        ("schedule", &schedules),
        ("job", &jobs),
    ];
    Ok(groups
        .into_iter()
        .flat_map(|(kind, items)| items.iter().filter_map(move |v| automation(q, kind, v)))
        .collect())
}

async fn find(ctx: &Arc<Ctx>, a: FindArgs) -> AppResult<Value> {
    let q = a.q.trim();
    if q.is_empty() {
        return Err(AppError::invalid("search query is empty"));
    }
    let limit = a.limit.unwrap_or(PER_SECTION).clamp(1, PER_SECTION_MAX);
    let (mails, named, automations) = tokio::join!(
        mails(ctx, q, limit),
        tting_os_app::folders::named(ctx, a.workspace),
        automations(ctx, q),
    );
    Ok(json!({"sections": {
        "folders": best(folders(q, &named?), limit),
        "people": best(people(q, &ctx.config().people), limit),
        "mails": mails,
        "automations": best(automations?, limit),
    }}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "app.find", |c, a: FindArgs| async move {
        find(&c, a).await
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing::post};
    use tting_os_testkit::{TestCtx, serve};

    const CONFIG: &str = "people:
  - {handle: sky, name: 김하늘, me: true, email: sky@acme.io, group: 플랫폼}
  - {handle: mina, name: Mina Park, email: mina@acme.io, group: Design}
workspaces:
  - name: acme
    projects: [{name: billing}, {name: web}]
  - name: home
    projects: [{name: billing-home}]
ports: {memory: 1}
";

    async fn find_in(t: &TestCtx, q: &str, ws: &str) -> Value {
        rpc(t.ctx.clone())
            .call("app.find", json!({"q": q, "workspace": ws}))
            .await
            .unwrap()["sections"]
            .clone()
    }

    async fn app(t: &TestCtx, method: &str, args: Value) -> Value {
        tting_os_app::rpc(t.ctx.clone())
            .call(method, args)
            .await
            .unwrap()
    }

    fn titles(v: &Value) -> Vec<&str> {
        let items = v.as_array().unwrap().iter();
        items.map(|h| h["title"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_name_that_starts_with_the_query_comes_first() {
        assert_eq!(rank("bill", "Billing", &[]), Some(0));
        assert_eq!(rank("ads bill", "billing-ads", &[]), Some(1));
        assert_eq!(rank("mina design", "Mina Park", &["Design"]), Some(2));
        assert_eq!(rank("mina ops", "Mina Park", &["Design"]), None);
        assert_eq!(rank("  ", "Mina", &[]), None);
    }

    #[tokio::test]
    async fn people_are_found_by_name_handle_mail_and_group() {
        let t = TestCtx::sqlite(CONFIG).await;
        for q in ["하늘", "sky", "SKY@acme", "플랫폼"] {
            let v = find_in(&t, q, "acme").await;
            assert_eq!(titles(&v["people"]), ["김하늘"], "{q}");
            assert_eq!(
                v["people"][0]["route"],
                json!({"screen": "people", "key": "sky"})
            );
        }
        assert!(titles(&find_in(&t, "zzz", "acme").await["people"]).is_empty());
    }

    #[tokio::test]
    async fn folders_and_projects_of_this_workspace_only() {
        let t = TestCtx::sqlite(CONFIG).await;
        // 폴더 화면을 아직 열지 않아 폴더가 없는 프로젝트는 맨 위로 간다
        let v = find_in(&t, "billing", "acme").await;
        assert_eq!(titles(&v["folders"]), ["billing"]);
        assert_eq!(v["folders"][0]["route"], json!({"screen": "explorer"}));

        let tree = app(&t, "folders.tree", json!({"workspace": "acme"})).await;
        let rows = tree["folders"].as_array().unwrap();
        let billing = rows.iter().find(|f| f["name"] == "billing").unwrap()["id"].clone();
        let made = app(
            &t,
            "folders.create",
            json!({"workspace": "acme", "parent_id": billing, "kind": "epic", "name": "Billing 2027"}),
        )
        .await;
        let v = find_in(&t, "billing", "acme").await;
        let hits = v["folders"].as_array().unwrap();
        assert_eq!(hits.len(), 2);
        let project = hits.iter().find(|h| h["kind"] == "project").unwrap();
        assert_eq!(
            project["route"],
            json!({"screen": "explorer", "key": billing})
        );
        let epic = hits.iter().find(|h| h["kind"] == "folder").unwrap();
        assert_eq!(epic["context"], "billing");
        assert_eq!(epic["ref"], made["id"]);

        // 위 폴더를 보관하면 그 아래도 나오지 않는다
        app(
            &t,
            "folders.archive",
            json!({"id": made["id"], "archived": true}),
        )
        .await;
        let v = find_in(&t, "2027", "acme").await;
        assert!(titles(&v["folders"]).is_empty());
        let v = find_in(&t, "billing", "home").await;
        assert_eq!(titles(&v["folders"]), ["billing-home"]);
    }

    #[tokio::test]
    async fn automations_open_their_row() {
        let t = TestCtx::sqlite(CONFIG).await;
        let task = app(
            &t,
            "app.capture",
            json!({"title": "정산 API 배포", "workspace": "acme"}),
        )
        .await;
        let w = tting_os_watch::rpc(t.ctx.clone())
            .call(
                "watch.add",
                json!({"ref": task["ref"], "url": "https://github.com/acme/billing/pull/9"}),
            )
            .await
            .unwrap();
        let recur = json!({"kind": "weekly", "weekdays": [0], "at_minute": 60});
        let runs = tting_os_runs::rpc(t.ctx.clone());
        let s = runs
            .call(
                "schedules.save",
                json!({"title": "주간 정산 점검", "note": "청구서를 맞춘다", "enabled": false, "recur": recur}),
            )
            .await
            .unwrap();
        let v = find_in(&t, "정산", "acme").await;
        let found = v["automations"].as_array().unwrap();
        let of = |kind: &str| found.iter().find(|h| h["kind"] == kind).unwrap();
        assert_eq!(
            of("watch")["route"],
            json!({"screen": "trigger", "tab": "watch", "ref": w["id"]})
        );
        assert_eq!(
            of("schedule")["route"],
            json!({"screen": "trigger", "tab": "scheduler", "ref": s["id"]})
        );
        let v = find_in(&t, "billing/pull", "acme").await;
        assert_eq!(titles(&v["automations"]), ["정산 API 배포"]);
        let v = find_in(&t, "청구서", "acme").await;
        assert_eq!(titles(&v["automations"]), ["주간 정산 점검"]);
    }

    #[tokio::test]
    async fn mails_come_from_the_memory_server_and_may_be_missing() {
        let memory = Router::new().route(
            "/agent/call",
            post(|Json(b): Json<Value>| async move {
                assert_eq!(b["method"], "memory.mails");
                assert_eq!(b["args"], json!({"q": "견적", "heads": true, "limit": 8}));
                Json(json!({"ok": true, "value": {"items": [{
                    "id": "m1", "title": "견적서 보냅니다", "created_at": "2026-12-15T01:00:00Z",
                    "meta": {"from": {"name": "Mina Park", "email": "mina@acme.io"}},
                }]}}))
            }),
        );
        let url = serve(memory).await;
        let port = url.rsplit(':').next().unwrap();
        let t = TestCtx::sqlite(&CONFIG.replace("memory: 1", &format!("memory: {port}"))).await;
        let v = find_in(&t, "견적", "acme").await;
        assert_eq!(v["mails"][0]["snippet"], "Mina Park · mina@acme.io");
        assert_eq!(
            v["mails"][0]["route"],
            json!({"screen": "mail", "tab": "received", "key": "m1"})
        );

        let off = TestCtx::sqlite(CONFIG).await;
        let v = find_in(&off, "mina", "acme").await;
        assert!(titles(&v["mails"]).is_empty());
        assert_eq!(titles(&v["people"]), ["Mina Park"]);
    }
}
