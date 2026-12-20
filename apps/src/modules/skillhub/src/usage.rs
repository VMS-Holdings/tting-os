//! 에이전트 기록 파일에서 스킬 · MCP 를 쓴 한 번 한 번과 토큰을 읽는다 (`skillhub_files` · `skillhub_events` · `skillhub_tokens` · `skillhub_names`).
//! 기록에서 남기는 것은 이름 · 호출 id · 시각 · 수뿐이다. 글 · 입력 · 경로는 저장하지 않는다.

pub(crate) mod agy;
pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod cursor;
pub(crate) mod gemini;
pub(crate) mod grok;
mod query;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::time::kst_date;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, params};
use tting_task_manager_db::{Ms, Store, all, exec};

use crate::providers::{Homes, PROVIDERS, Provider};

pub(crate) use query::{Filter, Row, Total, days, file_count, first_at, rows, shown_names, totals};

const READ_BUFFER: usize = 1 << 20;
const WRITE_BATCH: usize = 64;
const MAX_WORKERS: usize = 4;
/// 줄마다 덧붙이지 않고 통째로 다시 쓰는 기록 파일.
const REWRITTEN: &str = "json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Skill,
    Mcp,
}

impl Kind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Kind::Skill => "skill",
            Kind::Mcp => "mcp",
        }
    }

    fn parse(s: &str) -> Self {
        if s == Kind::Mcp.id() {
            Kind::Mcp
        } else {
            Kind::Skill
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tokens {
    pub input: i64,
    pub output: i64,
    pub cache_write: i64,
    pub cache_read: i64,
}

impl Tokens {
    /// 캐시 읽기를 뺀, 그 몫으로 새로 쓴 토큰.
    pub(crate) fn spent(&self) -> i64 {
        self.input + self.output + self.cache_write
    }

    fn add(&mut self, t: Tokens) {
        self.input += t.input;
        self.output += t.output;
        self.cache_write += t.cache_write;
        self.cache_read += t.cache_read;
    }
}

/// 사용 한 번.
#[derive(Debug, Clone)]
pub(crate) struct Event {
    pub kind: Kind,
    pub name: String,
    pub tool: String,
    pub at: DateTime<Utc>,
}

/// 기록 파일 한 번 읽기에서 나온 것. 호출 id 가 같으면 한 번이다.
#[derive(Debug, Default)]
pub(crate) struct Delta {
    events: HashMap<String, Event>,
    results: HashMap<String, usize>,
    tokens: HashMap<(Kind, String, NaiveDate), Tokens>,
    names: HashMap<String, String>,
}

impl Delta {
    pub(crate) fn call(
        &mut self,
        call_id: impl Into<String>,
        kind: Kind,
        name: &str,
        tool: &str,
        at: DateTime<Utc>,
    ) {
        if !name.is_empty() {
            self.events.entry(call_id.into()).or_insert_with(|| Event {
                kind,
                name: name.to_string(),
                tool: tool.to_string(),
                at,
            });
        }
    }

    pub(crate) fn result(&mut self, call_id: impl Into<String>, chars: usize) {
        self.results.insert(call_id.into(), chars);
    }

    pub(crate) fn tokens(&mut self, kind: Kind, name: &str, at: DateTime<Utc>, t: Tokens) {
        if !name.is_empty() {
            let key = (kind, name.to_string(), kst_date(at));
            self.tokens.entry(key).or_default().add(t);
        }
    }

    /// 서버 이름을 도구 이름에 들어가는 모양으로 바꾸고, 달라졌으면 원래 이름을 보이는 이름으로 남긴다.
    pub(crate) fn server(&mut self, shown: &str) -> String {
        let name = crate::providers::segment(shown);
        if name != shown.trim() {
            self.names.insert(name.clone(), shown.trim().to_string());
        }
        name
    }

    #[cfg(test)]
    pub(crate) fn calls_of(&self, kind: Kind, name: &str, tool: &str) -> i64 {
        let hit = |e: &&Event| e.kind == kind && e.name == name && e.tool == tool;
        self.events.values().filter(hit).count() as i64
    }

    #[cfg(test)]
    pub(crate) fn tokens_of(&self, kind: Kind, name: &str) -> Tokens {
        let mut sum = Tokens::default();
        for (_, t) in self
            .tokens
            .iter()
            .filter(|((k, n, _), _)| *k == kind && n == name)
        {
            sum.add(*t);
        }
        sum
    }

    #[cfg(test)]
    pub(crate) fn result_chars_of(&self, name: &str, tool: &str) -> i64 {
        self.events
            .iter()
            .filter(|(_, e)| e.kind == Kind::Mcp && e.name == name && e.tool == tool)
            .filter_map(|(id, _)| self.results.get(id))
            .sum::<usize>() as i64
    }

    #[cfg(test)]
    pub(crate) fn shown_name(&self, name: &str) -> Option<&str> {
        self.names.get(name).map(String::as_str)
    }
}

/// 읽을 기록 파일 하나. `carry` 는 지난번에 그 파일의 파서가 남긴 값이다.
pub(crate) struct LogFile<'a> {
    pub path: &'a Path,
    pub modified: DateTime<Utc>,
    pub carry: Option<&'a str>,
}

impl LogFile<'_> {
    pub(crate) fn carried<T: serde::de::DeserializeOwned + Default>(&self) -> T {
        self.carry
            .and_then(|c| serde_json::from_str(c).ok())
            .unwrap_or_default()
    }
}

pub(crate) trait LogParser {
    /// `pos` 는 파일에서 이 줄이 시작하는 자리다. 호출 id 가 없는 기록의 id 를 만드는 데 쓴다.
    fn line(&mut self, line: &[u8], pos: u64, out: &mut Delta);
    /// 다음에 이어 읽을 때 돌려받을 값.
    fn carry(&self) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LogSource {
    pub files: fn(&Homes) -> Vec<PathBuf>,
    pub parser: fn(&LogFile<'_>) -> Box<dyn LogParser>,
}

pub(crate) fn files_in(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(suffix) && p.is_file())
        .collect()
}

pub(crate) fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|t| t.to_utc())
}

/// 글로만 이루어진 도구 결과의 글자 수.
pub(crate) fn text_chars(content: &serde_json::Value) -> usize {
    match content {
        serde_json::Value::String(s) => s.chars().count(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .map(|t| t.chars().count())
            .sum(),
        _ => 0,
    }
}

#[derive(Debug, Clone)]
struct FileRow {
    size: i64,
    mtime: i64,
    offset: i64,
    carry: Option<String>,
}

struct Job {
    provider: Provider,
    path: PathBuf,
    size: i64,
    mtime: i64,
    offset: i64,
    carry: Option<String>,
    parser: fn(&LogFile<'_>) -> Box<dyn LogParser>,
}

struct Parsed {
    provider: Provider,
    path: String,
    row: FileRow,
    delta: Delta,
    bytes: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ScanStats {
    /// 기록 파일 수.
    pub files: usize,
    /// 이번에 새로 읽은 바이트.
    pub bytes: u64,
    /// 이번에 새로 남긴 사용 수.
    pub added: usize,
}

/// `from` 뒤의 끝난 줄만 파서에 넘기고, 마지막으로 끝난 줄의 끝을 돌려준다.
fn read_lines(
    path: &Path,
    from: u64,
    parser: &mut dyn LogParser,
    out: &mut Delta,
) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut reader = BufReader::with_capacity(READ_BUFFER, file);
    let mut line = Vec::new();
    let mut offset = from;
    loop {
        line.clear();
        let n = reader.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            return Ok(offset);
        }
        parser.line(&line[..n - 1], offset, out);
        offset += n as u64;
    }
}

fn read(job: &Job, from: u64, parser: &mut dyn LogParser, out: &mut Delta) -> std::io::Result<u64> {
    if job.path.extension().is_some_and(|e| e == REWRITTEN) {
        let whole = std::fs::read(&job.path)?;
        parser.line(&whole, 0, out);
        return Ok(whole.len() as u64);
    }
    read_lines(&job.path, from, parser, out)
}

fn run(job: Job) -> Parsed {
    // 줄어든 파일은 어디까지 셌는지 알 수 없다. 토큰을 두 번 세지 않게 지금 끝에서 다시 시작한다.
    let from = if job.offset > job.size {
        tracing::debug!(path = %job.path.display(), "usage log shrank, resuming at its end");
        job.size
    } else {
        job.offset
    };
    let modified = tting_task_manager_db::from_ms(job.mtime).unwrap_or_else(Utc::now);
    let mut parser = (job.parser)(&LogFile {
        path: &job.path,
        modified,
        carry: job.carry.as_deref(),
    });
    let mut delta = Delta::default();
    let end = match read(&job, from as u64, parser.as_mut(), &mut delta) {
        Ok(end) => end as i64,
        Err(e) => {
            tracing::debug!(path = %job.path.display(), error = %e, "usage log not readable");
            delta = Delta::default();
            from
        }
    };
    Parsed {
        provider: job.provider,
        path: job.path.to_string_lossy().into_owned(),
        row: FileRow {
            size: job.size,
            mtime: job.mtime,
            offset: end,
            carry: parser.carry(),
        },
        delta,
        bytes: (end - from).max(0) as u64,
    }
}

fn stat(path: &Path) -> Option<(i64, i64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = DateTime::<Utc>::from(meta.modified().ok()?).timestamp_millis();
    Some((meta.len() as i64, mtime))
}

/// 바뀐 파일만 골라 여러 스레드로 읽는다. 돌려주는 값은 기록 파일 수.
fn parse_all(
    homes: &Homes,
    known: &HashMap<String, FileRow>,
    tx: &tokio::sync::mpsc::Sender<Parsed>,
) -> usize {
    let mut listed = 0;
    let mut jobs = Vec::new();
    for provider in PROVIDERS {
        let agent = provider.agent();
        if !agent.installed(homes) {
            continue;
        }
        let source = agent.logs();
        for path in (source.files)(homes) {
            let Some((size, mtime)) = stat(&path) else {
                continue;
            };
            listed += 1;
            let seen = known.get(path.to_string_lossy().as_ref());
            if seen.is_some_and(|r| r.size == size && r.mtime == mtime) {
                continue;
            }
            jobs.push(Job {
                provider,
                path,
                size,
                mtime,
                offset: seen.map_or(0, |r| r.offset),
                carry: seen.and_then(|r| r.carry.clone()),
                parser: source.parser,
            });
        }
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_WORKERS)
        .min(jobs.len().max(1));
    let queue = Mutex::new(jobs.into_iter());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let next = queue.lock().expect("usage jobs lock").next();
                    let Some(job) = next else { break };
                    if tx.blocking_send(run(job)).is_err() {
                        break;
                    }
                }
            });
        }
    });
    listed
}

fn load_files(c: &Connection) -> AppResult<HashMap<String, FileRow>> {
    let rows = all(
        c,
        "SELECT path, size, mtime, offset, carry FROM skillhub_files",
        [],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                FileRow {
                    size: r.get(1)?,
                    mtime: r.get(2)?,
                    offset: r.get(3)?,
                    carry: r.get(4)?,
                },
            ))
        },
    )?;
    Ok(rows.into_iter().collect())
}

/// 이름을 바꾸기 전에 띄운 에이전트 세션은 끝날 때까지 옛 이름으로 적는다. 그 기록도 새 이름 아래에 쌓는다.
fn current(name: &str) -> std::borrow::Cow<'_, str> {
    tting_task_manager_base::legacy::server_name(name).map_or(name.into(), Into::into)
}

/// 사용 한 번을 남긴다. 이미 있는 호출 id 면 아무것도 하지 않고 false.
pub(crate) fn add_event(
    c: &Connection,
    provider: &str,
    call_id: &str,
    e: &Event,
) -> AppResult<bool> {
    let added = exec(
        c,
        "INSERT INTO skillhub_events (provider, call_id, kind, name, tool, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (provider, call_id) DO NOTHING",
        params![provider, call_id, e.kind.id(), current(&e.name), e.tool, Ms(e.at)],
    )?;
    Ok(added > 0)
}

/// 읽은 자리와 읽은 것을 한 트랜잭션에 쓴다. 중간에 꺼져도 같은 줄의 토큰을 두 번 세지 않는다.
fn apply(c: &Connection, batch: &[Parsed]) -> AppResult<usize> {
    let mut added = 0;
    for p in batch {
        let provider = p.provider.id();
        let mut events: Vec<(&String, &Event)> = p.delta.events.iter().collect();
        events.sort_by_key(|(id, e)| (e.at, *id));
        for (id, e) in events {
            added += usize::from(add_event(c, provider, id, e)?);
        }
        for (id, chars) in &p.delta.results {
            exec(
                c,
                "UPDATE skillhub_events SET result_chars = ?3 WHERE provider = ?1 AND call_id = ?2",
                params![provider, id, *chars as i64],
            )?;
        }
        for ((kind, name, day), t) in &p.delta.tokens {
            exec(
                c,
                "INSERT INTO skillhub_tokens (provider, kind, name, day, input_tokens, output_tokens, cache_write_tokens, cache_read_tokens)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (provider, kind, name, day) DO UPDATE SET
                   input_tokens = input_tokens + excluded.input_tokens,
                   output_tokens = output_tokens + excluded.output_tokens,
                   cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
                   cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens",
                params![provider, kind.id(), current(name), day, t.input, t.output, t.cache_write, t.cache_read],
            )?;
        }
        for (name, display) in &p.delta.names {
            exec(
                c,
                "INSERT INTO skillhub_names (provider, name, display) VALUES (?1, ?2, ?3)
                 ON CONFLICT (provider, name) DO UPDATE SET display = excluded.display",
                params![provider, name, display],
            )?;
        }
        exec(
            c,
            "INSERT INTO skillhub_files (path, provider, size, mtime, offset, carry) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (path) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, offset = excluded.offset, carry = excluded.carry",
            params![p.path, provider, p.row.size, p.row.mtime, p.row.offset, p.row.carry],
        )?;
    }
    Ok(added)
}

/// 설치된 에이전트의 기록 파일을 지난번에 읽은 자리부터 이어 읽는다.
pub(crate) async fn scan(db: &Store, homes: &Homes) -> AppResult<ScanStats> {
    let known = db.read(load_files).await?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Parsed>(WRITE_BATCH);
    let homes = homes.clone();
    let reading = tokio::task::spawn_blocking(move || parse_all(&homes, &known, &tx));
    let mut stats = ScanStats::default();
    let mut batch = Vec::new();
    loop {
        let next = rx.recv().await;
        let done = next.is_none();
        if let Some(p) = next {
            stats.bytes += p.bytes;
            batch.push(p);
        }
        if batch.len() >= WRITE_BATCH || (done && !batch.is_empty()) {
            let rows = std::mem::take(&mut batch);
            stats.added += db.write(move |tx| apply(tx, &rows)).await?;
        }
        if done {
            break;
        }
    }
    stats.files = reading.await.map_err(AppError::internal)?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tting_task_manager_db::DbFile;

    use super::*;

    fn assistant(id: &str, n: usize, block: &str) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-10T03:00:00.000Z","attributionSkill":"pdf","message":{{"id":"{id}","role":"assistant","content":[{block}],"usage":{{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":2,"cache_read_input_tokens":100}}}},"uuid":"u{n}"}}"#
        )
    }

    /// 50MB 쯤의 Claude 기록을 만들어 한 번 읽고, 다시 읽으면 새로 읽는 것이 없음을 본다.
    #[tokio::test]
    async fn reads_a_large_transcript_once() {
        let home = tempfile::tempdir().unwrap();
        let homes = Homes::at(home.path());
        let dir = homes.claude.join("projects").join("-tmp-big");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.jsonl");
        let filler = "x".repeat(16 * 1024);
        let messages = 1000;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        for i in 0..messages {
            let id = format!("msg_{i}");
            let skill = format!(
                r#"{{"type":"tool_use","id":"toolu_s{i}","name":"Skill","input":{{"skill":"pdf"}}}}"#
            );
            let mcp = format!(
                r#"{{"type":"tool_use","id":"toolu_m{i}","name":"mcp__linear__list_issues","input":{{"q":"{filler}"}}}}"#
            );
            writeln!(
                f,
                "{}",
                assistant(&id, i, &format!(r#"{{"type":"text","text":"{filler}"}}"#))
            )
            .unwrap();
            writeln!(f, "{}", assistant(&id, i, &skill)).unwrap();
            writeln!(f, "{}", assistant(&id, i, &mcp)).unwrap();
            writeln!(
                f,
                r#"{{"type":"user","timestamp":"2026-12-10T03:00:01.000Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_m{i}","content":[{{"type":"text","text":"12345678"}}]}}]}}}}"#
            )
            .unwrap();
            writeln!(
                f,
                r#"{{"type":"user","message":{{"role":"user","content":"{filler}"}}}}"#
            )
            .unwrap();
        }
        f.flush().unwrap();
        drop(f);
        let size = std::fs::metadata(&path).unwrap().len();
        assert!(size > 45 * 1024 * 1024, "{size}");

        let db = tting_task_manager_testkit::sqlite(DbFile::App).await;
        let first = scan(&db, &homes).await.unwrap();
        assert_eq!((first.files, first.bytes), (1, size));
        let second = scan(&db, &homes).await.unwrap();
        assert_eq!((second.files, second.bytes, second.added), (1, 0, 0));

        let rows = db.read(|c| totals(c, kst_date(Utc::now()))).await.unwrap();
        let skill = |spent: bool| {
            let mut rows = rows.iter().filter(|t| t.kind == Kind::Skill);
            rows.find(|t| (t.calls == 0) == spent).unwrap()
        };
        assert_eq!(
            (skill(false).name.as_str(), skill(false).calls),
            ("pdf", messages as i64)
        );
        assert_eq!(
            skill(true).tokens,
            Tokens {
                input: 10 * messages as i64,
                output: 5 * messages as i64,
                cache_write: 2 * messages as i64,
                cache_read: 100 * messages as i64,
            },
            "a message written as three lines is counted once"
        );
        let tool = rows.iter().find(|t| t.tool == "list_issues").unwrap();
        assert_eq!(
            (tool.name.as_str(), tool.calls),
            ("linear", messages as i64)
        );
        assert_eq!(tool.result_chars, 8 * messages as i64);

        // 덧붙은 줄만 읽고, 끝나지 않은 줄은 다음으로 미룬다.
        let more = assistant(
            "msg_new",
            0,
            r#"{"type":"tool_use","id":"toolu_x","name":"Skill","input":{"skill":"pdf"}}"#,
        );
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        write!(f, "{more}\n{}", &more[..40]).unwrap();
        drop(f);
        let third = scan(&db, &homes).await.unwrap();
        assert_eq!((third.bytes, third.added), (more.len() as u64 + 1, 1));
    }

    #[tokio::test]
    async fn a_shrunk_file_resumes_at_its_end() {
        let home = tempfile::tempdir().unwrap();
        let homes = Homes::at(home.path());
        let dir = homes.claude.join("projects").join("-tmp-p");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.jsonl");
        let call = |n: usize| {
            assistant(
                &format!("m{n}"),
                n,
                &format!(
                    r#"{{"type":"tool_use","id":"t{n}","name":"Skill","input":{{"skill":"pdf"}}}}"#
                ),
            )
        };
        std::fs::write(&path, format!("{}\n{}\n", call(1), call(2))).unwrap();
        let db = tting_task_manager_testkit::sqlite(DbFile::App).await;
        scan(&db, &homes).await.unwrap();
        std::fs::write(&path, format!("{}\n", call(3))).unwrap();
        assert_eq!(scan(&db, &homes).await.unwrap().bytes, 0);
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        writeln!(f, "{}", call(4)).unwrap();
        drop(f);
        scan(&db, &homes).await.unwrap();
        let rows = db.read(|c| totals(c, kst_date(Utc::now()))).await.unwrap();
        assert_eq!(rows.iter().map(|t| t.calls).sum::<i64>(), 3);
        let n: i64 = db.read(file_count).await.unwrap();
        assert_eq!(n, 1);
    }

    /// 대화를 이어받으면 지난 줄이 새 파일에 그대로 복사된다. 결과는 호출보다 나중 읽기에 올 수 있다.
    #[tokio::test]
    async fn a_call_is_one_row_however_often_it_is_read() {
        let home = tempfile::tempdir().unwrap();
        let homes = Homes::at(home.path());
        let dir = homes.claude.join("projects").join("-tmp-p");
        std::fs::create_dir_all(&dir).unwrap();
        let call = assistant(
            "m1",
            1,
            r#"{"type":"tool_use","id":"toolu_1","name":"mcp__linear__list","input":{}}"#,
        );
        let result = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"12345"}]}}"#;
        let first = dir.join("a.jsonl");
        std::fs::write(&first, format!("{call}\n")).unwrap();
        let db = tting_task_manager_testkit::sqlite(DbFile::App).await;
        assert_eq!(scan(&db, &homes).await.unwrap().added, 1);

        std::fs::write(&first, format!("{call}\n{result}\n")).unwrap();
        std::fs::write(dir.join("b.jsonl"), format!("{call}\n{result}\n")).unwrap();
        assert_eq!(scan(&db, &homes).await.unwrap().added, 0);
        let rows = db.read(|c| totals(c, kst_date(Utc::now()))).await.unwrap();
        let used: Vec<(i64, i64)> = rows.iter().map(|t| (t.calls, t.result_chars)).collect();
        assert_eq!(
            used.iter().filter(|u| u.0 > 0).collect::<Vec<_>>(),
            [&(1, 5)]
        );
    }

    #[tokio::test]
    async fn a_rewritten_file_is_read_whole_every_time() {
        let home = tempfile::tempdir().unwrap();
        let homes = Homes::at(home.path());
        let dir = homes.gemini.join("tmp/p/chats");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session-1.json");
        let sample = include_str!("../tests/fixtures/gemini-session.json");
        let db = tting_task_manager_testkit::sqlite(DbFile::App).await;
        std::fs::write(&path, &sample[..sample.len() / 2]).unwrap();
        assert_eq!(scan(&db, &homes).await.unwrap().added, 0, "cut short");
        std::fs::write(&path, sample).unwrap();
        assert_eq!(scan(&db, &homes).await.unwrap().added, 3);
        std::fs::write(&path, sample.replace("\"done\"", "\"all done\"")).unwrap();
        assert_eq!(scan(&db, &homes).await.unwrap().added, 0);
    }
}
