//! 알림 목록(heading 종). `notice` 를 `app.sqlite` 에 남기고 설정(종류별 앱 · OS 알림, 방해 금지 시간)으로 거른다.
//! 답해야 하는 일의 알림은 `subject` 를 갖고, 그 일이 풀리면(`EventBus::resolved`) 읽음이 된다.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Weak};

use chrono::{DateTime, Local, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Connection, Row, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, db_err, exec, scalar};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{EventBus, NoticeSink, Rpc};

const KEEP_DAYS: i64 = 30;
const LIST_DEFAULT: i64 = 30;
const LIST_MAX: i64 = 200;
const SCOPE: &str = "notices";

/// tting 에서 받은 알림의 종류. tting 으로 되보내지 않는다.
const TTING_KIND: &str = "tting";

const WORK_PREFIXES: [&str; 6] = [
    "job_",
    "trigger_",
    "handoff_",
    "watch_",
    "market_run_",
    "output_",
];

/// 문구 키 → 알림 종류 (설정 `notifications.<kind>`).
pub fn kind_of(key: &str) -> &'static str {
    let k = key.strip_prefix("server.notice.").unwrap_or(key);
    match k {
        "approval_needed" | "approval_run" | "approval_card" => "approval",
        "run_waiting" => "question",
        "run_draft" | "run_result" => "result",
        _ if k.starts_with("mail_") => "mail",
        _ if k.starts_with("account_") || k.starts_with("agent_account_") => "account",
        _ if k.starts_with("tting_") => TTING_KIND,
        _ if WORK_PREFIXES.iter().any(|p| k.starts_with(p)) => "work",
        _ => "system",
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Notice {
    pub id: String,
    pub kind: String,
    pub key: String,
    pub vars: Value,
    pub level: String,
    pub route: Option<Value>,
    pub subject: Option<String>,
    pub at: DateTime<Utc>,
    pub read: bool,
}

impl Notice {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            kind: r.get("kind")?,
            key: r.get("key")?,
            vars: r.json("vars")?,
            level: r.get("level")?,
            route: r.json_opt("route")?,
            subject: r.get("subject")?,
            at: r.time("created_at")?,
            read: r.time_opt("read_at")?.is_some(),
        })
    }
}

fn insert(c: &Connection, n: &Notice) -> AppResult<usize> {
    exec(
        c,
        "INSERT OR IGNORE INTO notices (id, kind, key, vars, level, route, subject, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            n.id,
            n.kind,
            n.key,
            Json(&n.vars),
            n.level,
            n.route.as_ref().map(Json),
            n.subject,
            Ms(n.at)
        ],
    )?;
    let old = Ms(Utc::now() - chrono::Duration::days(KEEP_DAYS));
    exec(c, "DELETE FROM notices WHERE created_at < ?1", [old])
}

/// 지운 할 일 · Run · 대화의 것이 아닌 알림. 보낼 것의 알림은 `<서비스>:<outputs id>` 로 찾는다.
const ALIVE: &str = "COALESCE(substr(route ->> '$.task', 2), '') NOT IN (SELECT id FROM items WHERE invalid_at IS NOT NULL)
     AND COALESCE(route ->> '$.run', '') NOT IN (SELECT id FROM runs WHERE deleted_at IS NOT NULL)
     AND COALESCE(subject, '') NOT IN (
       SELECT 'run:' || id || s.column1 FROM runs, (VALUES (':waiting'), (':result')) s WHERE deleted_at IS NOT NULL)
     AND COALESCE(substr(subject, length('approval:') + 1, 26), '') NOT IN (SELECT id FROM chat_sessions WHERE deleted_at IS NOT NULL)
     AND COALESCE(substr(subject, instr(subject, ':') + 1), '') NOT IN (
       SELECT o.id FROM outputs o LEFT JOIN items i ON i.id = o.task_id LEFT JOIN runs r ON r.id = o.run_id
        WHERE i.invalid_at IS NOT NULL OR r.deleted_at IS NOT NULL)";

pub async fn list(db: &Store, limit: Option<i64>) -> AppResult<Value> {
    let limit = limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX);
    db.read(move |c| {
        // 두 질의 사이에 읽음 처리가 끼면 줄과 안 읽은 수가 어긋난다
        let c = &c.unchecked_transaction().map_err(db_err)?;
        let items = all(
            c,
            &format!("SELECT id, kind, key, vars, level, route, subject, created_at, read_at FROM notices WHERE {ALIVE} ORDER BY created_at DESC, id DESC LIMIT ?1"),
            [limit],
            Notice::from_row,
        )?;
        let unread: i64 = scalar(
            c,
            &format!("SELECT count(*) FROM notices WHERE read_at IS NULL AND {ALIVE}"),
            [],
        )?;
        Ok(json!({"items": items, "unread": unread}))
    })
    .await
}

/// 읽음으로 돌린 알림의 id. `id` 가 없으면 안 읽은 것 모두.
pub async fn read(db: &Store, id: Option<String>) -> AppResult<Vec<String>> {
    db.write(move |tx| {
        all(
            tx,
            "UPDATE notices SET read_at = ?1 WHERE read_at IS NULL AND (?2 IS NULL OR id = ?2) RETURNING id",
            params![Ms::now(), id],
            |r| r.get(0),
        )
    })
    .await
}

async fn resolve(db: &Store, subject: String) -> AppResult<usize> {
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE notices SET read_at = ?1 WHERE read_at IS NULL AND subject = ?2",
            params![Ms::now(), subject],
        )
    })
    .await
}

/// 풀렸는지 DB 로 아는 일: (subject 모양, 아직 답을 기다리는 줄이 있는가).
const STILL_OPEN: [(&str, &str); 8] = [
    (
        "run:%:waiting",
        "SELECT 1 FROM runs r WHERE notices.subject = 'run:' || r.id || ':waiting' AND r.state = 'waiting' AND r.deleted_at IS NULL",
    ),
    (
        "run:%:result",
        "SELECT 1 FROM runs r WHERE notices.subject = 'run:' || r.id || ':result' AND r.pending_result AND r.deleted_at IS NULL",
    ),
    (
        "task:%:finish",
        "SELECT 1 FROM items i WHERE notices.subject = 'task:' || i.id || ':finish' AND json_extract(i.meta, '$.finish_ask') IS NOT NULL AND i.invalid_at IS NULL",
    ),
    (
        "mail:%",
        "SELECT 1 FROM outputs o WHERE notices.subject = 'mail:' || o.id AND o.state IN ('held', 'failed')",
    ),
    (
        "kakaotalk:%",
        "SELECT 1 FROM outputs o WHERE notices.subject = 'kakaotalk:' || o.id AND o.state IN ('held', 'failed')",
    ),
    (
        "slack:%",
        "SELECT 1 FROM outputs o WHERE notices.subject = 'slack:' || o.id AND o.state IN ('held', 'failed')",
    ),
    (
        "teams:%",
        "SELECT 1 FROM outputs o WHERE notices.subject = 'teams:' || o.id AND o.state IN ('held', 'failed')",
    ),
    (
        "figma:%",
        "SELECT 1 FROM outputs o WHERE notices.subject = 'figma:' || o.id AND o.state IN ('held', 'failed')",
    ),
];

/// 더 기다리지 않는 일의 알림을 읽음으로 돌린다. `restart` 면 서버와 함께 사라진 도구 승인도.
async fn reconcile(db: &Store, restart: bool) -> AppResult<usize> {
    db.write(move |tx| {
        let now = Ms::now();
        let mut n = 0;
        for (like, open) in STILL_OPEN {
            n += exec(
                tx,
                &format!("UPDATE notices SET read_at = ?1 WHERE read_at IS NULL AND subject LIKE ?2 AND NOT EXISTS ({open})"),
                params![now, like],
            )?;
        }
        if restart {
            n += exec(
                tx,
                "UPDATE notices SET read_at = ?1 WHERE read_at IS NULL AND subject LIKE 'approval:%'",
                [now],
            )?;
        }
        Ok(n)
    })
    .await
}

async fn open_subjects(db: &Store) -> AppResult<Vec<String>> {
    db.read(|c| {
        all(
            c,
            "SELECT DISTINCT subject FROM notices WHERE subject IS NOT NULL AND read_at IS NULL",
            [],
            |r| r.get(0),
        )
    })
    .await
}

enum Job {
    Insert(Box<Notice>),
    Resolve(String),
}

struct Sink {
    ctx: Weak<Ctx>,
    tx: mpsc::UnboundedSender<Job>,
    /// 아직 풀리지 않은 일. 같은 일의 알림을 겹쳐 남기지 않고, 모르는 일의 `resolved` 는 흘려보낸다.
    open: Mutex<HashSet<String>>,
}

impl NoticeSink for Sink {
    fn notice(&self, mut data: Value) -> Option<Value> {
        let Some(ctx) = self.ctx.upgrade() else {
            return Some(data);
        };
        let key = data["key"].as_str().unwrap_or_default().to_string();
        let kind = kind_of(&key);
        let cfg = ctx.config().notifications;
        let pref = cfg.of(kind);
        let to_tting = pref.tting && kind != TTING_KIND;
        if !pref.app && !pref.os && !to_tting {
            return None;
        }
        let now = Local::now();
        let id = match data["id"].as_str() {
            Some(id) => id.to_string(),
            None => tting_task_manager_base::ids::new_id(),
        };
        data["id"] = json!(id);
        data["kind"] = json!(kind);
        data["app"] = json!(pref.app);
        let quiet = data["quiet"] == true || cfg.quiet.covers(now.hour() * 60 + now.minute());
        data["os"] = json!(pref.os && !quiet);
        let subject = data["subject"].as_str().map(String::from);
        let fresh = match &subject {
            Some(s) if pref.app => self.open.lock().expect("open lock").insert(s.clone()),
            _ => true,
        };
        data["tting"] = json!(to_tting && fresh);
        let at = data["at"]
            .as_str()
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map_or_else(Utc::now, |t| t.with_timezone(&Utc));
        if pref.app && fresh {
            let _ = self.tx.send(Job::Insert(Box::new(Notice {
                id,
                kind: kind.into(),
                key,
                vars: data["vars"].clone(),
                level: data["level"].as_str().unwrap_or("info").into(),
                route: data.get("route").cloned(),
                subject,
                at,
                read: false,
            })));
        }
        Some(data)
    }

    fn resolved(&self, subject: &str) {
        if self.open.lock().expect("open lock").remove(subject) {
            let _ = self.tx.send(Job::Resolve(subject.to_string()));
        }
    }
}

/// 풀렸는지를 `reconcile` 이 DB 로 아는 일.
fn checked_in_db(subject: &str) -> bool {
    ["run:", "task:", "mail:"]
        .iter()
        .any(|p| subject.starts_with(p))
}

/// 할 일 · Run · 보낼 메일이 바뀌면 풀린 일이 있는지 다시 본다.
fn may_resolve(kind: &str, data: &Value) -> bool {
    kind == "run"
        || (kind == "changed"
            && matches!(data["scope"].as_str(), Some("tasks" | "runs" | "outputs")))
}

async fn write(db: Store, events: EventBus, sink: Arc<Sink>, mut rx: mpsc::UnboundedReceiver<Job>) {
    let mut bus = events.subscribe();
    let mut check = Some(true);
    // DB 에 안 읽은 채 남아 있는 일 (아직 쓰지 않은 알림의 일은 `sink.open` 에만 있다)
    let mut saved: HashSet<String> = HashSet::new();
    loop {
        if let Some(restart) = check.take() {
            let open = async {
                let n = reconcile(&db, restart).await?;
                Ok::<_, tting_task_manager_base::AppError>((n, open_subjects(&db).await?))
            };
            match open.await {
                Ok((n, list)) => {
                    let now: HashSet<String> = list.into_iter().collect();
                    let mut open = sink.open.lock().expect("open lock");
                    for gone in saved.difference(&now) {
                        open.remove(gone);
                    }
                    open.extend(now.iter().cloned());
                    saved = now;
                    if n > 0 {
                        events.changed(SCOPE);
                    }
                }
                Err(e) => tracing::warn!(error = %e, "notices not reconciled"),
            }
        }
        let job = tokio::select! {
            job = rx.recv() => match job {
                Some(j) => j,
                None => return,
            },
            ev = bus.recv() => {
                match ev {
                    Ok(e) if may_resolve(&e.kind, &e.data) && saved.iter().any(|s| checked_in_db(s)) => check = Some(false),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
                continue;
            }
        };
        let done = match job {
            Job::Insert(n) => {
                saved.extend(n.subject.clone());
                db.write(move |tx| insert(tx, &n)).await.map(|_| 1)
            }
            Job::Resolve(s) => {
                saved.remove(&s);
                resolve(&db, s).await
            }
        };
        match done {
            Ok(0) => {}
            Ok(_) => events.changed(SCOPE),
            Err(e) => tracing::warn!(error = %e, "notice not saved"),
        }
    }
}

/// 이벤트 버스에 알림 저장소를 단다. 이 뒤로 나가는 `notice` 는 설정을 거쳐 `id` · `kind` · `app` · `os` · `tting` 을 싣는다.
pub fn install(ctx: &Arc<Ctx>) {
    let Ok(db) = ctx.app_sqlite().cloned() else {
        return;
    };
    let (tx, rx) = mpsc::unbounded_channel();
    let sink = Arc::new(Sink {
        ctx: Arc::downgrade(ctx),
        tx,
        open: Mutex::default(),
    });
    ctx.events.set_notice_sink(sink.clone());
    tokio::spawn(write(db, ctx.events.clone(), sink, rx));
}

#[derive(Deserialize)]
struct ListArgs {
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct ReadArgs {
    /// 없으면 모두 읽음.
    id: Option<String>,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "notices.list", |c, a: ListArgs| async move {
        list(c.app_sqlite()?, a.limit).await
    });
    r.handle(&ctx, "notices.read", |c, a: ReadArgs| async move {
        let mut ids = read(c.app_sqlite()?, a.id.clone()).await?;
        let n = ids.len();
        // 앱 알림을 꺼 남기지 않은 알림도 OS 알림을 누르면 읽은 것이다
        if n == 0 {
            ids.extend(a.id);
        }
        if !ids.is_empty() {
            c.events.changed_with(SCOPE, json!({"read": ids}));
        }
        Ok(json!({"read": n}))
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_message_key() {
        for (key, kind) in [
            ("server.notice.approval_needed", "approval"),
            ("server.notice.approval_run", "approval"),
            ("server.notice.approval_card", "approval"),
            ("server.notice.run_waiting", "question"),
            ("server.notice.run_draft", "result"),
            ("server.notice.run_result", "result"),
            ("server.notice.mail_draft_ready", "mail"),
            ("server.notice.account_needs_reauth", "account"),
            ("server.notice.agent_account_switched", "account"),
            ("server.notice.job_failed", "work"),
            ("server.notice.market_run_done", "work"),
            ("server.notice.tting_message", "tting"),
            ("server.notice.storage_full", "system"),
            ("plugins.notice_security_off", "system"),
        ] {
            assert_eq!(kind_of(key), kind, "{key}");
        }
    }
}
