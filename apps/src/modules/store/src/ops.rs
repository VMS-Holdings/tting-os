//! 수집 운영 표: subscriptions · sync_state · collect_runs · watched_threads · link_refs · enrich_runs.

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::{Json, Ms, Store, all, db_err, exec};

use crate::items::at;

#[derive(Debug, Clone, Serialize)]
pub struct Subscription {
    pub id: String,
    pub source: String,
    pub account: String,
    pub kind: String,
    pub scope_id: String,
    pub person_id: Option<String>,
    pub enabled: bool,
    pub seeded_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

/// 구독 id 규칙: `<account>:<kind>:<scope>`.
fn sub_id(account: &str, kind: &str, scope: &str) -> String {
    format!("{account}:{kind}:{scope}")
}

pub async fn ensure_subscription(
    store: &Store,
    account: &str,
    source: &str,
    kind: &str,
    scope_id: &str,
    person_id: Option<&str>,
) -> AppResult<Subscription> {
    let id = sub_id(account, kind, scope_id);
    let (account, source, kind, scope_id) = (
        account.to_string(),
        source.to_string(),
        kind.to_string(),
        scope_id.to_string(),
    );
    let person_id = person_id.map(str::to_string);
    store
        .write(move |tx| {
            tx.query_row(
                "INSERT INTO subscriptions (id, source, account, kind, scope_id, person_id) VALUES (?1,?2,?3,?4,?5,?6)
                 ON CONFLICT (id) DO UPDATE SET person_id = COALESCE(excluded.person_id, subscriptions.person_id)
                 RETURNING id, source, account, kind, scope_id, person_id, enabled, seeded_at, note",
                params![id, source, account, kind, scope_id, person_id],
                |r| {
                    Ok(Subscription {
                        id: r.get(0)?,
                        source: r.get(1)?,
                        account: r.get(2)?,
                        kind: r.get(3)?,
                        scope_id: r.get(4)?,
                        person_id: r.get(5)?,
                        enabled: r.get(6)?,
                        seeded_at: at(r, 7)?,
                        note: r.get(8)?,
                    })
                },
            )
            .map_err(db_err)
        })
        .await
}

/// 그 계정 · 소스의 구독 중 `keep` 에 없는 scope 를 끈다 (설정에서 빠진 저장소).
pub async fn disable_subscriptions_except(
    store: &Store,
    account: &str,
    source: &str,
    keep: &[String],
) -> AppResult<u64> {
    let (account, source, keep) = (account.to_string(), source.to_string(), Json(keep.to_vec()));
    store
        .write(move |tx| {
            let n = tx
                .execute(
                    "UPDATE subscriptions SET enabled = (scope_id IN (SELECT value FROM json_each(?3)))
                     WHERE account = ?1 AND source = ?2 AND enabled <> (scope_id IN (SELECT value FROM json_each(?3)))",
                    params![account, source, keep],
                )
                .map_err(db_err)?;
            Ok(n as u64)
        })
        .await
}

pub async fn mark_seeded(store: &Store, id: &str) -> AppResult<()> {
    let id = id.to_string();
    store
        .write(move |tx| {
            tx.execute(
                "UPDATE subscriptions SET seeded_at = ?2 WHERE id = ?1 AND seeded_at IS NULL",
                params![id, Ms::now()],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct SubscriptionStatus {
    pub id: String,
    pub source: String,
    pub account: String,
    pub kind: String,
    pub scope_id: String,
    pub enabled: bool,
    pub seeded_at: Option<DateTime<Utc>>,
    pub cursor: Option<String>,
    pub synced_at: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
    pub sync_note: Option<String>,
}

pub async fn list_subscriptions(
    store: &Store,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<SubscriptionStatus>> {
    let source = source.map(str::to_string);
    store
        .read(move |c| list_subscriptions_in(c, source.as_deref(), limit))
        .await
}

fn list_subscriptions_in(
    c: &Connection,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<SubscriptionStatus>> {
    all(
        c,
        "SELECT s.id, s.source, s.account, s.kind, s.scope_id, s.enabled, s.seeded_at, t.cursor, t.synced_at, t.last_status, t.note
           FROM subscriptions s LEFT JOIN sync_state t ON t.subscription_id = s.id
          WHERE (?1 IS NULL OR s.source = ?1) ORDER BY s.source, s.id LIMIT ?2",
        params![source, limit],
        |r| {
            Ok(SubscriptionStatus {
                id: r.get(0)?,
                source: r.get(1)?,
                account: r.get(2)?,
                kind: r.get(3)?,
                scope_id: r.get(4)?,
                enabled: r.get(5)?,
                seeded_at: at(r, 6)?,
                cursor: r.get(7)?,
                synced_at: at(r, 8)?,
                last_status: r.get(9)?,
                sync_note: r.get(10)?,
            })
        },
    )
}

pub async fn get_cursor(store: &Store, sub: &str) -> AppResult<Option<String>> {
    let sub = sub.to_string();
    store
        .read(move |c| {
            let r: Option<Option<String>> = c
                .query_row(
                    "SELECT cursor FROM sync_state WHERE subscription_id = ?1",
                    [&sub],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_err)?;
            Ok(r.flatten())
        })
        .await
}

/// 커서·상태 기록. `cursor` 가 None 이면 기존 커서 유지.
pub async fn set_sync(
    store: &Store,
    sub: &str,
    cursor: Option<&str>,
    status: &str,
    note: Option<&str>,
) -> AppResult<()> {
    let (sub, status) = (sub.to_string(), status.to_string());
    let cursor = cursor.map(str::to_string);
    let note = note.map(|n| tting_task_manager_scrub::scrubbed_line(n, 400));
    store
        .write(move |tx| {
            tx.execute(
                "INSERT INTO sync_state (subscription_id, cursor, synced_at, last_status, note) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT (subscription_id) DO UPDATE SET cursor = COALESCE(excluded.cursor, sync_state.cursor),
                   synced_at = excluded.synced_at, last_status = excluded.last_status, note = excluded.note",
                params![sub, cursor, Ms::now(), status, note],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

pub(crate) async fn close_cut_off_runs(store: &Store) -> AppResult<usize> {
    store
        .write(|tx| {
            let mut closed = 0;
            for (table, why) in [("collect_runs", "error"), ("enrich_runs", "note")] {
                closed += exec(
                    tx,
                    &format!("UPDATE {table} SET status = 'error', {why} = 'interrupted by a server restart', finished_at = ?1 WHERE status = 'running'"),
                    [Ms::now()],
                )?;
            }
            Ok(closed)
        })
        .await
}

pub async fn start_collect_run(store: &Store, sub: &str) -> AppResult<i64> {
    let sub = sub.to_string();
    store
        .write(move |tx| {
            tx.query_row(
                "INSERT INTO collect_runs (subscription_id, status, started_at) VALUES (?1, 'running', ?2) RETURNING id",
                params![sub, Ms::now()],
                |r| r.get(0),
            )
            .map_err(db_err)
        })
        .await
}

pub async fn finish_collect_run(
    store: &Store,
    id: i64,
    status: &str,
    counts: &Value,
    error: Option<&str>,
) -> AppResult<()> {
    let (status, counts) = (status.to_string(), Json(counts.clone()));
    let error = error.map(|e| tting_task_manager_scrub::scrubbed_line(e, 400));
    store
        .write(move |tx| {
            tx.execute(
                "UPDATE collect_runs SET status = ?2, finished_at = ?3, counts = ?4, error = ?5 WHERE id = ?1",
                params![id, status, Ms::now(), counts, error],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct CollectRun {
    pub id: i64,
    pub subscription_id: Option<String>,
    pub status: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub counts: Option<Value>,
    pub error: Option<String>,
}

/// 지금 도는 수집 (`memory.collecting`): 계정마다 `{ id, source, account, at }`, 최근 순.
pub async fn collecting(store: &Store) -> AppResult<Vec<Value>> {
    store
        .read(move |c| {
            all(
                c,
                "SELECT r.id, s.source, s.account, r.started_at FROM collect_runs r
                 LEFT JOIN subscriptions s ON s.id = r.subscription_id
                 WHERE r.status = 'running' ORDER BY r.started_at DESC",
                [],
                |r| {
                    Ok(json!({
                        "id": r.get::<_, i64>(0)?,
                        "source": r.get::<_, Option<String>>(1)?,
                        "account": r.get::<_, Option<String>>(2)?,
                        "at": at(r, 3)?,
                    }))
                },
            )
        })
        .await
}

fn recent_collect_runs(c: &Connection, limit: i64) -> AppResult<Vec<CollectRun>> {
    all(
        c,
        "SELECT id, subscription_id, status, started_at, finished_at, counts, error FROM collect_runs ORDER BY id DESC LIMIT ?1",
        [limit],
        |r| {
            Ok(CollectRun {
                id: r.get(0)?,
                subscription_id: r.get(1)?,
                status: r.get(2)?,
                started_at: at(r, 3)?,
                finished_at: at(r, 4)?,
                counts: r.get::<_, Option<Json<Value>>>(5)?.map(|j| j.0),
                error: r.get(6)?,
            })
        },
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct WatchedThread {
    pub channel_id: String,
    pub thread_ts: String,
    pub account: Option<String>,
    pub person_id: Option<String>,
    pub watch_until: Option<DateTime<Utc>>,
    pub last_checked: Option<DateTime<Utc>>,
}

/// 감시 기한은 늘리기만 한다 (마지막 답글 기준 연장).
pub async fn watch_thread(
    store: &Store,
    channel: &str,
    ts: &str,
    account: Option<&str>,
    person: Option<&str>,
    until: DateTime<Utc>,
) -> AppResult<()> {
    let (channel, ts) = (channel.to_string(), ts.to_string());
    let (account, person) = (account.map(str::to_string), person.map(str::to_string));
    store
        .write(move |tx| {
            tx.execute(
                "INSERT INTO watched_threads (channel_id, thread_ts, account, person_id, watch_until) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT (channel_id, thread_ts) DO UPDATE SET
                   watch_until = max(COALESCE(watched_threads.watch_until, excluded.watch_until), excluded.watch_until),
                   person_id = COALESCE(watched_threads.person_id, excluded.person_id)",
                params![channel, ts, account, person, Ms(until)],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

pub async fn watched_threads(
    store: &Store,
    active_only: bool,
    limit: i64,
) -> AppResult<Vec<WatchedThread>> {
    store
        .read(move |c| {
            all(
                c,
                "SELECT channel_id, thread_ts, account, person_id, watch_until, last_checked FROM watched_threads
                  WHERE NOT ?1 OR watch_until > ?2 ORDER BY watch_until DESC NULLS LAST LIMIT ?3",
                params![active_only, Ms::now(), limit],
                |r| {
                    Ok(WatchedThread {
                        channel_id: r.get(0)?,
                        thread_ts: r.get(1)?,
                        account: r.get(2)?,
                        person_id: r.get(3)?,
                        watch_until: at(r, 4)?,
                        last_checked: at(r, 5)?,
                    })
                },
            )
        })
        .await
}

pub async fn touch_thread(store: &Store, channel: &str, ts: &str) -> AppResult<()> {
    let (channel, ts) = (channel.to_string(), ts.to_string());
    store
        .write(move |tx| {
            tx.execute(
                "UPDATE watched_threads SET last_checked = ?3 WHERE channel_id = ?1 AND thread_ts = ?2",
                params![channel, ts, Ms::now()],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

pub async fn add_link_ref(
    store: &Store,
    message_id: &str,
    url: &str,
    target: Option<&str>,
) -> AppResult<()> {
    let status = if target.is_some() {
        "resolved"
    } else {
        "pending"
    };
    let (message_id, url) = (message_id.to_string(), url.to_string());
    let target = target.map(str::to_string);
    store
        .write(move |tx| {
            tx.execute(
                "INSERT INTO link_refs (message_id, url, target_item_id, status, checked_at) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT (message_id, url) DO UPDATE SET target_item_id = COALESCE(excluded.target_item_id, link_refs.target_item_id),
                   status = CASE WHEN excluded.target_item_id IS NOT NULL THEN 'resolved' ELSE link_refs.status END,
                   checked_at = excluded.checked_at",
                params![message_id, url, target, status, Ms::now()],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkRef {
    pub message_id: String,
    pub url: String,
    pub target_item_id: Option<String>,
    pub status: Option<String>,
}

fn link_ref(r: &Row<'_>) -> rusqlite::Result<LinkRef> {
    Ok(LinkRef {
        message_id: r.get(0)?,
        url: r.get(1)?,
        target_item_id: r.get(2)?,
        status: r.get(3)?,
    })
}

/// 원문을 못 찾았던 link_refs 가운데 이제 원문이 있는 것. `target_item_id` 가 그 원문이다.
pub async fn resolvable_link_refs(store: &Store) -> AppResult<Vec<LinkRef>> {
    store
        .read(|c| {
            let mut refs = all(
                c,
                "SELECT message_id, url, target_item_id, status FROM link_refs WHERE target_item_id IS NULL",
                [],
                link_ref,
            )?;
            for r in &mut refs {
                r.target_item_id = crate::origin::find_in(c, &r.url)?.map(|i| i.id);
            }
            refs.retain(|r| r.target_item_id.is_some());
            Ok(refs)
        })
        .await
}

/// `before` 뒤로 손대지 않은 글의 링크는 원문을 기다리지 않는다. 그 뒤에 원문이 들어오면 그때 잇는다.
pub async fn stop_waiting_for_links(store: &Store, before: DateTime<Utc>) -> AppResult<usize> {
    store
        .write(move |tx| {
            exec(
                tx,
                "UPDATE link_refs SET status = 'missing', checked_at = ?2
                  WHERE status = 'pending' AND NOT EXISTS (
                    SELECT 1 FROM items m WHERE m.id = link_refs.message_id
                       AND max(m.inserted_at, COALESCE(m.updated_at, 0)) >= ?1)",
                [Ms(before), Ms::now()],
            )
        })
        .await
}

pub async fn link_refs_of(store: &Store, message_id: &str) -> AppResult<Vec<LinkRef>> {
    let message_id = message_id.to_string();
    store
        .read(move |c| {
            all(
                c,
                "SELECT message_id, url, target_item_id, status FROM link_refs WHERE message_id = ?1",
                [&message_id],
                link_ref,
            )
        })
        .await
}

pub async fn start_enrich_run(store: &Store, stage: &str) -> AppResult<i64> {
    let stage = stage.to_string();
    store
        .write(move |tx| {
            tx.query_row(
                "INSERT INTO enrich_runs (stage, status, started_at) VALUES (?1, 'running', ?2) RETURNING id",
                params![stage, Ms::now()],
                |r| r.get(0),
            )
            .map_err(db_err)
        })
        .await
}

/// 비용은 소수 넷째 자리까지 남긴다.
const COST_SCALE: f64 = 10_000.0;

pub async fn finish_enrich_run(
    store: &Store,
    id: i64,
    calls: i32,
    cost_usd: f64,
    status: &str,
    note: Option<&str>,
) -> AppResult<()> {
    let status = status.to_string();
    let note = note.map(|n| tting_task_manager_scrub::scrubbed_line(n, 400));
    let cost = (cost_usd * COST_SCALE).round() / COST_SCALE;
    store
        .write(move |tx| {
            tx.execute(
                "UPDATE enrich_runs SET finished_at = ?2, calls = ?3, cost_usd = ?4, status = ?5, note = ?6 WHERE id = ?1",
                params![id, Ms::now(), calls, cost, status, note],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}

#[derive(Debug, Clone, Serialize)]
pub struct EnrichRun {
    pub id: i64,
    pub stage: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub calls: Option<i32>,
    pub cost_usd: Option<f64>,
    pub status: Option<String>,
    pub note: Option<String>,
}

fn recent_enrich_runs(c: &Connection, limit: i64) -> AppResult<Vec<EnrichRun>> {
    all(
        c,
        "SELECT id, stage, started_at, finished_at, calls, cost_usd, status, note FROM enrich_runs ORDER BY id DESC LIMIT ?1",
        [limit],
        |r| {
            Ok(EnrichRun {
                id: r.get(0)?,
                stage: r.get(1)?,
                started_at: r.get::<_, Ms>(2)?.0,
                finished_at: at(r, 3)?,
                calls: r.get(4)?,
                cost_usd: r.get(5)?,
                status: r.get(6)?,
                note: r.get(7)?,
            })
        },
    )
}

/// 수집·보강 상태 묶음 (`memory.status` · `get_collect_status`).
pub async fn status_snapshot(store: &Store) -> AppResult<Value> {
    store
        .read(|c| {
            let counts = all(
                c,
                "SELECT kind, count(*) FROM items GROUP BY kind ORDER BY kind",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )?;
            let acts: i64 = c
                .query_row("SELECT count(*) FROM activities", [], |r| r.get(0))
                .map_err(db_err)?;
            let pending: i64 = c
                .query_row(
                    "SELECT count(*) FROM items WHERE kind IN ('message','issue','doc','mail','event','commit') AND json_type(meta, '$.summary') IS NULL",
                    [],
                    |r| r.get(0),
                )
                .map_err(db_err)?;
            Ok(json!({
                "items": counts.into_iter().map(|(k, n)| (k, json!(n))).collect::<serde_json::Map<_, _>>(),
                "activities": acts,
                "enrich_pending": pending,
                "subscriptions": list_subscriptions_in(c, None, 100)?,
                "collect_runs": recent_collect_runs(c, 10)?,
                "enrich_runs": recent_enrich_runs(c, 10)?,
            }))
        })
        .await
}

/// 아직 앱에 넘기지 않은 Slack 맡기기 활동 `(활동 id, payload)`.
pub async fn pending_handoffs(
    store: &Store,
    limit: i64,
) -> AppResult<Vec<(String, Option<Value>)>> {
    store
        .read(move |c| {
            all(
                c,
                "SELECT a.id, a.payload FROM activities a
                  WHERE a.verb = 'handoff' AND a.source = 'slack'
                    AND NOT EXISTS (SELECT 1 FROM handoff_push h WHERE h.activity_id = a.id)
                  ORDER BY a.seq LIMIT ?1",
                [limit],
                |r| Ok((r.get(0)?, r.get::<_, Option<Json<Value>>>(1)?.map(|j| j.0))),
            )
        })
        .await
}

pub async fn record_handoff(
    store: &Store,
    activity_id: &str,
    outcome: &str,
    task_id: Option<&str>,
    error: Option<&str>,
) -> AppResult<()> {
    let (activity_id, outcome) = (activity_id.to_string(), outcome.to_string());
    let (task_id, error) = (task_id.map(str::to_string), error.map(str::to_string));
    store
        .write(move |tx| {
            tx.execute(
                "INSERT INTO handoff_push (activity_id, outcome, task_id, error, pushed_at) VALUES (?1,?2,?3,?4,?5) ON CONFLICT DO NOTHING",
                params![activity_id, outcome, task_id, error, Ms::now()],
            )
            .map_err(db_err)?;
            Ok(())
        })
        .await
}
