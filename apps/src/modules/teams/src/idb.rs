//! Chromium 이 LevelDB 에 담은 IndexedDB. 데이터베이스와 저장소의 이름을 찾고, 고른 저장소의 값만 읽는다.
//! 형식: https://chromium.googlesource.com/chromium/src/+/main/content/browser/indexed_db/docs/leveldb_coding_scheme.md

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::leveldb::{self, Records, Want, unsnap, varint};
use crate::v8;

/// 키의 앞머리가 담은 (데이터베이스, 저장소, 색인) 번호. 키는 이 차례로 놓인다.
type Place = (u64, u64, u64);
/// 저장소의 값이 있는 색인 번호.
const ROWS: u64 = 1;
/// 따로 파일로 뺀 큰 값의 목록이 있는 색인 번호.
const BLOBS: u64 = 3;
const DATABASE_NAME: u8 = 201;
const STORE_META: u8 = 50;
/// Blink 값의 머리표: 버전, 겉싸개, 꼬리표 자리.
const VERSION: u8 = 0xff;
const WRAPPED: u64 = 0x11;
const IN_BLOB: u8 = 1;
const SNAPPED: u8 = 2;
const TRAILER: u8 = 0xfe;
const TRAILER_LEN: usize = 12;
/// 겉싸개 안에 겉싸개가 또 있을 수 있는 만큼.
const WRAPS_MAX: usize = 4;

/// 저장소 하나.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Store {
    db: u64,
    id: u64,
}

#[cfg(test)]
impl Store {
    pub fn new(db: u64, id: u64) -> Self {
        Self { db, id }
    }
    pub fn db(self) -> u64 {
        self.db
    }
    pub fn id(self) -> u64 {
        self.id
    }
}

pub struct Db {
    dir: PathBuf,
    databases: BTreeMap<u64, String>,
    stores: BTreeMap<Store, String>,
}

/// 앞머리와 그 뒤가 시작하는 자리.
fn place(k: &[u8]) -> Option<(Place, usize)> {
    let lens = usize::from(*k.first()?);
    let mut at = 1;
    let mut int = |n: usize| {
        let b = k.get(at..at + n)?;
        at += n;
        Some(b.iter().rev().fold(0u64, |v, c| v << 8 | u64::from(*c)))
    };
    let p = (
        int((lens >> 5) + 1)?,
        int((lens >> 2 & 7) + 1)?,
        int((lens & 3) + 1)?,
    );
    Some((p, at))
}

fn utf16(b: &[u8]) -> String {
    let units = b.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c));
    String::from_utf16_lossy(&units.collect::<Vec<_>>())
}

/// 글자 수가 앞에 붙은 UTF-16 글.
fn sized_utf16(b: &[u8], at: &mut usize) -> Option<String> {
    let n = usize::try_from(varint(b, at)?).ok()?.checked_mul(2)?;
    let s = utf16(b.get(*at..at.checked_add(n)?)?);
    *at += n;
    Some(s)
}

/// 데이터베이스 이름과 저장소 이름.
struct Names;

impl Want for Names {
    fn key(&self, k: &[u8]) -> bool {
        place(k).is_some_and(|((_, store, index), at)| {
            (store, index) == (0, 0) && matches!(k.get(at), Some(&DATABASE_NAME | &STORE_META))
        })
    }

    fn span(&self, after: &[u8], upto: &[u8]) -> bool {
        match (place(after), place(upto)) {
            (Some((a, _)), Some((b, _))) => a.0 < b.0 || (a.1, a.2) == (0, 0),
            _ => true,
        }
    }
}

struct Rows(BTreeSet<Place>);

impl Want for Rows {
    fn key(&self, k: &[u8]) -> bool {
        place(k).is_some_and(|(p, _)| self.0.contains(&p))
    }

    fn span(&self, after: &[u8], upto: &[u8]) -> bool {
        let after = place(after).map_or((0, 0, 0), |(p, _)| p);
        match place(upto) {
            Some((upto, _)) => after <= upto && self.0.range(after..=upto).next().is_some(),
            None => true,
        }
    }
}

impl Db {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let (mut databases, mut stores) = (BTreeMap::new(), BTreeMap::new());
        for (k, v) in leveldb::read(dir, &Names)? {
            let Some(((db, _, _), mut at)) = place(&k) else {
                continue;
            };
            let kind = k[at];
            at += 1;
            if db == 0 && kind == DATABASE_NAME {
                sized_utf16(&k, &mut at); // 사이트 주소
                let id = v.iter().rev().fold(0u64, |n, c| n << 8 | u64::from(*c));
                databases.extend(sized_utf16(&k, &mut at).map(|name| (id, name)));
            } else if db != 0
                && kind == STORE_META
                && let Some(id) = varint(&k, &mut at)
                && k.get(at) == Some(&0)
            {
                stores.insert(Store { db, id }, utf16(&v));
            }
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            databases,
            stores,
        })
    }

    /// (데이터베이스 이름, 저장소 이름, 저장소).
    pub fn stores(&self) -> impl Iterator<Item = (&str, &str, Store)> {
        self.stores.iter().filter_map(|(s, name)| {
            let db = self.databases.get(&s.db)?;
            Some((db.as_str(), name.as_str(), *s))
        })
    }

    /// 고른 저장소의 값. 읽을 수 없는 값은 건너뛴다.
    pub fn rows(&self, stores: &[Store]) -> io::Result<HashMap<Store, Vec<Value>>> {
        let of = |s: &Store| [(s.db, s.id, ROWS), (s.db, s.id, BLOBS)];
        let all = leveldb::read(&self.dir, &Rows(stores.iter().flat_map(of).collect()))?;
        let mut out: HashMap<Store, Vec<Value>> = HashMap::new();
        let mut lost = 0;
        for (k, v) in &all {
            let Some(((db, id, ROWS), at)) = place(k) else {
                continue;
            };
            let read = || {
                let mut p = 0;
                varint(v, &mut p)?; // 데이터베이스가 붙인 판 번호
                self.value(&all, k, at, &v[p..], 0)
            };
            match read() {
                Some(v) => out.entry(Store { db, id }).or_default().push(v),
                None => lost += 1,
            }
        }
        if lost > 0 {
            tracing::debug!(lost, dir = %self.dir.display(), "unreadable IndexedDB values");
        }
        Ok(out)
    }

    /// 겉싸개를 벗기고 읽는다. `key` 는 이 값의 키, `at` 은 앞머리가 끝난 자리.
    fn value(&self, all: &Records, key: &[u8], at: usize, b: &[u8], wraps: usize) -> Option<Value> {
        if b.first() != Some(&VERSION) || wraps > WRAPS_MAX {
            return None;
        }
        let mut p = 1;
        let version = varint(b, &mut p)?;
        if version != WRAPPED {
            // 새 판은 버전 뒤에 꼬리표 자리를 적는다
            if b.get(p) == Some(&TRAILER) {
                p += 1 + TRAILER_LEN;
            }
            return v8::read(b.get(p..)?);
        }
        p += 1;
        let inner = match *b.get(p - 1)? {
            SNAPPED => unsnap(&b[p..]).ok()?,
            IN_BLOB => {
                varint(b, &mut p)?; // 크기
                let n = usize::try_from(varint(b, &mut p)?).ok()?;
                let mut list = key.to_vec();
                // 색인 번호는 앞머리의 마지막 바이트다. 1 과 3 은 길이가 같다
                *list.get_mut(at - 1)? = BLOBS as u8;
                let file = blob_numbers(all.get(&list)?).into_iter().nth(n)?;
                fs::read(self.blob(place(key)?.0.0, file)).ok()?
            }
            _ => return None,
        };
        self.value(all, key, at, &inner, wraps + 1)
    }

    /// `<폴더>.blob/<데이터베이스>/<번호의 둘째 바이트>/<번호>`, 모두 16진수.
    fn blob(&self, db: u64, n: u64) -> PathBuf {
        let mut root = self.dir.with_extension("blob");
        root.push(format!("{db:x}"));
        root.push(format!("{:02x}", n >> 8 & 0xff));
        root.push(format!("{n:x}"));
        root
    }
}

/// 따로 뺀 값들의 파일 번호. 파일 핸들처럼 번호가 없는 것이 나오면 거기서 그친다.
fn blob_numbers(b: &[u8]) -> Vec<u64> {
    let (mut p, mut out) = (0, Vec::new());
    let mut next = || {
        let kind = *b.get(p)?;
        p += 1;
        let n = varint(b, &mut p).filter(|_| kind <= 1)?;
        sized_utf16(b, &mut p)?; // 형식
        varint(b, &mut p)?; // 크기
        if kind == 1 {
            sized_utf16(b, &mut p)?; // 파일 이름
            varint(b, &mut p)?; // 고친 시각
        }
        Some(n)
    };
    while let Some(n) = next() {
        out.push(n);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::disk::Idb;
    use serde_json::json;

    fn all(db: &Db, name: &str) -> Vec<Value> {
        let want: Vec<Store> = db.stores().filter(|s| s.1 == name).map(|s| s.2).collect();
        let mut rows: Vec<Value> = db.rows(&want).unwrap().into_values().flatten().collect();
        rows.sort_by_key(|v| v["id"].to_string());
        rows
    }

    #[test]
    fn finds_stores_by_name_and_reads_only_those() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Idb::default();
        let chats = w.store("Teams:conversation-manager:x", "conversations");
        let far = w.store("Teams:replychain-manager:x", "replychains");
        for i in 0..300 {
            w.put(
                chats,
                &format!("c{i:03}"),
                &json!({"id": format!("c{i:03}"), "title": "주간 회의"}),
            );
            w.put(far, &format!("m{i:03}"), &json!({"id": format!("m{i:03}")}));
        }
        w.put(chats, "c001", &json!({"id": "c001", "title": "새 이름"}));
        w.remove(chats, "c002");
        for tables in [false, true] {
            w.save(dir.path(), tables);
            let db = Db::open(dir.path()).unwrap();
            assert_eq!(db.stores().count(), 2);
            let rows = all(&db, "conversations");
            assert_eq!(rows.len(), 299);
            assert_eq!(rows[1]["title"], "새 이름");
            assert_eq!(all(&db, "replychains").len(), 300);
        }
    }

    #[test]
    fn wrapped_and_external_values() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Idb::default();
        let s = w.store("Teams:replychain-manager:x", "replychains");
        let long = json!({"id": "1", "text": "가나다 ".repeat(20_000)});
        w.put_snapped(s, "1", &long);
        w.put_blob(s, "2", &json!({"id": "2", "text": "큰 값"}));
        w.save(dir.path(), true);
        let rows = all(&Db::open(dir.path()).unwrap(), "replychains");
        assert_eq!(rows, [long, json!({"id": "2", "text": "큰 값"})]);
        // 파일로 뺀 값이 없어졌으면 그 값만 없다
        std::fs::remove_dir_all(dir.path().with_extension("blob")).unwrap();
        assert_eq!(all(&Db::open(dir.path()).unwrap(), "replychains").len(), 1);
    }

    #[test]
    fn numbers_wider_than_a_byte() {
        // db 300, store 5, index 1
        let k = [0b0010_0000, 0x2c, 0x01, 5, 1, 9];
        assert_eq!(place(&k), Some(((300, 5, 1), 5)));
        assert_eq!(place(&k[..3]), None);
        assert_eq!(place(&[]), None);
    }
}
