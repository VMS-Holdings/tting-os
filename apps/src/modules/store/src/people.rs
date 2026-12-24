//! 수집 자료에 나온 사람. 명부에 없는 계정도 사람마다 노드를 두고, 같은 사람의 여러 계정은 한 노드에 모은다.

use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::{Json, Ms, Op, Store, all, db_err, outbox};

use crate::items::{
    ITEM_COLS, ITEMS_TABLE, Item, NewIdentity, NewItem, add_link_in, items, upsert_identity_in,
    upsert_in,
};

/// 수집 자료에 나온 계정 하나.
#[derive(Debug, Clone, Default)]
pub struct SeenAccount {
    /// `identities.source` (`slack` · `github` · `linear` · `email` …)
    pub source: String,
    pub account: Option<String>,
    pub account_id: String,
    pub handle: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
}

fn filled(s: &Option<String>) -> Option<&str> {
    s.as_deref()
        .map(str::trim)
        .filter(|s| s.chars().any(char::is_alphanumeric))
}

fn known(tx: &Transaction<'_>, source: &str, key: &str) -> AppResult<Option<String>> {
    tx.query_row(
        "SELECT person_id FROM identities WHERE source = ?1 AND (account_id = ?2 OR lower(handle) = lower(?2) OR lower(email) = lower(?2))
         ORDER BY confirmed DESC LIMIT 1",
        (source, key),
        |r| r.get(0),
    )
    .optional()
    .map_err(db_err)
}

fn by_email(tx: &Transaction<'_>, email: &str) -> AppResult<Option<String>> {
    tx.query_row(
        "SELECT person_id FROM identities WHERE lower(email) = lower(?1) OR (source = 'email' AND lower(account_id) = lower(?1))
         ORDER BY confirmed DESC LIMIT 1",
        [email],
        |r| r.get(0),
    )
    .optional()
    .map_err(db_err)
}

/// 이 계정의 사람. 명부나 앞서 본 계정이면 그 사람이고, 같은 메일을 쓰는 사람이 있으면 그 사람에 이 계정을 잇는다.
/// 처음 보는 계정이면 사람 노드를 만든다. 이름으로 쓸 것(이름 · 핸들 · 메일)이 없으면 만들지 않는다.
pub async fn person_seen(store: &Store, s: SeenAccount) -> AppResult<Option<String>> {
    if s.account_id.trim().is_empty() {
        return Ok(None);
    }
    store
        .write(move |tx| {
            if let Some(p) = known(tx, &s.source, &s.account_id)? {
                return Ok(Some(p));
            }
            let (name, handle, email) = (filled(&s.name), filled(&s.handle), filled(&s.email));
            let same_mail = match email {
                Some(e) => by_email(tx, e)?,
                None => None,
            };
            let person = match (same_mail, name.or(handle).or(email)) {
                (Some(p), _) => p,
                (None, None) => return Ok(None),
                (None, Some(label)) => {
                    let item = NewItem {
                        kind: "person".into(),
                        title: Some(label.to_string()),
                        source: s.source.clone(),
                        source_id: format!("person:{}", s.account_id),
                        account: s.account.clone(),
                        meta: json!({"handle": handle, "seen": true}),
                        ..Default::default()
                    };
                    upsert_in(tx, &item)?.item.id
                }
            };
            upsert_identity_in(
                tx,
                &NewIdentity {
                    person_id: person.clone(),
                    source: s.source.clone(),
                    account: s.account.clone(),
                    account_id: s.account_id.clone(),
                    handle: handle.map(str::to_string),
                    display_name: name.map(str::to_string),
                    email: email.map(str::to_string),
                    origin: "collect".into(),
                    confirmed: false,
                },
            )?;
            Ok(Some(person))
        })
        .await
}

/// 보낸 사람이 이어지지 않은 옛 원문 (`kind`, `source` 를 주면 그 소스만). 새것부터. 한 번 살펴본 것은 다시 내지 않는다.
pub async fn without_sender(
    store: &Store,
    kind: &str,
    source: Option<&str>,
    limit: i64,
) -> AppResult<Vec<Item>> {
    let (kind, source) = (kind.to_string(), source.map(str::to_string));
    store
        .read(move |c| {
            items(
                c,
                &format!(
                    "SELECT {ITEM_COLS} FROM items i WHERE i.kind = ?1 AND (?2 IS NULL OR i.source = ?2) AND i.invalid_at IS NULL
                        AND json_extract(i.meta, '$.sender_checked') IS NULL
                        AND NOT EXISTS (SELECT 1 FROM links l WHERE l.src = i.id AND l.rel = 'from')
                      ORDER BY i.seq DESC LIMIT ?3"
                ),
                params![kind, source, limit],
            )
        })
        .await
}

/// 옛 원문에 보낸 사람을 잇고(찾았으면), 살펴봤다고 적는다.
pub async fn set_sender(store: &Store, item: &str, person: Option<&str>) -> AppResult<()> {
    let (item, person) = (item.to_string(), person.map(str::to_string));
    store
        .write(move |tx| {
            if let Some(p) = &person {
                add_link_in(tx, &item, p, "from", "collect", None)?;
            }
            set_meta(tx, &item, json!({"sender_checked": true}))
        })
        .await
}

/// 견줄 사람 한 명: 이름과 계정들.
#[derive(Debug, Clone, Serialize)]
pub struct PersonCard {
    pub id: String,
    pub name: String,
    pub roster: bool,
    /// `source: 이름 (@handle, 메일 도메인)` 꼴. 메일 주소 앞부분은 싣지 않는다.
    pub accounts: Vec<String>,
    pub distinct_from: Vec<String>,
}

/// 살아 있는 사람 노드와 그 계정.
pub async fn people(store: &Store) -> AppResult<Vec<PersonCard>> {
    store
        .read(|c| {
            let rows = all(
                c,
                "SELECT id, coalesce(title, ''), source = 'roster', meta FROM items
                  WHERE kind = 'person' AND invalid_at IS NULL ORDER BY id",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, bool>(2)?,
                        r.get::<_, Json<serde_json::Value>>(3)?.0,
                    ))
                },
            )?;
            let ids = all(
                c,
                "SELECT person_id, source, handle, display_name, email FROM identities ORDER BY id",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )?;
            Ok(rows
                .into_iter()
                .map(|(id, name, roster, meta)| {
                    let accounts = ids
                        .iter()
                        .filter(|(p, ..)| p == &id)
                        .map(|(_, source, handle, display, email)| {
                            let domain = email
                                .as_deref()
                                .and_then(|e| e.split_once('@'))
                                .map(|x| x.1);
                            let extra: Vec<String> = [
                                handle.as_deref().map(|h| format!("@{h}")),
                                domain.map(str::to_string),
                            ]
                            .into_iter()
                            .flatten()
                            .collect();
                            format!(
                                "{source}: {} ({})",
                                display.as_deref().unwrap_or("-"),
                                extra.join(", ")
                            )
                        })
                        .collect();
                    let distinct_from = meta["distinct_from"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect();
                    PersonCard {
                        id,
                        name,
                        roster,
                        accounts,
                        distinct_from,
                    }
                })
                .collect())
        })
        .await
}

fn set_meta(tx: &Transaction<'_>, id: &str, patch: serde_json::Value) -> AppResult<()> {
    tx.execute(
        "UPDATE items SET meta = json_patch(meta, ?2) WHERE id = ?1",
        params![id, patch.to_string()],
    )
    .map_err(db_err)?;
    Ok(())
}

/// 견줘 보고 다른 사람으로 가른 쌍. 다시 묻지 않게 적어 둔다.
pub async fn mark_distinct(store: &Store, a: &str, b: &str) -> AppResult<()> {
    let (a, b) = (a.to_string(), b.to_string());
    store
        .write(move |tx| {
            let Json(meta): Json<serde_json::Value> = tx
                .query_row("SELECT meta FROM items WHERE id = ?1", [&a], |r| r.get(0))
                .map_err(db_err)?;
            let mut list: Vec<String> = meta["distinct_from"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            if !list.contains(&b) {
                list.push(b.clone());
            }
            set_meta(tx, &a, json!({"distinct_from": list}))
        })
        .await
}

/// 같은 사람으로 판정한 두 노드를 하나로: 계정 · 연결을 `winner` 로 옮기고 `loser` 는 거둔다. 명부 사람은 거두지 않는다.
/// 지난 활동 기록은 고치지 않는다(append-only).
pub async fn merge_person(store: &Store, winner: &str, loser: &str) -> AppResult<()> {
    let (w, l) = (winner.to_string(), loser.to_string());
    store
        .write(move |tx| {
            let roster: Option<bool> = tx
                .query_row(
                    "SELECT source = 'roster' FROM items WHERE id = ?1 AND kind = 'person' AND invalid_at IS NULL",
                    [&l],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_err)?;
            match roster {
                None => return Err(AppError::not_found(format!("person {l}"))),
                Some(true) => return Err(AppError::invalid("a roster person is not merged away")),
                Some(false) if w == l => return Ok(()),
                Some(false) => {}
            }
            let touched = all(
                tx,
                "SELECT src FROM links WHERE dst = ?1 UNION SELECT ?2 FROM links WHERE src = ?1",
                (&l, &w),
                |r| r.get::<_, String>(0),
            )?;
            for sql in [
                "UPDATE identities SET person_id = ?1 WHERE person_id = ?2",
                "INSERT OR IGNORE INTO links (src, dst, rel, origin, evidence, observed_at, created_at)
                   SELECT src, ?1, rel, origin, evidence, observed_at, created_at FROM links WHERE dst = ?2 AND src <> ?1",
                "INSERT OR IGNORE INTO links (src, dst, rel, origin, evidence, observed_at, created_at)
                   SELECT ?1, dst, rel, origin, evidence, observed_at, created_at FROM links WHERE src = ?2 AND dst <> ?1",
                "UPDATE subscriptions SET person_id = ?1 WHERE person_id = ?2",
                "UPDATE watched_threads SET person_id = ?1 WHERE person_id = ?2",
            ] {
                tx.execute(sql, (&w, &l)).map_err(db_err)?;
            }
            tx.execute(
                "INSERT INTO link_history (src, dst, rel, origin, evidence, invalid_at, reason)
                 SELECT src, dst, rel, origin, evidence, ?2, 'merged' FROM links WHERE dst = ?1 OR src = ?1",
                params![l, Ms::now()],
            )
            .map_err(db_err)?;
            tx.execute("DELETE FROM links WHERE dst = ?1 OR src = ?1", [&l])
                .map_err(db_err)?;
            set_meta(tx, &l, json!({"retired": "duplicate", "merged_into": w}))?;
            tx.execute(
                "UPDATE items SET invalid_at = ?2 WHERE id = ?1",
                params![l, Ms::now()],
            )
            .map_err(db_err)?;
            outbox(tx, ITEMS_TABLE, &l, Op::Delete)?;
            for id in touched {
                outbox(tx, ITEMS_TABLE, &id, Op::Upsert)?;
            }
            Ok(())
        })
        .await
}
