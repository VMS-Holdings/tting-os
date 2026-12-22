//! 읽은 일을 할 일에 맞추기. 지난번에 읽은 원본 값(`meta.task_mcp`)과 견줘 원본에서 바뀐 칸만 옮긴다.
//! 앱에서 고친 값은 원본의 그 칸이 바뀔 때까지 남는다.

use std::collections::HashMap;
use std::ops::AddAssign;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_app::activity;
use tting_task_manager_app::finish::move_in;
use tting_task_manager_app::tasks::{self, Follow, Item, NewTask, status_of};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppResult, via::Who};
use tting_task_manager_collect::work::{Comment, Known, Work};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{RowExt, all, first, scalar};

const META: &str = "task_mcp";
const TITLE_CHARS: usize = 200;
const BODY_CHARS: usize = 20_000;

/// 할 일이 놓일 자리와 바꾼 이.
pub(crate) struct Place {
    pub account: String,
    pub source: String,
    pub who: Who,
    /// 연결 이름 (활동 기록)
    pub name: String,
    pub workspace: String,
    /// GitHub 저장소(소문자) → 등록된 (workspace, project)
    pub repos: HashMap<String, (String, String)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub(crate) struct Round {
    pub created: usize,
    pub changed: usize,
    pub comments: usize,
    /// 사용자가 정해야 하는 것
    pub unsure: usize,
}

impl Round {
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

impl AddAssign for Round {
    fn add_assign(&mut self, o: Self) {
        self.created += o.created;
        self.changed += o.changed;
        self.comments += o.comments;
        self.unsure += o.unsure;
    }
}

/// 지난번에 읽은 원본 값.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Seen {
    account: String,
    review: bool,
    judge: bool,
    thread: Option<String>,
    /// 원본에서 아직 내 열린 일인가
    open: bool,
    title: String,
    body: Option<String>,
    status: String,
    due: Option<NaiveDate>,
    priority: Option<String>,
    updated_at: Option<DateTime<Utc>>,
    seen_at: DateTime<Utc>,
    /// 다른 길로 먼저 만든 할 일에 이었을 때, 따라가는 원본의 `(source, source_id)`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    linked: Option<(String, String)>,
}

pub(crate) fn is_open(status: &str) -> bool {
    !matches!(status, "done" | "canceled")
}

fn title_of(w: &Work) -> String {
    clip_line(&tting_task_manager_scrub::scrub(&w.title), TITLE_CHARS)
}

fn body_of(w: &Work) -> Option<String> {
    w.body
        .as_deref()
        .map(|b| tting_task_manager_scrub::scrub(&clip(b, BODY_CHARS)))
}

impl Seen {
    fn of(p: &Place, w: &Work, now: DateTime<Utc>) -> Self {
        Self {
            account: p.account.clone(),
            review: w.review,
            judge: w.judge,
            thread: w.thread.clone(),
            open: is_open(&w.status),
            title: title_of(w),
            body: body_of(w).map(sha256_hex),
            status: w.status.clone(),
            due: w.due,
            priority: w.priority.clone(),
            updated_at: w.updated_at,
            seen_at: now,
            linked: None,
        }
    }

    fn read(item: &Item) -> Option<Self> {
        serde_json::from_value(item.meta.get(META)?.clone()).ok()
    }
}

/// 이 계정에서 만든 할 일 가운데 원본이 아직 열려 있던 것.
pub(crate) fn known(c: &Connection, account: &str) -> AppResult<Vec<Known>> {
    let rows = all(
        c,
        "SELECT COALESCE(meta ->> '$.task_mcp.linked[1]', source_id), url, meta -> '$.task_mcp' AS seen FROM items
         WHERE kind = 'task' AND invalid_at IS NULL
           AND meta ->> '$.task_mcp.account' = ?1 AND meta ->> '$.task_mcp.open' = 1",
        [account],
        |r| Ok((r.get(0)?, r.get(1)?, r.json::<Value>("seen")?)),
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, url, seen)| {
            let s: Seen = serde_json::from_value(seen).ok()?;
            Some(Known {
                id,
                url,
                review: s.review,
                judge: s.judge,
                updated_at: s.updated_at,
                seen_at: s.seen_at,
            })
        })
        .collect())
}

pub(crate) fn open_counts(c: &Connection) -> AppResult<HashMap<String, i64>> {
    let rows = all(
        c,
        "SELECT meta ->> '$.task_mcp.account', count(*) FROM items
         WHERE kind = 'task' AND invalid_at IS NULL AND COALESCE(status, 'todo') NOT IN ('done', 'canceled')
           AND meta ->> '$.task_mcp.account' IS NOT NULL
         GROUP BY 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(rows.into_iter().collect())
}

pub(crate) fn apply(
    tx: &Transaction<'_>,
    p: &Place,
    found: Vec<Work>,
    known: &[Known],
    now: DateTime<Utc>,
) -> AppResult<Round> {
    let mut round = Round::default();
    for k in known.iter().filter(|k| !found.iter().any(|w| w.id == k.id)) {
        if let Some(item) = task(tx, &p.source, &k.id)? {
            drop_out(tx, p, &item)?;
            round.changed += 1;
        }
    }
    for w in found {
        let item = match task(tx, &p.source, &w.id)? {
            Some(item) if Seen::read(&item).is_some() => {
                round.changed += usize::from(follow(tx, p, &item, &w, now)?);
                item
            }
            // 다른 길(맡기기 · 자동 트리거)로 먼저 생긴 할 일은 이제부터 따라간다
            Some(item) => {
                remember(tx, &item.id, &Seen::of(p, &w, now), &w)?;
                item
            }
            None if is_open(&w.status) && !deleted(tx, &p.source, &w.id)? => {
                match twin(tx, p, &w)? {
                    Some(item) => {
                        link(tx, p, &item, &w, now)?;
                        item
                    }
                    None => {
                        round.created += 1;
                        create(tx, p, &w, now)?
                    }
                }
            }
            None => continue,
        };
        for c in &w.comments {
            round.comments += usize::from(comment(tx, p, &item, &w, c)?);
        }
    }
    Ok(round)
}

pub(crate) fn task(c: &Connection, source: &str, id: &str) -> AppResult<Option<Item>> {
    first(
        c,
        &format!(
            "SELECT {} FROM items WHERE kind = 'task' AND invalid_at IS NULL
               AND ((source = ?1 AND source_id = ?2)
                 OR (meta ->> '$.task_mcp.linked[0]' = ?1 AND meta ->> '$.task_mcp.linked[1]' = ?2))
             ORDER BY (source = ?1 AND source_id = ?2) DESC LIMIT 1",
            tasks::ITEM_COLUMNS
        ),
        [source, id],
        Item::from_row,
    )
}

/// 다른 길(손으로 · 가져오기 · 맡긴 일)로 먼저 만든, 같은 원본을 가리키는 할 일. 열린 것이 먼저다.
/// 판정을 거치는 글은 잇지 않는다: 「할 일 아님」으로 정하면 만든 할 일을 지우기 때문이다.
fn twin(c: &Connection, p: &Place, w: &Work) -> AppResult<Option<Item>> {
    if w.judge {
        return Ok(None);
    }
    // `ticket_ref` 와 주소의 `/issue/<키>` 는 Linear 이슈 키다
    let key = (p.source == "linear").then_some(w.id.as_str());
    first(
        c,
        &format!(
            "SELECT {} FROM items i WHERE kind = 'task' AND invalid_at IS NULL AND meta -> '$.task_mcp' IS NULL
               AND (url = ?1
                 OR meta ->> '$.ticket_ref' = ?2
                 OR url LIKE '%/issue/' || ?2 || '/%' OR url LIKE '%/issue/' || ?2
                 OR EXISTS (SELECT 1 FROM external_ref e WHERE e.item_id = i.id AND e.rel = 'ticket'
                             AND (e.url = ?1 OR e.ref = ?2)))
             ORDER BY COALESCE(status, 'todo') IN ('done', 'canceled'), updated_at DESC LIMIT 1",
            tasks::ITEM_COLUMNS
        ),
        params![w.url, key],
        Item::from_row,
    )
}

fn link(
    tx: &Transaction<'_>,
    p: &Place,
    item: &Item,
    w: &Work,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let seen = Seen {
        linked: Some((p.source.clone(), w.id.clone())),
        ..Seen::of(p, w, now)
    };
    remember(tx, &item.id, &seen, w)
}

/// 같은 대화에서 만든 열린 할 일이 있는가. 있으면 새 글은 그 할 일의 댓글이다.
pub(crate) fn open_in_thread(
    c: &Connection,
    source: &str,
    thread: Option<&str>,
) -> AppResult<bool> {
    scalar(
        c,
        "SELECT EXISTS (SELECT 1 FROM items WHERE source = ?1 AND kind = 'task' AND invalid_at IS NULL
                        AND COALESCE(status, 'todo') NOT IN ('done', 'canceled')
                        AND meta ->> '$.task_mcp.thread' = ?2)",
        params![source, thread],
    )
}

/// 할 일로 정해진 것으로 할 일을 만든다. 이미 있거나 지운 것이면 만들지 않는다.
pub(crate) fn adopt(
    tx: &Transaction<'_>,
    p: &Place,
    w: &Work,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    if task(tx, &p.source, &w.id)?.is_some() || deleted(tx, &p.source, &w.id)? {
        return Ok(false);
    }
    create(tx, p, w, now)?;
    Ok(true)
}

/// 지운 적이 있어도 할 일로 만든다.
pub(crate) fn revive(
    tx: &Transaction<'_>,
    p: &Place,
    w: &Work,
    now: DateTime<Utc>,
) -> AppResult<()> {
    tasks::undelete_in(tx, &p.source, &w.id)?;
    adopt(tx, p, w, now)?;
    Ok(())
}

/// AI 가 다시 쓴 제목을 열린 할 일에 옮긴다. 사용자가 고친 제목은 그대로 둔다.
pub(crate) fn retitle(tx: &Transaction<'_>, p: &Place, old: &Work, new: &Work) -> AppResult<()> {
    let Some(item) = task(tx, &p.source, &old.id)? else {
        return Ok(());
    };
    if !is_open(status_of(&item)) || item.title.as_deref() != Some(title_of(old).as_str()) {
        return Ok(());
    }
    let change = Follow {
        title: Some(title_of(new)),
        ..Default::default()
    };
    tasks::follow_in(tx, &item.id, &change)?;
    let detail = json!({"fields": change.fields()});
    activity::record_in(tx, &item.id, "update", &p.who, detail)
}

fn deleted(c: &Connection, source: &str, id: &str) -> AppResult<bool> {
    scalar(
        c,
        "SELECT EXISTS (SELECT 1 FROM task_tombstones WHERE source = ?1 AND source_id = ?2)",
        [source, id],
    )
}

fn create(tx: &Transaction<'_>, p: &Place, w: &Work, now: DateTime<Utc>) -> AppResult<Item> {
    let repo = w.id.split_once('#').map(|(r, _)| r.to_lowercase());
    let (workspace, project) = match repo.and_then(|r| p.repos.get(&r)) {
        Some((w, p)) => (w.clone(), Some(p.clone())),
        None => (p.workspace.clone(), None),
    };
    // `links` 를 비워 두면 본문에 든 링크마다 자동 Watch 가 생기지 않는다
    let mut meta = json!({
        "source_status": w.source_status,
        "links": [],
        META: Seen::of(p, w, now),
    });
    if let Some(o) = &w.origin {
        meta["origin"] = o.clone();
    }
    let item = tasks::insert(
        tx,
        NewTask {
            title: title_of(w),
            body: body_of(w),
            source: Some(p.source.clone()),
            source_id: Some(w.id.clone()),
            url: w.url.clone(),
            workspace: Some(workspace),
            project,
            status: Some(w.status.clone()),
            priority_level: w.priority.clone(),
            due: w.due,
            meta: Some(meta),
            created_at: w.created_at,
            ..Default::default()
        },
    )?;
    activity::record_in(tx, &item.id, "create", &p.who, json!({}))?;
    Ok(item)
}

fn remember(tx: &Transaction<'_>, id: &str, seen: &Seen, w: &Work) -> AppResult<()> {
    tasks::set_meta_in(tx, id, META, Some(&json!(seen)))?;
    tasks::set_meta_in(tx, id, "source_status", Some(&json!(w.source_status)))
}

/// 원본에서 바뀐 칸만 옮긴다. 옮긴 것이 있으면 `true`.
fn follow(
    tx: &Transaction<'_>,
    p: &Place,
    item: &Item,
    w: &Work,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    let Some(old) = Seen::read(item) else {
        return Ok(false);
    };
    let mut new = Seen::of(p, w, now);
    new.linked = old.linked.clone();
    // 판정을 거친 것의 제목과 기한은 글에서 뽑은 것이라 원본과 견줄 수 없다
    if w.judge {
        new.title = old.title.clone();
        new.due = old.due;
    }
    if w.status_only {
        new = Seen {
            status: new.status,
            open: new.open,
            seen_at: now,
            ..old.clone()
        };
    }
    let same_body = item.body.as_deref().map(sha256_hex) == old.body;
    let change = Follow {
        title: (new.title != old.title).then(|| new.title.clone()),
        body: (new.body != old.body && same_body).then(|| body_of(w)),
        due: (new.due != old.due).then_some(new.due),
        priority_level: (new.priority != old.priority).then(|| new.priority.clone()),
    };
    let fields = change.fields();
    if !fields.is_empty() {
        tasks::follow_in(tx, &item.id, &change)?;
        let mut detail = json!({"fields": fields});
        if let Some(due) = change.due {
            detail["changes"] = json!({"due": {"from": item.due, "to": due}});
        }
        activity::record_in(tx, &item.id, "update", &p.who, detail)?;
    }
    let from = status_of(item);
    // 앱에서 먼저 끝낸 일은 원본이 열린 채 상태만 바뀌어도 다시 열지 않는다
    let finished_here = !is_open(from) && old.open && new.open;
    let moved =
        (new.status != old.status || new.open != old.open) && new.status != from && !finished_here;
    if moved {
        shift(tx, p, item, &new.status)?;
    }
    remember(tx, &item.id, &new, w)?;
    Ok(moved || !fields.is_empty())
}

/// 원본에서 지워졌거나 내 일이 아니게 됐다.
fn drop_out(tx: &Transaction<'_>, p: &Place, item: &Item) -> AppResult<()> {
    if item.is_open() {
        shift(tx, p, item, "canceled")?;
    }
    if let Some(mut seen) = Seen::read(item) {
        seen.open = false;
        tasks::set_meta_in(tx, &item.id, META, Some(&json!(seen)))?;
    }
    Ok(())
}

fn shift(tx: &Transaction<'_>, p: &Place, item: &Item, to: &str) -> AppResult<()> {
    let from = status_of(item);
    move_in(tx, &item.id, to)?;
    if !is_open(to) {
        tasks::set_meta_in(tx, &item.id, "closed_by", Some(&json!("source")))?;
    }
    activity::record_in(
        tx,
        &item.id,
        "move",
        &p.who,
        json!({"from": from, "to": to}),
    )
}

fn comment(tx: &Transaction<'_>, p: &Place, item: &Item, w: &Work, c: &Comment) -> AppResult<bool> {
    let id = format!("{}/comment/{}", w.id, c.id);
    let seen: bool = scalar(
        tx,
        "SELECT EXISTS (SELECT 1 FROM items WHERE source = ?1 AND source_id = ?2)",
        [&p.source, &id],
    )?;
    if seen || c.body.trim().is_empty() {
        return Ok(false);
    }
    let who = c.author.as_deref().unwrap_or(&p.name);
    let made = tasks::insert(
        tx,
        NewTask {
            title: clip_line(
                &tting_task_manager_scrub::scrub(&format!("{who}: {}", c.body.trim())),
                TITLE_CHARS,
            ),
            body: Some(c.body.clone()),
            source: Some(p.source.clone()),
            source_id: Some(id),
            kind: Some("comment".into()),
            meta: Some(json!({"task_id": item.id, "author": c.author})),
            ..Default::default()
        },
    )?;
    tting_task_manager_db::exec(
        tx,
        "UPDATE items SET created_at = ?2 WHERE id = ?1",
        params![made.id, tting_task_manager_db::Ms(c.at)],
    )?;
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tting_task_manager_db::Store;
    use tting_task_manager_testkit::TestCtx;

    pub(crate) fn place() -> Place {
        Place {
            account: "w_linear".into(),
            source: "linear".into(),
            who: Who {
                actor: "connection:w".into(),
                origin: None,
            },
            name: "Linear".into(),
            workspace: "default".into(),
            repos: HashMap::new(),
        }
    }

    fn issue(status: &str) -> Work {
        Work {
            id: "T-1".into(),
            title: "배포 점검".into(),
            body: Some("https://example.com/a 참고".into()),
            url: Some("https://linear.app/x/issue/T-1".into()),
            status: status.into(),
            source_status: status.into(),
            ..Default::default()
        }
    }

    async fn round(db: &Store, p: fn() -> Place, found: Vec<Work>) -> Round {
        db.write(move |tx| {
            let p = p();
            let known = known(tx, &p.account)?;
            apply(tx, &p, found, &known, Utc::now())
        })
        .await
        .unwrap()
    }

    async fn the_task(db: &Store) -> Option<Item> {
        db.read(|c| task(c, "linear", "T-1")).await.unwrap()
    }

    async fn history(db: &Store, id: &str) -> Vec<String> {
        let id = id.to_string();
        let sql =
            "SELECT action || ' ' || actor FROM item_activity WHERE item_id = ?1 ORDER BY seq";
        db.read(move |c| all(c, sql, [id], |r| r.get(0)))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn follows_the_source_field_by_field() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let r = round(db, place, vec![issue("todo")]).await;
        assert_eq!((r.created, r.changed), (1, 0));
        let item = the_task(db).await.unwrap();
        assert_eq!(item.url.as_deref(), Some("https://linear.app/x/issue/T-1"));
        assert_eq!(
            item.meta["links"],
            json!([]),
            "본문 링크로 Watch 를 만들지 않는다"
        );
        assert!(
            !round(db, place, vec![issue("todo")]).await.any(),
            "그대로면 바꾸지 않는다"
        );

        let patch = tasks::Patch {
            title: Some("내가 고친 제목".into()),
            ..Default::default()
        };
        tasks::update(db, &item.id, &patch).await.unwrap();
        let mut w = issue("in_progress");
        w.due = NaiveDate::from_ymd_opt(2026, 12, 20);
        w.priority = Some("high".into());
        w.comments = vec![Comment {
            id: "c1".into(),
            author: Some("Bob".into()),
            body: "금요일까지 부탁해요".into(),
            at: "2026-12-15T00:00:00Z".parse().unwrap(),
        }];
        let r = round(db, place, vec![w.clone()]).await;
        assert_eq!((r.created, r.changed, r.comments), (0, 1, 1));
        let now = the_task(db).await.unwrap();
        assert_eq!(
            now.title.as_deref(),
            Some("내가 고친 제목"),
            "원본 제목이 그대로면 내 것이 남는다"
        );
        assert_eq!(now.status.as_deref(), Some("in_progress"));
        assert_eq!(now.due, w.due);
        assert_eq!(now.priority_level.as_deref(), Some("high"));
        assert_eq!(
            round(db, place, vec![w.clone()]).await.comments,
            0,
            "같은 댓글은 한 번만"
        );

        w.title = "원본에서 바꾼 제목".into();
        round(db, place, vec![w.clone()]).await;
        let now = the_task(db).await.unwrap();
        assert_eq!(now.title.as_deref(), Some("원본에서 바꾼 제목"));
        assert_eq!(
            history(db, &item.id).await,
            [
                "create connection:w",
                "update connection:w",
                "move connection:w",
                "update connection:w"
            ]
        );
    }

    #[tokio::test]
    async fn closes_and_reopens_with_the_source() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        round(db, place, vec![issue("todo")]).await;
        round(db, place, vec![issue("done")]).await;
        let done = the_task(db).await.unwrap();
        assert_eq!(done.status.as_deref(), Some("done"));
        assert_eq!(done.meta["closed_by"], "source");
        round(db, place, vec![issue("in_progress")]).await;
        let again = the_task(db).await.unwrap();
        assert_eq!(again.status.as_deref(), Some("in_progress"));
        assert!(again.meta.get("closed_by").is_none());

        round(db, place, vec![]).await;
        let gone = the_task(db).await.unwrap();
        assert_eq!(
            gone.status.as_deref(),
            Some("canceled"),
            "담당이 바뀌면 내 할 일이 아니다"
        );
        round(db, place, vec![issue("in_progress")]).await;
        let back = the_task(db).await.unwrap();
        assert_eq!(
            back.status.as_deref(),
            Some("in_progress"),
            "다시 배정되면 살아난다"
        );
    }

    #[tokio::test]
    async fn what_i_finished_or_deleted_stays_that_way() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        round(db, place, vec![issue("todo")]).await;
        let id = the_task(db).await.unwrap().id;
        tting_task_manager_app::finish::move_to(db, &id, "done")
            .await
            .unwrap();
        round(db, place, vec![issue("in_progress")]).await;
        let now = the_task(db).await.unwrap();
        assert_eq!(now.status.as_deref(), Some("done"));

        tasks::delete(db, &id).await.unwrap();
        let r = round(db, place, vec![issue("in_progress")]).await;
        assert!(!r.any(), "지운 할 일은 다시 만들지 않는다");
        assert!(the_task(db).await.is_none());

        let mut old = issue("done");
        old.id = "T-2".into();
        assert!(
            !round(db, place, vec![old]).await.any(),
            "끝난 일은 새로 들이지 않는다"
        );
    }

    async fn mine(db: &Store, new: NewTask) -> Item {
        db.write(move |tx| tasks::insert(tx, new)).await.unwrap()
    }

    async fn tasks_in(db: &Store) -> i64 {
        let sql = "SELECT count(*) FROM items WHERE kind = 'task' AND invalid_at IS NULL";
        db.read(move |c| scalar(c, sql, [])).await.unwrap()
    }

    /// 이미 그 이슈에 이어 둔 할 일이 있으면 새로 만들지 않고 그 할 일이 원본을 따라간다.
    #[tokio::test]
    async fn an_issue_already_tied_to_a_task_joins_it() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let old = mine(
            db,
            NewTask {
                title: "내가 적은 제목".into(),
                body: Some("내 메모".into()),
                meta: Some(json!({"ticket_ref": "T-1"})),
                ..Default::default()
            },
        )
        .await;
        let r = round(db, place, vec![issue("in_progress")]).await;
        assert_eq!(r.created, 0);
        assert_eq!(tasks_in(db).await, 1, "같은 일이 둘이 되지 않는다");
        let now = the_task(db).await.unwrap();
        assert_eq!(now.id, old.id);
        assert_eq!(
            (
                now.title.as_deref(),
                now.body.as_deref(),
                now.status.as_deref()
            ),
            (Some("내가 적은 제목"), Some("내 메모"), Some("todo")),
            "이을 때는 내 것을 그대로 둔다"
        );
        assert!(!round(db, place, vec![issue("in_progress")]).await.any());

        round(db, place, vec![issue("done")]).await;
        let done = the_task(db).await.unwrap();
        assert_eq!(
            done.status.as_deref(),
            Some("done"),
            "이은 뒤로는 원본을 따라간다"
        );
        assert_eq!(done.title.as_deref(), Some("내가 적은 제목"));
        assert_eq!(tasks_in(db).await, 1);
    }

    /// 주소 · 가져온 참조로 이어 둔 것도 같은 일이다. 제목이 바뀌어 주소 끝이 달라져도 알아본다.
    #[tokio::test]
    async fn the_same_issue_is_known_by_its_address_or_reference() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let by_url = mine(
            db,
            NewTask {
                title: "주소로 이은 일".into(),
                source: Some("memory".into()),
                url: Some("https://linear.app/x/issue/T-1/old-title".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(round(db, place, vec![issue("todo")]).await.created, 0);
        assert_eq!(the_task(db).await.unwrap().id, by_url.id);

        let by_ref = mine(
            db,
            NewTask {
                title: "참조로 이은 일".into(),
                ..Default::default()
            },
        )
        .await;
        let id = by_ref.id.clone();
        db.write(move |tx| {
            tting_task_manager_db::exec(
                tx,
                "INSERT INTO external_ref (item_id, rel, ref) VALUES (?1, 'ticket', 'T-2')",
                [id],
            )
        })
        .await
        .unwrap();
        let mut other = issue("todo");
        other.id = "T-2".into();
        other.url = Some("https://linear.app/x/issue/T-2".into());
        let r = round(db, place, vec![issue("todo"), other]).await;
        assert_eq!(r.created, 0);
        assert_eq!(tasks_in(db).await, 2);
        let found = db.read(|c| task(c, "linear", "T-2")).await.unwrap();
        assert_eq!(found.unwrap().id, by_ref.id);

        let mut unrelated = issue("todo");
        unrelated.id = "T-10".into();
        unrelated.url = Some("https://linear.app/x/issue/T-10".into());
        let all = vec![issue("todo"), unrelated];
        assert_eq!(
            round(db, place, all).await.created,
            1,
            "키가 앞부분만 같은 이슈는 다른 일이다"
        );
    }

    /// 앱에서 끝낸 일의 이슈가 원본에 열려 있어도 진행 중인 할 일이 새로 생기지 않는다. 지우면 다시 들어오지 않는다.
    #[tokio::test]
    async fn a_tied_task_i_finished_or_deleted_does_not_come_back() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let old = mine(
            db,
            NewTask {
                title: "끝낸 일".into(),
                meta: Some(json!({"ticket_ref": "T-1"})),
                ..Default::default()
            },
        )
        .await;
        tting_task_manager_app::finish::move_to(db, &old.id, "done")
            .await
            .unwrap();
        for _ in 0..2 {
            assert_eq!(
                round(db, place, vec![issue("in_progress")]).await.created,
                0
            );
        }
        let now = the_task(db).await.unwrap();
        assert_eq!(
            (now.id.as_str(), now.status.as_deref()),
            (old.id.as_str(), Some("done"))
        );
        assert_eq!(tasks_in(db).await, 1);

        tasks::delete(db, &old.id).await.unwrap();
        assert!(!round(db, place, vec![issue("in_progress")]).await.any());
        assert_eq!(
            tasks_in(db).await,
            0,
            "지운 일은 원본에서 다시 들이지 않는다"
        );

        tting_task_manager_app::removal::restore(db, &old.id)
            .await
            .unwrap();
        assert!(!round(db, place, vec![issue("in_progress")]).await.any());
        assert_eq!(
            the_task(db).await.unwrap().id,
            old.id,
            "되살리면 다시 그 할 일이 따라간다"
        );
        assert_eq!(tasks_in(db).await, 1);
    }

    /// 판정을 거치는 글은 잇지 않는다. 「할 일 아님」으로 정하면 만든 할 일을 지우기 때문이다.
    #[tokio::test]
    async fn a_judged_note_never_takes_over_my_task() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        mine(
            db,
            NewTask {
                title: "내 일".into(),
                url: issue("todo").url,
                ..Default::default()
            },
        )
        .await;
        let mut w = issue("todo");
        w.judge = true;
        assert_eq!(round(db, place, vec![w]).await.created, 1);
        assert_eq!(tasks_in(db).await, 2);
    }

    #[tokio::test]
    async fn a_judged_task_follows_only_what_the_source_says() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let mut w = issue("todo");
        w.judge = true;
        w.title = "AI 가 다듬은 제목".into();
        w.due = NaiveDate::from_ymd_opt(2026, 12, 20);
        let first = w.clone();
        db.write(move |tx| adopt(tx, &place(), &first, Utc::now()))
            .await
            .unwrap();
        w.title = "저기요".into();
        w.due = None;
        assert!(!round(db, place, vec![w.clone()]).await.any());
        let now = the_task(db).await.unwrap();
        assert_eq!(now.title.as_deref(), Some("AI 가 다듬은 제목"));
        assert_eq!(now.due, NaiveDate::from_ymd_opt(2026, 12, 20));

        let gone = Work {
            id: w.id,
            status: "done".into(),
            source_status: "closed".into(),
            judge: true,
            status_only: true,
            ..Default::default()
        };
        assert_eq!(round(db, place, vec![gone]).await.changed, 1);
        let now = the_task(db).await.unwrap();
        assert_eq!(now.status.as_deref(), Some("done"));
        assert_eq!(now.title.as_deref(), Some("AI 가 다듬은 제목"));
        assert!(now.body.is_some(), "상태만 읽었으면 나머지는 그대로다");
    }

    #[tokio::test]
    async fn registered_repositories_choose_the_workspace() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let github = || Place {
            source: "github".into(),
            repos: HashMap::from([("acme/app".into(), ("work".into(), "app".into()))]),
            ..place()
        };
        let mut w = issue("todo");
        w.id = "Acme/App#3".into();
        round(db, github, vec![w]).await;
        let item = db.read(|c| task(c, "github", "Acme/App#3")).await.unwrap();
        let item = item.unwrap();
        assert_eq!(item.workspace, "work");
        assert_eq!(item.project.as_deref(), Some("app"));
    }

    /// 원본에서 만든 시각이 할 일의 만든 시각이다. 다시 가져와도 그대로고, 오래전 이슈가 최근 기록에 오늘 만든 것으로 뜨지 않는다.
    #[tokio::test]
    async fn created_when_the_source_made_it() {
        let t = TestCtx::sqlite("{}").await;
        let db = t.ctx.app_sqlite().unwrap();
        let start = Utc::now();
        let made = |id: &str, days_ago: Option<i64>| Work {
            id: id.into(),
            created_at: days_ago.map(|d| start - chrono::Duration::days(d)),
            ..issue("todo")
        };
        let found = vec![
            made("OLD", Some(40)),
            made("RECENT", Some(2)),
            made("UNKNOWN", None),
            made("AHEAD", Some(-1)),
        ];
        assert_eq!(round(db, place, found.clone()).await.created, 4);
        async fn item(db: &Store, id: &'static str) -> Item {
            let found = db.read(move |c| task(c, "linear", id)).await.unwrap();
            found.unwrap()
        }
        let ms = |t: Option<DateTime<Utc>>| t.unwrap().timestamp_millis();
        let old = item(db, "OLD").await;
        assert_eq!(ms(old.created_at), ms(found[0].created_at));
        assert!(
            ms(old.updated_at) >= start.timestamp_millis(),
            "가져온 때는 따로 남는다"
        );
        assert_eq!(
            ms(item(db, "RECENT").await.created_at),
            ms(found[1].created_at)
        );
        for id in ["UNKNOWN", "AHEAD"] {
            let at = item(db, id).await.created_at;
            assert!(
                ms(at) >= start.timestamp_millis() && at <= Some(Utc::now()),
                "{id}: 원본이 시각을 주지 않거나 앞날이면 가져온 때"
            );
        }

        let mut again = found.clone();
        again[0].title = "원본에서 바꾼 제목".into();
        assert_eq!(round(db, place, again).await.changed, 1);
        let followed = item(db, "OLD").await;
        assert_eq!(followed.title.as_deref(), Some("원본에서 바꾼 제목"));
        assert_eq!(followed.created_at, old.created_at);

        let today = tting_task_manager_base::time::kst_date(Utc::now());
        let week = tting_task_manager_app::notes::timeline(
            db,
            today - chrono::Days::new(6),
            today,
            None,
            None,
        )
        .await
        .unwrap();
        let mut created: Vec<(String, i64)> = Vec::new();
        for e in week["days"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|d| d["entries"].as_array().unwrap())
        {
            assert_eq!(e["kind"], "created");
            let at: DateTime<Utc> = e["at"].as_str().unwrap().parse().unwrap();
            created.push((e["ref"].as_str().unwrap().into(), at.timestamp_millis()));
        }
        created.sort();
        let mut want = Vec::new();
        for id in ["RECENT", "UNKNOWN", "AHEAD"] {
            let i = item(db, id).await;
            want.push((i.r#ref(), ms(i.created_at)));
        }
        want.sort();
        assert_eq!(created, want, "40일 전에 만든 이슈는 최근 7일 기록에 없다");
    }
}
