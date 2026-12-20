//! 전문 검색 색인 (`index/search/`). 언어마다 제목 · 본문 필드를 두고 한중일 2-gram 필드를 더한다.

use std::collections::BTreeSet;
use std::ops::Bound;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tantivy::collector::{DocSetCollector, TopDocs};
use tantivy::query::{BooleanQuery, BoostQuery, Occur, Query, RangeQuery, TermQuery, TermSetQuery};
use tantivy::schema::{
    Field, INDEXED, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions,
    Value,
};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};
use tting_task_manager_base::{AppError, AppResult};

use crate::analyzers::{CJK2, LANGS, Lang};
use crate::rrf::Bucket;

const WRITER_HEAP: usize = 50_000_000;
const TITLE_BOOST: f32 = 2.0;
const BODY_BOOST: f32 = 1.0;
const CJK2_BOOST: f32 = 0.3;

/// 색인 한 건. `id` 는 색인 전체에서 유일하다(벡터 · 그래프와 같은 키).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub id: String,
    /// 원본 종류 (`task` · `concept` · `message` …). 거르기에 쓴다.
    pub kind: String,
    pub bucket: Bucket,
    pub title: String,
    pub body: String,
    /// 라틴 글자만 있는 글의 어간 추출 언어. 없으면 영어.
    #[serde(default)]
    pub lang: Option<String>,
    /// UTC 밀리초.
    pub at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Filters {
    #[serde(default)]
    pub buckets: Vec<Bucket>,
    #[serde(default)]
    pub kinds: Vec<String>,
    pub since: Option<i64>,
    pub until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub id: String,
    /// 1부터.
    pub rank: usize,
    pub score: f32,
}

struct Fields {
    id: Field,
    kind: Field,
    bucket: Field,
    at: Field,
    cjk2: Field,
    /// `LANGS` 순서로 (제목, 본문).
    langs: Vec<(Lang, Field, Field)>,
}

pub struct TextIndex {
    index: Index,
    reader: IndexReader,
    /// `None` 이면 읽기만 하는 쪽(memory 모듈)이 연 것.
    writer: Option<Mutex<IndexWriter>>,
    f: Fields,
}

fn analyzed(tokenizer: &str) -> TextOptions {
    TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(tokenizer)
            .set_index_option(IndexRecordOption::WithFreqs),
    )
}

fn schema() -> Schema {
    let mut b = Schema::builder();
    b.add_text_field("id", STRING | STORED);
    b.add_text_field("kind", STRING);
    b.add_text_field("bucket", STRING);
    b.add_i64_field("at", INDEXED);
    b.add_text_field("body_cjk2", analyzed(CJK2));
    for l in LANGS {
        b.add_text_field(&format!("title_{}", l.code()), analyzed(l.code()));
        b.add_text_field(&format!("body_{}", l.code()), analyzed(l.code()));
    }
    b.build()
}

fn fields(s: &Schema) -> AppResult<Fields> {
    let get = |n: &str| s.get_field(n).map_err(AppError::internal);
    let mut langs = Vec::new();
    for l in LANGS {
        langs.push((
            l,
            get(&format!("title_{}", l.code()))?,
            get(&format!("body_{}", l.code()))?,
        ));
    }
    Ok(Fields {
        id: get("id")?,
        kind: get("kind")?,
        bucket: get("bucket")?,
        at: get("at")?,
        cjk2: get("body_cjk2")?,
        langs,
    })
}

impl TextIndex {
    /// 폴더에 색인이 없으면 만들고, 있으면 연다. 스키마가 다르면 오류(다시 만들 대상).
    pub fn open(dir: &Path) -> AppResult<Self> {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
        let dir = tantivy::directory::MmapDirectory::open(dir).map_err(AppError::internal)?;
        let index = Index::open_or_create(dir, schema()).map_err(AppError::internal)?;
        crate::analyzers::register(index.tokenizers())?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(AppError::internal)?;
        let writer = index.writer(WRITER_HEAP).map_err(AppError::internal)?;
        let f = fields(&index.schema())?;
        Ok(Self {
            index,
            reader,
            writer: Some(Mutex::new(writer)),
            f,
        })
    }

    /// 쓰는 프로세스(app-server)가 commit 하면 잠시 뒤 다시 읽는다. 쓰기 잠금을 잡지 않는다.
    pub fn open_read_only(dir: &Path) -> AppResult<Self> {
        let dir = tantivy::directory::MmapDirectory::open(dir).map_err(AppError::internal)?;
        let index = Index::open(dir).map_err(AppError::internal)?;
        crate::analyzers::register(index.tokenizers())?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::OnCommitWithDelay)
            .try_into()
            .map_err(AppError::internal)?;
        let f = fields(&index.schema())?;
        Ok(Self {
            index,
            reader,
            writer: None,
            f,
        })
    }

    fn writer(&self) -> AppResult<std::sync::MutexGuard<'_, IndexWriter>> {
        self.writer
            .as_ref()
            .map(|w| w.lock().expect("text writer lock"))
            .ok_or_else(|| AppError::internal("text index is open read-only"))
    }

    /// 같은 id 를 지우고 넣는다. `commit` 전에는 검색에 보이지 않는다.
    pub fn upsert(&self, d: &Doc) -> AppResult<()> {
        let lang = Lang::detect(&format!("{} {}", d.title, d.body), d.lang.as_deref());
        let mut doc = TantivyDocument::default();
        doc.add_text(self.f.id, &d.id);
        doc.add_text(self.f.kind, &d.kind);
        doc.add_text(self.f.bucket, d.bucket.name());
        doc.add_i64(self.f.at, d.at);
        doc.add_text(self.f.cjk2, format!("{}\n{}", d.title, d.body));
        if let Some((_, title, body)) = self.f.langs.iter().find(|(l, ..)| *l == lang) {
            doc.add_text(*title, &d.title);
            doc.add_text(*body, &d.body);
        }
        let w = self.writer()?;
        w.delete_term(Term::from_field_text(self.f.id, &d.id));
        w.add_document(doc).map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete(&self, id: &str) {
        if let Some(w) = &self.writer {
            w.lock()
                .expect("text writer lock")
                .delete_term(Term::from_field_text(self.f.id, id));
        }
    }

    pub fn commit(&self) -> AppResult<()> {
        self.writer()?.commit().map_err(AppError::internal)?;
        self.reader.reload().map_err(AppError::internal)
    }

    /// 그 종류의 모든 문서 id. 지문 표 없이 색인과 원본을 처음 맞출 때 쓴다.
    pub fn ids_of_kind(&self, kind: &str) -> AppResult<Vec<String>> {
        let searcher = self.reader.searcher();
        let q = TermQuery::new(
            Term::from_field_text(self.f.kind, kind),
            IndexRecordOption::Basic,
        );
        let addrs = searcher
            .search(&q, &DocSetCollector)
            .map_err(AppError::internal)?;
        let mut out = Vec::with_capacity(addrs.len());
        for addr in addrs {
            let doc: TantivyDocument = searcher.doc(addr).map_err(AppError::internal)?;
            if let Some(id) = doc.get_first(self.f.id).and_then(|v| v.as_str()) {
                out.push(id.to_string());
            }
        }
        Ok(out)
    }

    pub fn num_docs(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    fn terms(&self, field: Field, q: &str) -> AppResult<BTreeSet<String>> {
        let mut an = self
            .index
            .tokenizer_for_field(field)
            .map_err(AppError::internal)?;
        let mut ts = an.token_stream(q);
        let mut out = BTreeSet::new();
        while ts.advance() {
            out.insert(ts.token().text.clone());
        }
        Ok(out)
    }

    fn text_query(&self, q: &str) -> AppResult<Vec<(Occur, Box<dyn Query>)>> {
        let mut fields = vec![(self.f.cjk2, CJK2_BOOST)];
        for (_, title, body) in &self.f.langs {
            fields.push((*title, TITLE_BOOST));
            fields.push((*body, BODY_BOOST));
        }
        let mut should: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for (field, boost) in fields {
            for t in self.terms(field, q)? {
                let tq = TermQuery::new(
                    Term::from_field_text(field, &t),
                    IndexRecordOption::WithFreqs,
                );
                should.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(Box::new(tq), boost)),
                ));
            }
        }
        Ok(should)
    }

    /// 질의를 모든 언어 필드와 2-gram 필드에 한꺼번에 던져 BM25 순으로 `k` 개.
    pub fn search(&self, q: &str, filters: &Filters, k: usize) -> AppResult<Vec<Hit>> {
        let should = self.text_query(q)?;
        if should.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        let mut must: Vec<(Occur, Box<dyn Query>)> =
            vec![(Occur::Must, Box::new(BooleanQuery::new(should)))];
        if !filters.buckets.is_empty() {
            let terms = filters
                .buckets
                .iter()
                .map(|b| Term::from_field_text(self.f.bucket, b.name()));
            must.push((Occur::Must, Box::new(TermSetQuery::new(terms))));
        }
        if !filters.kinds.is_empty() {
            let terms = filters
                .kinds
                .iter()
                .map(|k| Term::from_field_text(self.f.kind, k));
            must.push((Occur::Must, Box::new(TermSetQuery::new(terms))));
        }
        if filters.since.is_some() || filters.until.is_some() {
            let bound = |v: Option<i64>| match v {
                Some(v) => Bound::Included(Term::from_field_i64(self.f.at, v)),
                None => Bound::Unbounded,
            };
            must.push((
                Occur::Must,
                Box::new(RangeQuery::new(bound(filters.since), bound(filters.until))),
            ));
        }
        let searcher = self.reader.searcher();
        let top = searcher
            .search(
                &BooleanQuery::new(must),
                &TopDocs::with_limit(k).order_by_score(),
            )
            .map_err(AppError::internal)?;
        let mut hits = Vec::with_capacity(top.len());
        for (score, addr) in top {
            let doc: TantivyDocument = searcher.doc(addr).map_err(AppError::internal)?;
            let Some(id) = doc.get_first(self.f.id).and_then(|v| v.as_str()) else {
                continue;
            };
            hits.push(Hit {
                id: id.to_string(),
                rank: hits.len() + 1,
                score,
            });
        }
        Ok(hits)
    }
}
