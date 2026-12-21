//! LevelDB 폴더를 읽기만 한다. 잠금을 잡지 않고, 앱이 쓰는 중이어도 지금 디스크에 있는 데까지 읽는다.
//! 형식: https://github.com/google/leveldb/tree/main/doc

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};

const LOG_BLOCK: usize = 32 * 1024;
const LOG_HEADER: usize = 7;
const FOOTER: usize = 48;
const MAGIC: u64 = 0xdb47_7524_8b80_fb57;
/// 블록 하나가 이보다 크면 깨진 것으로 본다.
const BLOCK_MAX: usize = 64 * 1024 * 1024;
/// 읽는 사이 파일이 정리되면(compaction) 처음부터 다시 읽는다.
const TRIES: usize = 4;

/// 어떤 키를 읽을지. 표 파일은 키 순서라, 있을 수 없는 구간은 읽지 않고 건너뛴다.
pub trait Want {
    fn key(&self, key: &[u8]) -> bool;
    /// `after` 뒤부터 `upto` 까지에 원하는 키가 있을 수 있는가. 처음 구간의 `after` 는 비어 있다.
    fn span(&self, after: &[u8], upto: &[u8]) -> bool;
}

/// 키마다 가장 새 값. 지워진 키는 없다.
pub type Records = HashMap<Vec<u8>, Vec<u8>>;
type Newest = HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>;

pub fn read(dir: &Path, want: &dyn Want) -> io::Result<Records> {
    let mut tries = 1;
    loop {
        match read_once(dir, want) {
            Err(e) if e.kind() == ErrorKind::NotFound && dir.is_dir() && tries < TRIES => {
                tries += 1
            }
            r => return r,
        }
    }
}

fn read_once(dir: &Path, want: &dyn Want) -> io::Result<Records> {
    let mut newest = Newest::new();
    for (path, log) in files(dir)? {
        let r = match log {
            true => read_log(&path, want, &mut newest),
            false => read_table(&path, want, &mut newest),
        };
        match r {
            // 아직 다 쓰지 않은 표 파일이다. 그 내용은 다른 파일에 남아 있다
            Err(e) if is_bad(&e) => {
                tracing::debug!(file = %path.display(), error = %e, "leveldb file skipped")
            }
            r => r?,
        }
    }
    let live = newest.into_iter().filter_map(|(k, (_, v))| Some((k, v?)));
    Ok(live.collect())
}

/// 표와 로그 파일. `.0` 은 경로, `.1` 은 로그인가.
fn files(dir: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let path = e?.path();
        match path.extension().and_then(|x| x.to_str()) {
            Some("log") => out.push((path, true)),
            Some("ldb" | "sst") => out.push((path, false)),
            _ => {}
        }
    }
    Ok(out)
}

fn bad(what: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, what)
}

fn is_bad(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof)
}

pub(crate) fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let c = *b.get(*at)?;
        *at += 1;
        v |= u64::from(c & 0x7f) << shift;
        if c < 0x80 {
            return Some(v);
        }
    }
    None
}

/// 길이가 앞에 붙은 바이트.
fn sized<'a>(b: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let n = usize::try_from(varint(b, at)?).ok()?;
    let s = b.get(*at..at.checked_add(n)?)?;
    *at += n;
    Some(s)
}

fn keep(out: &mut Newest, key: &[u8], seq: u64, value: Option<&[u8]>) {
    if out.get(key).is_none_or(|(had, _)| *had <= seq) {
        out.insert(key.to_vec(), (seq, value.map(<[u8]>::to_vec)));
    }
}

fn read_log(path: &Path, want: &dyn Want, out: &mut Newest) -> io::Result<()> {
    let b = fs::read(path)?;
    let mut joined: Vec<u8> = Vec::new();
    for block in b.chunks(LOG_BLOCK) {
        let mut p = 0;
        while let Some(head) = block.get(p..p + LOG_HEADER) {
            let n = usize::from(u16::from_le_bytes([head[4], head[5]]));
            // 쓰는 중이라 끝이 잘렸다
            let Some(data) = block.get(p + LOG_HEADER..p + LOG_HEADER + n) else {
                return Ok(());
            };
            p += LOG_HEADER + n;
            match head[6] {
                1 => batch(data, want, out).unwrap_or_default(),
                2 => joined = data.to_vec(),
                3 => joined.extend_from_slice(data),
                4 => {
                    joined.extend_from_slice(data);
                    batch(&joined, want, out).unwrap_or_default();
                    joined.clear();
                }
                _ => break,
            }
        }
    }
    Ok(())
}

/// 한 번에 쓴 묶음: 차례 번호 8 · 개수 4 · (종류, 키, 값)….
fn batch(b: &[u8], want: &dyn Want, out: &mut Newest) -> Option<()> {
    let seq = u64::from_le_bytes(b.get(..8)?.try_into().ok()?);
    let count = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?);
    let mut p = 12;
    for i in 0..u64::from(count) {
        let kind = *b.get(p)?;
        p += 1;
        let key = sized(b, &mut p)?;
        let value = match kind {
            1 => Some(sized(b, &mut p)?),
            _ => None,
        };
        if want.key(key) {
            keep(out, key, seq + i, value);
        }
    }
    Some(())
}

fn read_table(path: &Path, want: &dyn Want, out: &mut Newest) -> io::Result<()> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let start = len
        .checked_sub(FOOTER as u64)
        .ok_or_else(|| bad("too short"))?;
    let mut foot = [0u8; FOOTER];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut foot)?;
    if u64::from_le_bytes(foot[40..].try_into().expect("8 bytes")) != MAGIC {
        return Err(bad("not a table"));
    }
    let mut p = 0;
    handle(&foot, &mut p)?; // 이름표 블록은 쓰지 않는다
    let index = block(&mut f, handle(&foot, &mut p)?)?;
    let mut after: Vec<u8> = Vec::new();
    for (key, at) in entries(&index)? {
        let upto = user_key(&key)?.0;
        if want.span(&after, upto) {
            let b = block(&mut f, handle(&index[at], &mut 0)?)?;
            for (key, at) in entries(&b)? {
                let (user, tag) = user_key(&key)?;
                if want.key(user) {
                    keep(out, user, tag >> 8, (tag & 0xff == 1).then(|| &b[at]));
                }
            }
        }
        after = upto.to_vec();
    }
    Ok(())
}

/// 표 안의 키는 뒤 8바이트가 `차례 번호 << 8 | 종류` 다.
fn user_key(k: &[u8]) -> io::Result<(&[u8], u64)> {
    let (user, tag) = k.split_last_chunk::<8>().ok_or_else(|| bad("short key"))?;
    Ok((user, u64::from_le_bytes(*tag)))
}

fn handle(b: &[u8], at: &mut usize) -> io::Result<(u64, usize)> {
    let mut next = || varint(b, at).ok_or_else(|| bad("block handle"));
    let (offset, size) = (next()?, next()?);
    let size = usize::try_from(size).ok().filter(|n| *n <= BLOCK_MAX);
    Ok((offset, size.ok_or_else(|| bad("block size"))?))
}

fn block(f: &mut File, (offset, size): (u64, usize)) -> io::Result<Vec<u8>> {
    let mut b = vec![0; size + 1];
    f.seek(SeekFrom::Start(offset))?;
    f.read_exact(&mut b)?;
    match b.pop() {
        Some(0) => Ok(b),
        Some(1) => unsnap(&b),
        _ => Err(bad("unknown compression")),
    }
}

pub(crate) fn unsnap(b: &[u8]) -> io::Result<Vec<u8>> {
    if snap::raw::decompress_len(b).map_err(|_| bad("snappy"))? > BLOCK_MAX {
        return Err(bad("snappy size"));
    }
    let out = snap::raw::Decoder::new().decompress_vec(b);
    out.map_err(|_| bad("snappy"))
}

/// 블록의 (키, 값이 있는 자리). 키는 앞 키와 겹치는 앞부분이 줄어 있다.
fn entries(b: &[u8]) -> io::Result<Vec<(Vec<u8>, Range<usize>)>> {
    let read = || {
        let (rest, n) = b.split_last_chunk::<4>()?;
        let restarts = usize::try_from(u32::from_le_bytes(*n)).ok()?;
        let end = rest.len().checked_sub(restarts.checked_mul(4)?)?;
        let (mut p, mut key, mut out) = (0, Vec::new(), Vec::new());
        while p < end {
            let mut next = || usize::try_from(varint(b, &mut p)?).ok();
            let (shared, own, value) = (next()?, next()?, next()?);
            let from = p.checked_add(own)?;
            let to = from.checked_add(value)?;
            if shared > key.len() || to > end {
                return None;
            }
            key.truncate(shared);
            key.extend_from_slice(&b[p..from]);
            out.push((key.clone(), from..to));
            p = to;
        }
        Some(out)
    };
    read().ok_or_else(|| bad("block entries"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::disk::{LogWriter, table};

    struct All;
    impl Want for All {
        fn key(&self, _: &[u8]) -> bool {
            true
        }
        fn span(&self, _: &[u8], _: &[u8]) -> bool {
            true
        }
    }

    /// `b` 로 시작하는 키만. 다른 구간은 열어 보면 안 된다.
    struct OnlyB;
    impl Want for OnlyB {
        fn key(&self, k: &[u8]) -> bool {
            k.starts_with(b"b")
        }
        fn span(&self, after: &[u8], upto: &[u8]) -> bool {
            after < b"c".as_slice() && upto >= b"b".as_slice()
        }
    }

    fn get<'a>(r: &'a Records, k: &str) -> Option<&'a str> {
        r.get(k.as_bytes()).map(|v| std::str::from_utf8(v).unwrap())
    }

    #[test]
    fn the_newest_value_wins_across_tables_and_the_log() {
        let dir = tempfile::tempdir().unwrap();
        table(
            &dir.path().join("000005.ldb"),
            &[
                (b"a1", 1, Some(b"old")),
                (b"b1", 2, Some(b"kept")),
                (b"b2", 3, Some(b"gone")),
            ],
            true,
        );
        table(
            &dir.path().join("000006.ldb"),
            &[(b"a1", 9, Some(b"table"))],
            false,
        );
        let mut log = LogWriter::default();
        log.put(10, b"a1", Some(b"log"));
        log.put(11, b"b2", None);
        // 블록 두 개에 걸치는 긴 값
        let long = "x".repeat(LOG_BLOCK + 100);
        log.put(12, b"c1", Some(long.as_bytes()));
        log.save(&dir.path().join("000007.log"));

        let all = read(dir.path(), &All).unwrap();
        assert_eq!(get(&all, "a1"), Some("log"));
        assert_eq!(get(&all, "b1"), Some("kept"));
        assert_eq!(get(&all, "b2"), None, "지운 것은 옛 표에 남아 있어도 없다");
        assert_eq!(get(&all, "c1"), Some(long.as_str()));
        assert_eq!(read(dir.path(), &OnlyB).unwrap().len(), 1);
    }

    #[test]
    fn a_file_still_being_written_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = LogWriter::default();
        log.put(1, b"a", Some(b"1"));
        log.put(2, b"b", Some(b"2"));
        let p = dir.path().join("000003.log");
        log.save(&p);
        let whole = fs::read(&p).unwrap();
        for cut in 0..whole.len() {
            fs::write(&p, &whole[..cut]).unwrap();
            let got = read(dir.path(), &All).unwrap();
            assert!(got.len() <= 1, "마지막 묶음이 잘리면 그것만 없다");
        }
        fs::write(dir.path().join("000004.ldb"), b"half").unwrap();
        fs::write(&p, &whole).unwrap();
        assert_eq!(read(dir.path(), &All).unwrap().len(), 2);
        assert!(read(&dir.path().join("none"), &All).is_err());
    }
}
