//! 에이전트 기록 파일에서 스킬 · MCP 호출과 토큰을 센다 (`skillhub_files` · `skillhub_usage` · `skillhub_names`).
//! 기록에서 남기는 것은 이름 · 수 · 날짜뿐이다. 글 · 입력 · 경로는 저장하지 않는다.

pub(crate) mod agy;
pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod grok;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, NaiveDate, Utc};
use tting_os_base::time::kst_date;
use tting_os_base::{AppError, AppResult};
use tting_os_db::rusqlite::{Connection, params};
use tting_os_db::{Ms, Store, all, exec, scalar};

use crate::providers::{Homes, PROVIDERS, Provider};

const READ_BUFFER: usize = 1 << 20;
const WRITE_BATCH: usize = 64;
const MAX_WORKERS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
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
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    kind: Kind,
    name: String,
    tool: String,
    day: NaiveDate,
}

#[derive(Debug, Clone, Default)]
struct Counters {
    calls: i64,
    tokens: Tokens,
    result_chars: i64,
    last_at: Option<DateTime<Utc>>,
}

/// 기록 파일 한 번 읽기에서 늘어난 양.
#[derive(Debug, Default)]
pub(crate) struct Delta {
    rows: HashMap<Key, Counters>,
    names: HashMap<String, String>,
}

impl Delta {
    fn row(&mut self, kind: Kind, name: &str, tool: &str, at: DateTime<Utc>) -> &mut Counters {
        let key = Key {
            kind,
            name: name.to_string(),
            tool: tool.to_string(),
            day: kst_date(at),
        };
        let c = self.rows.entry(key).or_default();
        c.last_at = c.last_at.max(Some(at));
        c
    }

    pub(crate) fn call(&mut self, kind: Kind, name: &str, tool: &str, at: DateTime<Utc>) {
        if !name.is_empty() {
            self.row(kind, name, tool, at).calls += 1;
        }
    }

    pub(crate) fn tokens(&mut self, kind: Kind, name: &str, at: DateTime<Utc>, t: Tokens) {
        if name.is_empty() {
            return;
        }
        let c = &mut self.row(kind, name, "", at).tokens;
        c.input += t.input;
        c.output += t.output;
        c.cache_write += t.cache_write;
        c.cache_read += t.cache_read;
    }

    pub(crate) fn result(&mut self, server: &str, tool: &str, at: DateTime<Utc>, chars: usize) {
        self.row(Kind::Mcp, server, tool, at).result_chars += chars as i64;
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
        self.rows
            .iter()
            .filter(|(k, _)| k.kind == kind && k.name == name && k.tool == tool)
            .map(|(_, c)| c.calls)
            .sum()
    }

    #[cfg(test)]
    pub(crate) fn tokens_of(&self, kind: Kind, name: &str) -> Tokens {
        let mut t = Tokens::default();
        for (k, c) in &self.rows {
            if k.kind == kind && k.name == name {
                t.input += c.tokens.input;
                t.output += c.tokens.output;
                t.cache_write += c.tokens.cache_write;
                t.cache_read += c.tokens.cache_read;
            }
        }
        t
    }

    #[cfg(test)]
    pub(crate) fn result_chars_of(&self, name: &str, tool: &str) -> i64 {
        self.rows
            .iter()
            .filter(|(k, _)| k.kind == Kind::Mcp && k.name == name && k.tool == tool)
            .map(|(_, c)| c.result_chars)
            .sum()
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

pub(crate) trait LogParser {
    fn line(&mut self, line: &[u8], out: &mut Delta);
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

#[derive(Debug, Clone)]
struct FileRow {
    size: i64,
    mtime: i64,
    offset: i64,
    last_msg: Option<String>,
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
        offset += n as u64;
        parser.line(&line[..n - 1], out);
    }
}

fn run(job: Job) -> Parsed {
    // 줄어든 파일은 어디까지 셌는지 알 수 없다. 두 번 세지 않게 지금 끝에서 다시 시작한다.
    let from = if job.offset > job.size {
        tracing::debug!(path = %job.path.display(), "usage log shrank, resuming at its end");
        job.size
    } else {
        job.offset
    };
    let modified = tting_os_db::from_ms(job.mtime).unwrap_or_else(Utc::now);
    let mut parser = (job.parser)(&LogFile {
        path: &job.path,
        modified,
        carry: job.carry.as_deref(),
    });
    let mut delta = Delta::default();
    let end = match read_lines(&job.path, from as u64, parser.as_mut(), &mut delta) {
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
            last_msg: parser.carry().or(job.carry),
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
        let Some(source) = agent.logs().filter(|_| agent.installed(homes)) else {
            continue;
        };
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
                carry: seen.and_then(|r| r.last_msg.clone()),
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
        "SELECT path, size, mtime, offset, last_msg FROM skillhub_files",
        [],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                FileRow {
                    size: r.get(1)?,
                    mtime: r.get(2)?,
                    offset: r.get(3)?,
                    last_msg: r.get(4)?,
                },
            ))
        },
    )?;
    Ok(rows.into_iter().collect())
}

/// 읽은 자리와 센 양을 한 트랜잭션에 쓴다. 중간에 꺼져도 같은 줄을 두 번 세지 않는다.
fn apply(c: &Connection, batch: &[Parsed]) -> AppResult<()> {
    for p in batch {
        for (k, n) in &p.delta.rows {
            exec(
                c,
                "INSERT INTO skillhub_usage (provider, kind, name, tool, day, calls, input_tokens, output_tokens, cache_write_tokens, cache_read_tokens, result_chars, last_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT (provider, kind, name, tool, day) DO UPDATE SET
                   calls = calls + excluded.calls,
                   input_tokens = input_tokens + excluded.input_tokens,
                   output_tokens = output_tokens + excluded.output_tokens,
                   cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
                   cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens,
                   result_chars = result_chars + excluded.result_chars,
                   last_at = max(coalesce(last_at, 0), coalesce(excluded.last_at, 0))",
                params![
                    p.provider.id(),
                    k.kind.id(),
                    k.name,
                    k.tool,
                    k.day,
                    n.calls,
                    n.tokens.input,
                    n.tokens.output,
                    n.tokens.cache_write,
                    n.tokens.cache_read,
                    n.result_chars,
                    n.last_at.map(Ms),
                ],
            )?;
        }
        for (name, display) in &p.delta.names {
            exec(
                c,
                "INSERT INTO skillhub_names (provider, name, display) VALUES (?1, ?2, ?3)
                 ON CONFLICT (provider, name) DO UPDATE SET display = excluded.display",
                params![p.provider.id(), name, display],
            )?;
        }
        exec(
            c,
            "INSERT INTO skillhub_files (path, provider, size, mtime, offset, last_msg) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (path) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, offset = excluded.offset, last_msg = excluded.last_msg",
            params![p.path, p.provider.id(), p.row.size, p.row.mtime, p.row.offset, p.row.last_msg],
        )?;
    }
    Ok(())
}

/// 설치된 에이전트의 기록 파일을 지난번에 읽은 자리부터 이어 읽는다.
pub(crate) async fn scan(db: &Store, homes: &Homes) -> AppResult<ScanStats> {
    let known = db.read(load_files).await?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Parsed>(WRITE_BATCH);
    let homes = homes.clone();
    let reading = tokio::task::spawn_blocking(move || parse_all(&homes, &known, &tx));
    let mut stats = ScanStats::default();
    let mut batch = Vec::new();
    while let Some(p) = rx.recv().await {
        stats.bytes += p.bytes;
        batch.push(p);
        if batch.len() >= WRITE_BATCH {
            let rows = std::mem::take(&mut batch);
            db.write(move |tx| apply(tx, &rows)).await?;
        }
    }
    if !batch.is_empty() {
        db.write(move |tx| apply(tx, &batch)).await?;
    }
    stats.files = reading.await.map_err(AppError::internal)?;
    Ok(stats)
}

pub(crate) fn file_count(c: &Connection) -> AppResult<i64> {
    scalar(c, "SELECT count(*) FROM skillhub_files", [])
}

/// 이름(과 MCP 도구) 하나의 누적.
#[derive(Debug, Clone)]
pub(crate) struct Total {
    pub provider: Provider,
    pub kind: Kind,
    pub name: String,
    pub tool: String,
    pub calls: i64,
    pub calls_recent: i64,
    pub tokens: Tokens,
    pub result_chars: i64,
    pub last_at: Option<DateTime<Utc>>,
}

pub(crate) fn totals(c: &Connection, recent_from: NaiveDate) -> AppResult<Vec<Total>> {
    let rows = all(
        c,
        "SELECT provider, kind, name, tool, sum(calls), sum(CASE WHEN day >= ?1 THEN calls ELSE 0 END),
                sum(input_tokens), sum(output_tokens), sum(cache_write_tokens), sum(cache_read_tokens),
                sum(result_chars), max(last_at)
         FROM skillhub_usage GROUP BY provider, kind, name, tool",
        [recent_from],
        |r| {
            let provider: String = r.get(0)?;
            let kind: String = r.get(1)?;
            let total = Total {
                provider: Provider::Claude,
                kind: if kind == Kind::Mcp.id() { Kind::Mcp } else { Kind::Skill },
                name: r.get(2)?,
                tool: r.get(3)?,
                calls: r.get(4)?,
                calls_recent: r.get(5)?,
                tokens: Tokens {
                    input: r.get(6)?,
                    output: r.get(7)?,
                    cache_write: r.get(8)?,
                    cache_read: r.get(9)?,
                },
                result_chars: r.get(10)?,
                last_at: r.get::<_, Option<Ms>>(11)?.map(|m| m.0),
            };
            Ok(Provider::parse(&provider).map(|provider| Total { provider, ..total }))
        },
    )?;
    Ok(rows.into_iter().flatten().collect())
}

pub(crate) fn shown_names(c: &Connection) -> AppResult<HashMap<(Provider, String), String>> {
    let rows = all(
        c,
        "SELECT provider, name, display FROM skillhub_names",
        [],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|(p, name, shown)| Some(((Provider::parse(&p)?, name), shown)))
        .collect())
}

/// 날짜별 호출 수와 쓴 토큰. 기록이 있는 날만 돌려준다.
pub(crate) fn days(
    c: &Connection,
    provider: Provider,
    kind: Kind,
    names: &[String],
    from: NaiveDate,
) -> AppResult<Vec<(NaiveDate, i64, i64)>> {
    all(
        c,
        "SELECT day, sum(calls), sum(input_tokens + output_tokens + cache_write_tokens)
         FROM skillhub_usage
         WHERE provider = ?1 AND kind = ?2 AND day >= ?3 AND name IN (SELECT value FROM json_each(?4))
         GROUP BY day",
        params![provider.id(), kind.id(), from, tting_os_db::Json(names)],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tting_os_db::DbFile;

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

        let db = tting_os_testkit::sqlite(DbFile::App).await;
        let first = scan(&db, &homes).await.unwrap();
        assert_eq!((first.files, first.bytes), (1, size));
        let second = scan(&db, &homes).await.unwrap();
        assert_eq!((second.files, second.bytes), (1, 0));

        let rows = db.read(|c| totals(c, kst_date(Utc::now()))).await.unwrap();
        let skill = rows.iter().find(|t| t.kind == Kind::Skill).unwrap();
        assert_eq!((skill.name.as_str(), skill.calls), ("pdf", messages as i64));
        assert_eq!(
            skill.tokens,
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
        assert_eq!(third.bytes, more.len() as u64 + 1);
        let rows = db.read(|c| totals(c, kst_date(Utc::now()))).await.unwrap();
        let skill = rows.iter().find(|t| t.kind == Kind::Skill).unwrap();
        assert_eq!(skill.calls, messages as i64 + 1);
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
        let db = tting_os_testkit::sqlite(DbFile::App).await;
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
}
