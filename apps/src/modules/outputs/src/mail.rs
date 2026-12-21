//! 보낼 메일. 누가 만들든 `held` 초안으로 쌓이고, 사람이 앱 화면에서 내용을 보고 눌러야 나간다.
//! 자동으로 다시 보내지 않는다: 확실히 안 나갔으면 초안으로 되돌리고, 모르면 사람에게 묻는다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_accounts::providers::{self, Cap};
use tting_task_manager_accounts::{client, names, store};
use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex, ids::new_id};
use tting_task_manager_config::{AccountConfig, Config};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Json, Ms, Store, all, exec, first};
use tting_task_manager_mail::Addr;
use tting_task_manager_mail::compose::{self, Attachment, Outgoing};
use tting_task_manager_mail::smtp::{LiveSmtp, SendError, Smtp};
use tting_task_manager_mcp::{
    Http, ToolOutput, ToolRegistry, arg, array_of, enumeration, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, NoticeLevel, Rpc, require_screen};

use crate::deliver::{Job, Route, deliver, route};
use crate::{ALIVE, COLS, NewOutput, OutputRow, enqueue_in, get, get_in, set_state};

pub(crate) const TARGET: &str = "mail";
pub(crate) const KIND: &str = "mail_send";
const PEOPLE_MAX: usize = 50;
const SUBJECT_MAX: usize = 500;
const BODY_MAX: usize = 200_000;
const FILES_MAX: usize = 20;
const FILES_BYTES: usize = 20 * 1024 * 1024;
const FILE_NAME_MAX: usize = 200;
const LIST_MAX: i64 = 200;
/// 보낸 기록이 memory 에 들어갈 때까지 다시 해 보는 기간.
const RECORD_FOR: chrono::TimeDelta = chrono::TimeDelta::days(7);
const DEFAULT_MIME: &str = "application/octet-stream";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: usize,
    sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Draft {
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub body: String,
    /// 답장이면 원래 메일의 memory ID
    pub reply_to: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    /// 답장할 메일의 제공자 ID
    pub reply_ref: Option<String>,
    pub attachments: Vec<FileRef>,
    /// `app`(사람) · `agent` · `plugin:<id>`
    pub author: String,
}

/// 화면에 보이는 초안 · 보낸 메일.
#[derive(Debug, Serialize)]
pub struct MailRow {
    pub id: String,
    pub state: String,
    /// 보내는 계정의 키
    pub account: String,
    /// 연결 이름
    pub connection: String,
    pub from: Option<Addr>,
    #[serde(flatten)]
    pub draft: Draft,
    /// 사람이 본 내용. 그대로일 때만 보낸다.
    pub revision: String,
    /// 나갔는지 알 수 없다.
    pub uncertain: bool,
    pub error: Option<Value>,
    pub task_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

pub(crate) fn too_big(mb: usize) -> AppError {
    AppError::invalid(format!("attachments are over {mb} MB")).keyed(
        "server.error.mail_too_big",
        "mb",
        mb,
    )
}

fn sendable(cfg: &Config, account: &str) -> bool {
    tting_task_manager_accounts::caps_of(cfg, account).contains(&Cap::MailSend)
}

/// 이 계정으로 보낼 때의 보내는 사람. 아이디만 있으면 그 메일 서비스의 주소로 바꾼다.
fn sender(cfg: &Config, account: &str) -> AppResult<Addr> {
    let (_, c) = cfg
        .connection_of(account)
        .ok_or_else(|| client::not_connected(account))?;
    let user = c.username.as_deref().unwrap_or_default();
    let label = store::identity_of(c.identity.as_ref()).1;
    let email = match (user, providers::mail_domains(&c.provider).first()) {
        (u, _) if u.contains('@') => Some(u.to_string()),
        (u, Some(domain)) if !u.is_empty() => Some(format!("{u}@{domain}")),
        _ => label.filter(|l| l.contains('@')),
    };
    let email = email.and_then(|e| compose::address(&e).ok());
    let email = email.ok_or_else(|| {
        AppError::invalid(format!("{account}: no sender address")).keyed(
            "server.error.mail_no_sender",
            "account",
            names::of_account(cfg, account),
        )
    })?;
    let me = cfg.people.iter().find(|p| p.me);
    Ok(Addr {
        name: me.and_then(|p| p.name.clone()).filter(|n| n != "Me"),
        ..email
    })
}

fn need_write(cfg: &Config, account: &str, a: &AccountConfig) -> AppResult<()> {
    if store::writable(a) {
        return Ok(());
    }
    let name = names::of_account(cfg, account);
    Err(
        AppError::forbidden(format!("{name}: sending mail is off for this connection")).keyed(
            "server.error.mail_send_off",
            "account",
            name,
        ),
    )
}

/// 보낼 계정. 이름이 없으면 보내기를 켠 계정이 하나일 때 그것.
fn pick(cfg: &Config, account: Option<&str>) -> AppResult<String> {
    if let Some(name) = account.filter(|n| !n.is_empty()) {
        let (n, a) = names::pick(cfg, name, |n, _| sendable(cfg, n))?;
        need_write(cfg, n, a)?;
        return Ok(n.clone());
    }
    let on: Vec<&String> = cfg
        .accounts
        .iter()
        .filter(|(n, a)| store::writable(a) && sendable(cfg, n))
        .map(|(n, _)| n)
        .collect();
    match on.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(AppError::not_found("no connection can send mail")
            .with_key("server.error.mail_no_account", Default::default())),
        many => {
            let list: Vec<String> = many.iter().map(|n| names::of_account(cfg, n)).collect();
            let list = list.join(", ");
            Err(
                AppError::invalid(format!("pick a connection to send from: {list}")).keyed(
                    "server.error.mail_pick_account",
                    "accounts",
                    list,
                ),
            )
        }
    }
}

fn result(row: &OutputRow, k: &str) -> Option<Value> {
    row.result.as_ref()?.get(k).cloned()
}

fn draft_of(row: &OutputRow) -> AppResult<Draft> {
    if row.target != TARGET {
        return Err(AppError::not_found(format!("mail {}", row.id)));
    }
    Ok(serde_json::from_value(row.payload.clone())?)
}

/// 보내는 사람과 내용 전체의 지문.
fn revision(account: &str, from: Option<&Addr>, d: &Draft) -> String {
    let all = json!({"account": account, "from": from, "draft": d});
    sha256_hex(all.to_string())[..24].to_string()
}

fn view(cfg: &Config, row: &OutputRow) -> AppResult<MailRow> {
    let draft = draft_of(row)?;
    let account = row.account.clone().unwrap_or_default();
    let from = sender(cfg, &account).ok();
    Ok(MailRow {
        id: row.id.clone(),
        state: row.state.clone(),
        connection: names::of_account(cfg, &account),
        revision: revision(&account, from.as_ref(), &draft),
        uncertain: result(row, "uncertain").is_some(),
        error: result(row, "error"),
        task_id: row.task_id.clone(),
        created_at: row.created_at,
        sent_at: row.sent_at,
        account,
        from,
        draft,
    })
}

fn files_dir(ctx: &Ctx, id: &str) -> PathBuf {
    ctx.paths.data_dir().join("outbox").join(id)
}

pub(crate) async fn remove_files(ctx: &Ctx, id: &str) {
    let _ = tokio::fs::remove_dir_all(files_dir(ctx, id)).await;
}

#[derive(Debug, Default, Deserialize)]
pub struct SaveArgs {
    /// 고칠 초안. 비우면 새로 만든다.
    pub id: Option<String>,
    pub account: Option<String>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub bcc: Vec<String>,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
    /// 답장할 메일의 memory ID
    pub reply_to: Option<String>,
    pub task: Option<String>,
}

fn addresses(list: &[String]) -> AppResult<Vec<Addr>> {
    list.iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| compose::address(s))
        .collect()
}

fn check_text(subject: &str, body: &str) -> AppResult<()> {
    let long = subject.chars().count() > SUBJECT_MAX || body.chars().count() > BODY_MAX;
    if long || subject.chars().any(char::is_control) {
        return Err(AppError::invalid("mail subject or body is not valid")
            .with_key("server.error.mail_text_invalid", Default::default()));
    }
    Ok(())
}

async fn memory(ctx: &Ctx, method: &str, args: Value) -> AppResult<Value> {
    ctx.call_rpc(method, args).await
}

/// 받은 메일 하나 (모은 기억의 `mail` 항목).
pub(crate) async fn received(ctx: &Ctx, id: &str) -> AppResult<Value> {
    memory(ctx, "memory.mail", json!({"id": id})).await
}

/// 답장은 그 메일을 받은 연결로만 보낸다.
async fn fill_reply(ctx: &Ctx, item: &str, a: &mut SaveArgs, d: &mut Draft) -> AppResult<()> {
    let m = memory(ctx, "memory.mail", json!({"id": item})).await?;
    let cfg = ctx.config();
    let received = m["account"].as_str().unwrap_or_default();
    let key = cfg.connection_of(received).map(|(k, _)| k.clone());
    let key = key.ok_or_else(|| client::not_connected(received))?;
    let picked = a.account.as_deref().filter(|n| !n.is_empty());
    if let Some(name) = picked {
        let (n, _) = names::pick(&cfg, name, |n, _| sendable(&cfg, n))?;
        if cfg.connection_of(n).map(|(k, _)| k) != Some(&key) {
            return Err(
                AppError::invalid("reply from the connection that received it").keyed(
                    "server.error.mail_reply_account",
                    "account",
                    names::of_account(&cfg, received),
                ),
            );
        }
    }
    a.account = Some(key);
    let id = m["meta"]["message_id"].as_str();
    d.reply_to = Some(item.to_string());
    d.reply_ref = m["source_id"].as_str().map(str::to_string);
    d.in_reply_to = id.filter(|i| i.contains('@')).map(str::to_string);
    d.references = m["meta"]["references"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_str().and_then(compose::message_id))
        .chain(d.in_reply_to.clone())
        .collect();
    if a.to.is_empty() {
        let from = &m["meta"]["from"];
        a.to.extend(from["email"].as_str().map(|e| match from["name"].as_str() {
            Some(n) if !n.contains(char::is_control) => format!("{n} <{e}>"),
            _ => e.to_string(),
        }));
    }
    if a.subject.trim().is_empty() {
        let s = m["title"].as_str().unwrap_or_default();
        a.subject = match s.get(..3).is_some_and(|h| h.eq_ignore_ascii_case("re:")) {
            true => s.to_string(),
            false => format!("Re: {s}"),
        };
    }
    Ok(())
}

/// 초안을 만들거나 고친다. 보내지는 않는다.
pub async fn save(ctx: &Arc<Ctx>, mut a: SaveArgs, author: &str) -> AppResult<MailRow> {
    let db = ctx.app_sqlite()?;
    let mut d = Draft {
        author: author.into(),
        ..Default::default()
    };
    if let Some(id) = &a.id {
        let row = get(db, id).await?;
        d = draft_of(&row)?;
        if d.reply_to.is_some() {
            a.account = row.account;
        }
    } else if let Some(item) = a.reply_to.clone().filter(|r| !r.is_empty()) {
        fill_reply(ctx, &item, &mut a, &mut d).await?;
    }
    d.to = addresses(&a.to)?;
    d.cc = addresses(&a.cc)?;
    d.bcc = addresses(&a.bcc)?;
    d.subject = a.subject.trim().to_string();
    d.body = a.body.clone();
    check_text(&d.subject, &d.body)?;
    if d.to.len() + d.cc.len() + d.bcc.len() > PEOPLE_MAX {
        return Err(AppError::invalid("too many recipients").keyed(
            "server.error.mail_too_many_people",
            "max",
            PEOPLE_MAX,
        ));
    }
    let cfg = ctx.config();
    let account = pick(&cfg, a.account.as_deref())?;
    sender(&cfg, &account)?;
    let task = a.task.as_deref().filter(|t| !t.is_empty());
    let task = task
        .map(tting_task_manager_base::refs::parse_ref)
        .transpose()?;
    let id = a.id.clone();
    let row = db
        .write(move |tx| match id {
            Some(id) => update_in(tx, &id, |r| {
                d.attachments = draft_of(r)?.attachments;
                Ok((account, d))
            }),
            None => {
                let o = NewOutput {
                    target: TARGET.into(),
                    kind: KIND.into(),
                    task_id: task,
                    run_id: None,
                    account: Some(account),
                    payload: serde_json::to_value(&d)?,
                    idempotency_key: format!("mail:{}", new_id()),
                    held: true,
                };
                let id = enqueue_in(tx, &o)?;
                get_in(tx, &id)
            }
        })
        .await?;
    ctx.events.changed("outputs");
    view(&ctx.config(), &row)
}

/// `held` 초안만 고친다. 앞선 시도가 남긴 값은 지운다.
fn update_in(
    c: &Connection,
    id: &str,
    change: impl FnOnce(&OutputRow) -> AppResult<(String, Draft)>,
) -> AppResult<OutputRow> {
    let row = get_in(c, id)?;
    if row.state != "held" {
        return Err(not_editable(&row));
    }
    let (account, d) = change(&row)?;
    exec(
        c,
        "UPDATE outputs SET account = ?2, payload = ?3, result = NULL, last_error = NULL WHERE id = ?1",
        params![id, account, Json(serde_json::to_value(&d)?)],
    )?;
    get_in(c, id)
}

fn not_editable(row: &OutputRow) -> AppError {
    AppError::conflict(format!("mail is already {}", row.state))
        .with_key("server.error.mail_not_editable", Default::default())
}

fn file_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = tting_task_manager_base::text::clip(name.trim(), FILE_NAME_MAX);
    if name.is_empty() { "file".into() } else { name }
}

async fn attach(
    ctx: &Arc<Ctx>,
    id: &str,
    name: &str,
    mime: &str,
    data: Vec<u8>,
) -> AppResult<MailRow> {
    let f = FileRef {
        id: new_id(),
        name: file_name(name),
        mime: match mime.split_once('/') {
            Some((a, b))
                if !a.is_empty()
                    && !b.is_empty()
                    && mime.is_ascii()
                    && !mime.contains(char::is_whitespace) =>
            {
                mime.into()
            }
            _ => DEFAULT_MIME.into(),
        },
        size: data.len(),
        sha256: sha256_hex(&data),
    };
    let db = ctx.app_sqlite()?;
    // 파일을 쓰기 전에 초안이 맞는지 본다.
    draft_of(&get(db, id).await?)?;
    let dir = files_dir(ctx, id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(AppError::internal)?;
    let path = dir.join(&f.id);
    tokio::fs::write(&path, data)
        .await
        .map_err(AppError::internal)?;
    let key = id.to_string();
    let saved = db
        .write(move |tx| {
            update_in(tx, &key, |r| {
                let mut d = draft_of(r)?;
                let total: usize = d.attachments.iter().map(|x| x.size).sum();
                if d.attachments.len() >= FILES_MAX || total + f.size > FILES_BYTES {
                    return Err(too_big(FILES_BYTES / 1024 / 1024));
                }
                d.attachments.push(f);
                Ok((r.account.clone().unwrap_or_default(), d))
            })
        })
        .await;
    if saved.is_err() {
        let _ = tokio::fs::remove_file(&path).await;
    }
    ctx.events.changed("outputs");
    view(&ctx.config(), &saved?)
}

async fn detach(ctx: &Arc<Ctx>, id: &str, file: String) -> AppResult<MailRow> {
    let key = id.to_string();
    let row = ctx
        .app_sqlite()?
        .write(move |tx| {
            update_in(tx, &key, |r| {
                let mut d = draft_of(r)?;
                d.attachments.retain(|f| f.id != file);
                Ok((r.account.clone().unwrap_or_default(), d))
            })
        })
        .await?;
    ctx.events.changed("outputs");
    view(&ctx.config(), &row)
}

/// 사람이 파일을 고르지 않은 길(AI)로는 숨김 파일 · 앱 자료를 붙이지 못한다.
async fn read_path(ctx: &Ctx, path: &str) -> AppResult<(String, Vec<u8>)> {
    let bad = || {
        AppError::forbidden(format!("cannot attach {path}")).keyed(
            "server.error.mail_file_refused",
            "path",
            path,
        )
    };
    let p = tokio::fs::canonicalize(path).await.map_err(|_| bad())?;
    let hidden = |p: &Path| {
        p.components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    };
    let home = ctx.paths.home.canonicalize();
    if hidden(&p) || home.is_ok_and(|h| p.starts_with(h)) {
        return Err(bad());
    }
    let meta = tokio::fs::metadata(&p).await.map_err(|_| bad())?;
    if !meta.is_file() {
        return Err(bad());
    }
    if meta.len() > FILES_BYTES as u64 {
        return Err(too_big(FILES_BYTES / 1024 / 1024));
    }
    let data = tokio::fs::read(&p).await.map_err(|_| bad())?;
    Ok((p.to_string_lossy().into_owned(), data))
}

async fn load_files(ctx: &Ctx, id: &str, d: &Draft) -> AppResult<Vec<Attachment>> {
    let mut out = Vec::new();
    for f in &d.attachments {
        let data = tokio::fs::read(files_dir(ctx, id).join(&f.id)).await;
        let data = data.ok().filter(|b| sha256_hex(b) == f.sha256);
        let data = data.ok_or_else(|| {
            AppError::conflict(format!("attachment changed: {}", f.name)).keyed(
                "server.error.mail_file_missing",
                "name",
                f.name.clone(),
            )
        })?;
        out.push(Attachment {
            name: f.name.clone(),
            mime: f.mime.clone(),
            data,
        });
    }
    Ok(out)
}

fn outgoing(id: &str, from: Addr, d: &Draft, attachments: Vec<Attachment>) -> Outgoing {
    let domain = from.email.rsplit('@').next().unwrap_or_default();
    Outgoing {
        // 같은 초안은 다시 보내도 메시지 ID 가 같아 받는 쪽이 한 통으로 본다.
        message_id: format!("{}.tting-task-manager@{domain}", id.to_lowercase()),
        from,
        to: d.to.clone(),
        cc: d.cc.clone(),
        bcc: d.bcc.clone(),
        subject: d.subject.clone(),
        text: d.body.clone(),
        in_reply_to: d.in_reply_to.clone(),
        references: d.references.clone(),
        date: Utc::now(),
        attachments,
    }
}

#[derive(Debug, Deserialize)]
pub struct ReleaseArgs {
    pub id: String,
    /// 사람이 본 판
    pub revision: Option<String>,
    /// 나갔는지 모르는 메일을 한 번 더 보낸다.
    #[serde(default)]
    pub again: bool,
    pub _via: Option<Value>,
}

/// 사람이 누른 초안을 내보내기 시작한다. 같은 초안을 두 번 눌러도 한 번만 시작된다.
pub(crate) async fn release(ctx: &Arc<Ctx>, a: &ReleaseArgs) -> AppResult<()> {
    require_screen()?;
    if a._via.is_some() {
        return Err(AppError::forbidden("plugins cannot send mail")
            .with_key("server.error.screen_only", Default::default()));
    }
    let db = ctx.app_sqlite()?;
    let cfg = ctx.config();
    let row = get(db, &a.id).await?;
    let d = draft_of(&row)?;
    let account = row.account.clone().unwrap_or_default();
    need_write(&cfg, &account, store::require_account(&cfg, &account)?)?;
    let from = sender(&cfg, &account)?;
    if d.to.is_empty() && d.cc.is_empty() && d.bcc.is_empty() {
        return Err(AppError::invalid("no recipients")
            .with_key("server.error.mail_no_recipient", Default::default()));
    }
    let changed = || {
        AppError::conflict("the draft changed after it was shown")
            .with_key("server.error.mail_changed", Default::default())
    };
    let want = revision(&account, Some(&from), &d);
    if a.revision.as_deref() != Some(&want) {
        return Err(changed());
    }
    let files = load_files(ctx, &a.id, &d).await?;
    let (id, again, sender) = (a.id.clone(), a.again, from.clone());
    let claimed = db
        .write(move |tx| {
            let now = get_in(tx, &id)?;
            let d = draft_of(&now)?;
            let account = now.account.clone().unwrap_or_default();
            if want != revision(&account, Some(&sender), &d) {
                return Err(changed());
            }
            if !(now.state == "held" || (again && now.state == "failed")) {
                return Err(not_editable(&now));
            }
            let n = exec(
                tx,
                &format!("UPDATE outputs SET state = 'sending', attempts = attempts + 1, last_error = NULL WHERE id = ?1 AND {ALIVE}"),
                [&id],
            )?;
            if n == 0 {
                return Err(crate::of_deleted());
            }
            Ok(now)
        })
        .await?;
    ctx.events.changed("outputs");
    let mail = outgoing(&a.id, from, &d, files);
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let http = tting_task_manager_accounts::http();
        let sent = match route(&ctx, &account).await {
            Ok(r) => send(&ctx, http.as_ref(), &LiveSmtp, &r, &claimed, &mail).await,
            Err(e) => Err(e.into()),
        };
        if let Err(e) = finish(&ctx, &claimed, sent).await {
            tracing::error!(error = %e, "mail result not saved");
        }
    });
    Ok(())
}

async fn send(
    ctx: &Ctx,
    http: &dyn Http,
    smtp: &dyn Smtp,
    route: &Route,
    row: &OutputRow,
    mail: &Outgoing,
) -> Result<Value, SendError> {
    let d = draft_of(row)?;
    let job = Job {
        db: ctx.app_sqlite()?,
        id: &row.id,
        mail,
        reply_ref: d.reply_ref.as_deref(),
        prior: row.result.clone().unwrap_or(Value::Null),
    };
    deliver(http, smtp, route, &job).await
}

fn merged(prior: Option<Value>, more: Value) -> Value {
    let mut out = prior.unwrap_or_else(|| json!({}));
    if let (Value::Object(o), Value::Object(m)) = (&mut out, more) {
        o.extend(m);
    }
    out
}

async fn finish(ctx: &Arc<Ctx>, row: &OutputRow, sent: Result<Value, SendError>) -> AppResult<()> {
    let db = ctx.app_sqlite()?;
    // 보내는 동안 적어 둔 값(Gmail 초안 ID)을 이어받는다.
    let kept = get(db, &row.id).await?.result;
    let (state, e, uncertain) = match sent {
        Ok(v) => {
            set_state(db, &row.id, "sent", None, Some(v)).await?;
            record(ctx, &row.id).await;
            ctx.events.changed("outputs");
            return Ok(());
        }
        Err(SendError::NotSent(e)) => ("held", e, false),
        Err(SendError::Unknown(e)) => ("failed", e, true),
    };
    let text = tting_task_manager_scrub::scrubbed_line(e.text(), crate::ERROR_CHARS);
    tracing::warn!(id = %row.id, uncertain, error = %text, "mail not sent");
    let error = json!({"message": text, "key": e.key(), "vars": e.vars()});
    let error = tting_task_manager_scrub::scrub_value(&error);
    let mut result = merged(kept, json!({"error": error}));
    if uncertain {
        result["uncertain"] = json!(true);
    }
    set_state(db, &row.id, state, Some(&text), Some(result)).await?;
    ctx.events.changed("outputs");
    let key = match uncertain {
        true => "server.notice.mail_uncertain",
        false => "server.notice.mail_not_sent",
    };
    let subject = draft_of(row)?.subject;
    ctx.events.notice(
        NoticeLevel::Error,
        key,
        json!({"subject": subject}),
        Some(mail_route()),
    );
    Ok(())
}

fn mail_route() -> Value {
    json!({"screen": "mail"})
}

/// 보낸 뒤 한 번: 첨부를 지우고, 할 일 활동 기록과 memory 에 남긴다.
async fn record(ctx: &Arc<Ctx>, id: &str) {
    remove_files(ctx, id).await;
    let done = async {
        let db = ctx.app_sqlite()?;
        let row = get(db, id).await?;
        if let Some(task) = row.task_id.clone() {
            let d = draft_of(&row)?;
            let detail = json!({"title": d.subject});
            db.write(move |tx| {
                exec(
                    tx,
                    "INSERT INTO item_activity (item_id, action, actor, detail, at) VALUES (?1,'mail','app',?2,?3)",
                    params![task, Json(detail), Ms::now()],
                )
            })
            .await?;
            ctx.events.changed("tasks");
        }
        remember(ctx, db, &row).await
    };
    if let Err(e) = done.await {
        tracing::warn!(error = %e, "sent mail not recorded yet");
    }
}

async fn remember(ctx: &Ctx, db: &Store, row: &OutputRow) -> AppResult<()> {
    let m = view(&ctx.config(), row)?;
    let from = m.from.ok_or_else(|| client::not_connected(&m.account))?;
    let mail = outgoing(&row.id, from, &m.draft, vec![]);
    let id = result(row, "id").and_then(|v| v.as_str().map(str::to_string));
    let args = json!({
        "account": m.account, "id": id.unwrap_or_else(|| mail.message_id.clone()),
        "from": mail.from, "to": mail.to, "cc": mail.cc, "bcc": mail.bcc,
        "subject": mail.subject, "text": mail.text, "message_id": mail.message_id,
        "references": mail.references, "at": row.sent_at,
    });
    memory(ctx, "memory.record_sent", args).await?;
    let done = merged(row.result.clone(), json!({"recorded": true}));
    set_state(db, &row.id, "sent", None, Some(done)).await
}

/// 아직 memory 에 못 남긴 보낸 메일을 다시 남긴다. 못 남기면 다음에.
pub(crate) async fn record_pending(ctx: &Ctx) -> AppResult<()> {
    let db = ctx.app_sqlite()?;
    let since = Ms(Utc::now() - RECORD_FOR);
    let rows = db
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE target = 'mail' AND state = 'sent' AND sent_at > ?1
                       AND json_extract(result, '$.recorded') IS NULL ORDER BY sent_at LIMIT 20"
                ),
                [since],
                OutputRow::from_row,
            )
        })
        .await?;
    for row in rows {
        remember(ctx, db, &row).await?;
    }
    Ok(())
}

/// 앱 서버가 뜰 때: 보내다 끊긴 메일은 나갔는지 모른다.
pub async fn boot(ctx: &Ctx) {
    let Ok(db) = ctx.app_sqlite() else { return };
    let left = db
        .write(|tx| {
            exec(
                tx,
                "UPDATE outputs SET state = 'failed', result = json_set(COALESCE(result, '{}'), '$.uncertain', json('true'))
                  WHERE kind IN ('mail_send', 'kakaotalk_send', 'slack_send', 'teams_send', 'figma_comment') AND state = 'sending'",
                [],
            )
        })
        .await;
    if let Err(e) = left {
        tracing::warn!(error = %e, "unfinished mail not marked");
    }
}

/// 나갔는지 모르던 메일을 사람이 보낸 편지함에서 보고 보낸 것으로 적는다.
async fn mark_sent(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    require_screen()?;
    let db = ctx.app_sqlite()?;
    let row = get(db, id).await?;
    draft_of(&row)?;
    if row.state != "failed" {
        return Err(not_editable(&row));
    }
    set_state(db, id, "sent", None, Some(json!({}))).await?;
    record(ctx, id).await;
    ctx.events.changed("outputs");
    Ok(())
}

/// 보내지 않기로 한 초안을 지운다.
async fn discard(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    let db = ctx.app_sqlite()?;
    draft_of(&get(db, id).await?)?;
    crate::cancel(db, id).await?;
    remove_files(ctx, id).await;
    ctx.events.changed("outputs");
    Ok(())
}

async fn list(ctx: &Ctx) -> AppResult<Vec<MailRow>> {
    let rows = ctx
        .app_sqlite()?
        .read(|c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE target = 'mail' AND state <> 'canceled' AND (state = 'sent' OR ({ALIVE}))
                     ORDER BY COALESCE(sent_at, created_at) DESC LIMIT {LIST_MAX}"
                ),
                [],
                OutputRow::from_row,
            )
        })
        .await?;
    let cfg = ctx.config();
    rows.iter().map(|r| view(&cfg, r)).collect()
}

/// 사람이 봐야 하는 메일: 보내기 전 초안과 나갔는지 모르는 것.
const WAITING: &str = "target = 'mail' AND state IN ('held','failed')";

/// 확인할 초안 수(사이드바 배지).
async fn waiting(ctx: &Ctx) -> AppResult<i64> {
    let n = ctx
        .app_sqlite()?
        .read(|c| {
            first(
                c,
                &format!("SELECT count(*) FROM outputs WHERE {WAITING} AND {ALIVE}"),
                [],
                |r| r.get(0),
            )
        })
        .await?;
    Ok(n.unwrap_or(0))
}

/// 오늘 화면 「내 차례」의 메일 한 줄. 배지와 같은 것을 센다.
#[derive(Debug, Serialize)]
pub struct WaitingMail {
    pub id: String,
    pub subject: String,
    pub to: Vec<String>,
    pub author: String,
    pub task_id: Option<String>,
    pub uncertain: bool,
    pub created_at: DateTime<Utc>,
}

pub async fn waiting_mails(ctx: &Ctx) -> AppResult<Vec<WaitingMail>> {
    let rows = ctx
        .app_sqlite()?
        .read(|c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE {WAITING} AND {ALIVE} ORDER BY created_at DESC LIMIT {LIST_MAX}"
                ),
                [],
                OutputRow::from_row,
            )
        })
        .await?;
    rows.iter()
        .map(|r| {
            let d = draft_of(r)?;
            Ok(WaitingMail {
                id: r.id.clone(),
                subject: d.subject,
                to: d
                    .to
                    .into_iter()
                    .map(|a| a.name.unwrap_or(a.email))
                    .collect(),
                author: d.author,
                task_id: r.task_id.clone(),
                uncertain: result(r, "uncertain").is_some(),
                created_at: r.created_at,
            })
        })
        .collect()
}

fn accounts(cfg: &Config) -> Vec<Value> {
    cfg.accounts
        .iter()
        .filter(|(n, _)| sendable(cfg, n))
        .map(|(n, a)| {
            json!({
                "account": n, "name": names::of_account(cfg, n),
                "connection": cfg.connection_of(n).map(|(k, _)| k),
                "from": sender(cfg, n).ok(), "write": store::writable(a),
            })
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Debug, Deserialize)]
struct AttachArgs {
    id: String,
    name: String,
    #[serde(default)]
    mime: String,
    /// base64
    data: String,
}

#[derive(Debug, Deserialize)]
struct DetachArgs {
    id: String,
    file: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct ReceivedArgs {
    q: Option<String>,
    limit: Option<i64>,
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "mail.accounts", |c, _: NoArgs| async move {
        Ok(json!({"items": accounts(&c.config())}))
    });
    r.handle(ctx, "mail.list", |c, _: NoArgs| async move {
        Ok(json!({"items": list(&c).await?, "waiting": waiting(&c).await?}))
    });
    r.handle(ctx, "mail.received", |c, a: ReceivedArgs| async move {
        let mut v = memory(&c, "memory.mails", serde_json::to_value(a)?).await?;
        names::relabel(&c.config(), &mut v);
        Ok(v)
    });
    r.handle(ctx, "mail.read", |c, a: IdArgs| async move {
        let mut v = received(&c, &a.id).await?;
        names::relabel(&c.config(), &mut v);
        Ok(v)
    });
    r.handle(ctx, "mail.save", |c, a: SaveArgs| async move {
        // 화면이 아닌 곳에서 부르면 사람이 쓴 것으로 보이지 않게 한다.
        let who = if require_screen().is_ok() {
            "app"
        } else {
            "agent"
        };
        save(&c, a, who).await
    });
    r.handle(ctx, "mail.attach", |c, a: AttachArgs| async move {
        let data = STANDARD
            .decode(a.data.as_bytes())
            .map_err(|_| AppError::invalid("data: base64"))?;
        attach(&c, &a.id, &a.name, &a.mime, data).await
    });
    r.handle(ctx, "mail.detach", |c, a: DetachArgs| async move {
        detach(&c, &a.id, a.file).await
    });
    r.handle(ctx, "mail.discard", |c, a: IdArgs| async move {
        discard(&c, &a.id).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "mail.mark_sent", |c, a: IdArgs| async move {
        mark_sent(&c, &a.id).await?;
        Ok(json!({"ok": true}))
    });
}

/// 준 칸만 바꾼다.
async fn revise(ctx: &Arc<Ctx>, id: &str, a: &Value) -> AppResult<MailRow> {
    let row = get(ctx.app_sqlite()?, id).await?;
    let d = draft_of(&row)?;
    let people = |k: &str, now: &[Addr]| match a.get(k) {
        Some(Value::Array(_)) => strings(a, k),
        _ => now
            .iter()
            .map(|x| match &x.name {
                Some(n) => format!("{n} <{}>", x.email),
                None => x.email.clone(),
            })
            .collect(),
    };
    let text = |k: &str, now: &str| a[k].as_str().unwrap_or(now).to_string();
    let args = SaveArgs {
        id: Some(id.into()),
        account: str_arg(a, "account").map(str::to_string).or(row.account),
        to: people("to", &d.to),
        cc: people("cc", &d.cc),
        bcc: people("bcc", &d.bcc),
        subject: text("subject", &d.subject),
        body: text("body", &d.body),
        ..Default::default()
    };
    no_secret(&args)?;
    save(ctx, args, "agent").await
}

fn no_secret(a: &SaveArgs) -> AppResult<()> {
    if tting_task_manager_scrub::has_secret(&format!("{}\n{}", a.subject, a.body)) {
        return Err(AppError::forbidden("the mail contains a secret value")
            .with_key("server.error.mail_has_secret", Default::default()));
    }
    Ok(())
}

async fn edit_output(ctx: &Arc<Ctx>, a: &Value) -> AppResult<ToolOutput> {
    let id = require_str(a, "id")?;
    let action = require_str(a, "action")?;
    let v = match action {
        "update_mail" => json!(revise(ctx, id, a).await?),
        "attach" => {
            let (name, data) = read_path(ctx, require_str(a, "path")?).await?;
            json!(attach(ctx, id, &name, DEFAULT_MIME, data).await?)
        }
        "detach" => json!(detach(ctx, id, require_str(a, "file")?.into()).await?),
        "cancel" => json!(crate::cancel_one(ctx, id).await?),
        x => return Err(AppError::invalid(format!("unknown action: {x}"))),
    };
    Ok(ToolOutput::new(format!("{action} done"), v))
}

fn strings(a: &Value, k: &str) -> Vec<String> {
    let list = a.get(k).and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

pub(crate) fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        ctx,
        &skills,
        "draft_mail",
        vec![
            req("body", string()),
            arg("to", array_of(string())),
            arg("subject", string()),
            arg("account", string()),
            arg("cc", array_of(string())),
            arg("bcc", array_of(string())),
            arg("reply_to", string()),
            arg("attachments", array_of(string())),
            arg("task", string()),
        ],
        |c, a, _| async move {
            let s = |k: &str| str_arg(&a, k).map(str::to_string);
            let args = SaveArgs {
                account: s("account"),
                to: strings(&a, "to"),
                cc: strings(&a, "cc"),
                bcc: strings(&a, "bcc"),
                subject: s("subject").unwrap_or_default(),
                body: s("body").unwrap_or_default(),
                reply_to: s("reply_to"),
                task: s("task"),
                ..Default::default()
            };
            no_secret(&args)?;
            let mut files = Vec::new();
            for p in strings(&a, "attachments") {
                files.push(read_path(&c, &p).await?);
            }
            let mut row = save(&c, args, "agent").await?;
            for (name, data) in files {
                match attach(&c, &row.id, &name, DEFAULT_MIME, data).await {
                    Ok(r) => row = r,
                    Err(e) => {
                        discard(&c, &row.id).await?;
                        return Err(e);
                    }
                }
            }
            c.events.notice_about(
                &format!("mail:{}", row.id),
                NoticeLevel::Info,
                "server.notice.mail_draft_ready",
                json!({"subject": row.draft.subject}),
                Some(mail_route()),
            );
            let to: Vec<&str> = row.draft.to.iter().map(|x| x.email.as_str()).collect();
            Ok(ToolOutput::new(
                format!(
                    "Draft saved ({}), not sent: to {} from {}. A person has to review and send it on the Mail screen.",
                    row.id,
                    to.join(", "),
                    row.connection
                ),
                json!({"id": row.id, "state": row.state, "account": row.account, "to": row.draft.to, "subject": row.draft.subject}),
            ))
        },
    )?;
    reg.define_with(
        ctx,
        &skills,
        "edit_output",
        vec![
            req(
                "action",
                enumeration(&["update_mail", "attach", "detach", "cancel"]),
            ),
            req("id", string()),
            arg("to", array_of(string())),
            arg("cc", array_of(string())),
            arg("bcc", array_of(string())),
            arg("subject", string()),
            arg("body", string()),
            arg("account", string()),
            arg("path", string()),
            arg("file", string()),
        ],
        |c, a, _| async move { edit_output(&c, &a).await },
    )
}
