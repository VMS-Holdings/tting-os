//! `app.sqlite` · `memory.sqlite` 를 색인 원본으로 읽는다. 색인 키는 `<원본>:<표>:<outbox 행 키>`.

use async_trait::async_trait;
use rusqlite::{Connection, OptionalExtension};
use tting_os_base::text::clip;
use tting_os_base::{AppError, AppResult};
use tting_os_db::{DbFile, Store, db_err};

use crate::indexer::{Item, OutboxRow, OutboxSource};
use crate::rrf::Bucket;
use crate::text::Doc;

const EMBED_CHARS: usize = 2000;

/// 색인하는 표 하나. `select` 는 (행 키, 종류, 제목, 본문, 시각 ms, 버킷) 을 내고, 뒤에 붙는 조건으로 거른다.
struct Table {
    name: &'static str,
    select: &'static str,
    key_expr: &'static str,
    embed: bool,
}

const APP_TABLES: &[Table] = &[
    Table {
        name: "chat_messages",
        select: "SELECT session_id || '/' || seq, 'message', '', coalesce(text, ''), at, 'chat'
                   FROM chat_messages WHERE role IN ('user', 'assistant')",
        key_expr: "session_id || '/' || seq",
        embed: false,
    },
    Table {
        name: "items",
        select: "SELECT id, kind, coalesce(title, ''), coalesce(body, ''),
                        coalesce(updated_at, created_at, inserted_at), 'work'
                   FROM items WHERE 1 = 1",
        key_expr: "id",
        embed: true,
    },
    Table {
        name: "runs",
        select: "SELECT id, 'run', coalesce(draft_title, note, ''),
                        trim(coalesce(summary, '') || ' ' || coalesce(plan, '')), updated_at, 'episode'
                   FROM runs WHERE 1 = 1",
        key_expr: "id",
        embed: false,
    },
];

const MEMORY_TABLES: &[Table] = &[Table {
    name: "items",
    select: "SELECT id, kind, coalesce(title, ''), coalesce(body, ''),
                    coalesce(observed_at, updated_at, created_at, inserted_at),
                    CASE WHEN kind IN ('task', 'issue', 'pr') THEN 'work'
                         WHEN kind = 'message' THEN 'chat' ELSE 'episode' END
               FROM items WHERE 1 = 1",
    key_expr: "id",
    embed: false,
}];

pub struct SqliteSource {
    store: Store,
    tables: &'static [Table],
}

impl SqliteSource {
    pub fn new(store: Store) -> Self {
        let tables = match store.file() {
            DbFile::App => APP_TABLES,
            DbFile::Memory => MEMORY_TABLES,
        };
        Self { store, tables }
    }

    fn table(&self, name: &str) -> Option<&'static Table> {
        self.tables.iter().find(|t| t.name == name)
    }
}

type Row = (String, String, String, String, i64, String);

fn rows(c: &Connection, sql: &str, args: impl rusqlite::Params) -> AppResult<Vec<Row>> {
    let mut st = c.prepare_cached(sql).map_err(db_err)?;
    let it = st
        .query_map(args, |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, Option<i64>>(4)?.unwrap_or_default(),
                r.get(5)?,
            ))
        })
        .map_err(db_err)?;
    it.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

fn bucket(s: &str) -> Bucket {
    match s {
        "work" => Bucket::Work,
        "chat" => Bucket::Chat,
        "knowledge" => Bucket::Knowledge,
        _ => Bucket::Episode,
    }
}

fn item(source: &str, t: &Table, r: Row) -> Item {
    let (row_key, kind, title, body, at, b) = r;
    let key = format!("{source}:{}:{row_key}", t.name);
    let embed_text = (t.embed && !(title.is_empty() && body.is_empty()))
        .then(|| clip(&format!("{title}\n{body}"), EMBED_CHARS));
    Item {
        doc: Some(Doc {
            id: key.clone(),
            kind,
            bucket: bucket(&b),
            title,
            body,
            lang: None,
            at,
        }),
        key,
        embed_text,
        node: None,
        edges: Vec::new(),
    }
}

#[async_trait]
impl OutboxSource for SqliteSource {
    fn name(&self) -> &str {
        self.store.file().name()
    }

    async fn head(&self) -> AppResult<i64> {
        self.store
            .read(|c| {
                c.query_row(
                    "SELECT seq FROM sqlite_sequence WHERE name = 'outbox'",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .optional()
                .map(Option::unwrap_or_default)
                .map_err(db_err)
            })
            .await
    }

    async fn since(&self, after: i64, limit: usize) -> AppResult<Vec<OutboxRow>> {
        let source = self.name().to_string();
        Ok(self
            .store
            .outbox_since(after, limit)
            .await?
            .into_iter()
            .map(|r| OutboxRow {
                seq: r.seq,
                key: format!("{source}:{}:{}", r.table, r.key),
            })
            .collect())
    }

    async fn ack(&self, upto: i64) -> AppResult<()> {
        if self.store.is_writable() {
            self.store.outbox_ack(upto).await?;
        }
        Ok(())
    }

    async fn load(&self, key: &str) -> AppResult<Option<Item>> {
        let mut parts = key.splitn(3, ':');
        let (Some(_), Some(table), Some(row_key)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(AppError::internal(format!("index key {key}")));
        };
        let Some(t) = self.table(table) else {
            return Ok(None);
        };
        let source = self.name().to_string();
        let row_key = row_key.to_string();
        let sql = format!("{} AND {} = ?1", t.select, t.key_expr);
        self.store
            .read(move |c| {
                Ok(rows(c, &sql, [&row_key])?
                    .pop()
                    .map(|r| item(&source, t, r)))
            })
            .await
    }

    async fn scan(&self, after: Option<&str>, limit: usize) -> AppResult<Vec<Item>> {
        let source = self.name().to_string();
        let tables = self.tables;
        let after = after.map(str::to_string);
        self.store
            .read(move |c| {
                let mut out = Vec::new();
                for t in tables {
                    let prefix = format!("{source}:{}:", t.name);
                    let from = match after.as_deref() {
                        Some(a) if a.starts_with(&prefix) => a[prefix.len()..].to_string(),
                        Some(a) if a > prefix.as_str() => continue,
                        _ => String::new(),
                    };
                    let left = limit - out.len();
                    let sql = format!(
                        "{} AND {k} > ?1 ORDER BY {k} LIMIT ?2",
                        t.select,
                        k = t.key_expr
                    );
                    out.extend(
                        rows(c, &sql, (&from, left as i64))?
                            .into_iter()
                            .map(|r| item(&source, t, r)),
                    );
                    if out.len() >= limit {
                        break;
                    }
                }
                Ok(out)
            })
            .await
    }
}

/// memory-server 가 부른다: 색인기가 manifest 에 남긴 번호까지 `memory.sqlite` outbox 를 지운다.
pub async fn trim_acked(store: &Store, index_dir: &std::path::Path) -> AppResult<usize> {
    let Some(m) = crate::manifest::Manifest::read(&index_dir.join("manifest.json"))? else {
        return Ok(0);
    };
    let upto = m.cursor(store.file().name());
    if upto == 0 {
        return Ok(0);
    }
    store.outbox_ack(upto).await
}
