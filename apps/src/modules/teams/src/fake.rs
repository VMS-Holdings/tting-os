//! 시험용 Teams.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tting_task_manager_base::AppResult;

use crate::{Account, Sent, Snapshot, State, Status, Teams};

pub struct Fake {
    pub status: Mutex<Status>,
    pub now: Mutex<Snapshot>,
    /// (방 id, 글)
    pub sent: Mutex<Vec<(String, String)>>,
    pub delivery: Mutex<Sent>,
}

impl Default for Fake {
    fn default() -> Self {
        let me = Account {
            id: "t:u".into(),
            name: "Alex Morgan".into(),
            email: Some("alex@example.com".into()),
            org: None,
        };
        Self {
            status: Mutex::new(Status {
                state: State::Ready,
                accessibility: true,
                sends: true,
            }),
            now: Mutex::new(Snapshot {
                accounts: vec![me],
                ..Default::default()
            }),
            sent: Mutex::default(),
            delivery: Mutex::new(Sent::Delivered),
        }
    }
}

#[async_trait]
impl Teams for Fake {
    async fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    async fn read(&self) -> AppResult<Arc<Snapshot>> {
        self.status.lock().unwrap().state.check()?;
        Ok(Arc::new(self.now.lock().unwrap().clone()))
    }

    async fn send(&self, room: &str, text: &str) -> AppResult<Sent> {
        self.status.lock().unwrap().check_send()?;
        self.sent.lock().unwrap().push((room.into(), text.into()));
        Ok(*self.delivery.lock().unwrap())
    }
}

/// 읽는 코드와 따로 쓴 디스크 형식 작성기. 실제 앱이 쓰는 모양을 따른다.
#[cfg(test)]
pub(crate) mod disk {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    use serde_json::Value;

    use crate::idb::Store;

    pub fn varint(out: &mut Vec<u8>, mut n: u64) {
        while n >= 0x80 {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }

    fn sized(out: &mut Vec<u8>, b: &[u8]) {
        varint(out, b.len() as u64);
        out.extend_from_slice(b);
    }

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    fn sized_utf16(out: &mut Vec<u8>, s: &str) {
        varint(out, s.encode_utf16().count() as u64);
        out.extend(utf16(s));
    }

    fn string(out: &mut Vec<u8>, s: &str) {
        if s.chars().all(|c| u32::from(c) < 256) {
            out.push(b'"');
            return sized(out, &s.chars().map(|c| c as u8).collect::<Vec<_>>());
        }
        let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // 두 바이트 글은 짝수 자리에서 시작한다
        let mut head = Vec::new();
        varint(&mut head, b.len() as u64);
        if !(out.len() + 1 + head.len()).is_multiple_of(2) {
            out.push(0);
        }
        out.push(b'c');
        sized(out, &b);
    }

    fn put(out: &mut Vec<u8>, v: &Value) {
        match v {
            Value::Null => out.push(b'0'),
            Value::Bool(b) => out.push(if *b { b'T' } else { b'F' }),
            Value::Number(n) => match n.as_i64().and_then(|n| i32::try_from(n).ok()) {
                Some(n) => {
                    out.push(b'I');
                    varint(out, u64::from(((n << 1) ^ (n >> 31)) as u32));
                }
                None => {
                    out.push(b'N');
                    out.extend(n.as_f64().unwrap().to_le_bytes());
                }
            },
            Value::String(s) => string(out, s),
            Value::Array(a) => {
                out.push(b'A');
                varint(out, a.len() as u64);
                a.iter().for_each(|v| put(out, v));
                out.push(b'$');
                varint(out, 0);
                varint(out, a.len() as u64);
            }
            Value::Object(o) => {
                out.push(b'o');
                for (k, v) in o {
                    string(out, k);
                    put(out, v);
                }
                out.push(b'{');
                varint(out, o.len() as u64);
            }
        }
    }

    /// V8 이 직렬화한 값.
    pub fn v8(v: &Value) -> Vec<u8> {
        let mut out = vec![0xff, 15];
        put(&mut out, v);
        out
    }

    /// Blink 가 머리와 꼬리표 자리를 붙인 값.
    fn blink(v: &Value) -> Vec<u8> {
        let mut out = vec![0xff, 21, 0xfe];
        out.extend([0; 12]);
        out.extend(v8(v));
        out
    }

    #[derive(Default)]
    pub struct LogWriter(Vec<u8>);

    impl LogWriter {
        fn record(&mut self, kind: u8, b: &[u8]) {
            self.0.extend([0; 4]); // 검사값은 읽는 쪽이 보지 않는다
            self.0.extend((b.len() as u16).to_le_bytes());
            self.0.push(kind);
            self.0.extend(b);
        }

        pub fn put(&mut self, seq: u64, key: &[u8], value: Option<&[u8]>) {
            const BLOCK: usize = 32 * 1024;
            let mut b = seq.to_le_bytes().to_vec();
            b.extend(1u32.to_le_bytes());
            b.push(u8::from(value.is_some()));
            sized(&mut b, key);
            if let Some(v) = value {
                sized(&mut b, v);
            }
            let (mut rest, mut first) = (b.as_slice(), true);
            loop {
                let left = BLOCK - self.0.len() % BLOCK;
                if left < 7 {
                    self.0.extend(vec![0; left]);
                    continue;
                }
                let (now, later) = rest.split_at(rest.len().min(left - 7));
                let kind = match (first, later.is_empty()) {
                    (true, true) => 1,
                    (true, false) => 2,
                    (false, false) => 3,
                    (false, true) => 4,
                };
                self.record(kind, now);
                if later.is_empty() {
                    return;
                }
                (rest, first) = (later, false);
            }
        }

        pub fn save(&self, path: &Path) {
            fs::write(path, &self.0).unwrap();
        }
    }

    type Row<'a> = (&'a [u8], u64, Option<&'a [u8]>);

    fn block(rows: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
        let mut b = Vec::new();
        let mut last: &[u8] = &[];
        for (k, v) in rows {
            let shared = k.iter().zip(last).take_while(|(a, b)| a == b).count();
            varint(&mut b, shared as u64);
            varint(&mut b, (k.len() - shared) as u64);
            varint(&mut b, v.len() as u64);
            b.extend(&k[shared..]);
            b.extend(v);
            last = k;
        }
        b.extend(0u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b
    }

    /// 키 순서로 놓인 행을 표 파일로. 블록마다 세 줄이다.
    pub fn table(path: &Path, rows: &[Row<'_>], snappy: bool) {
        let mut out = Vec::new();
        let mut save = |b: Vec<u8>, snappy: bool| {
            let at = out.len() as u64;
            let b = match snappy {
                true => snap::raw::Encoder::new().compress_vec(&b).unwrap(),
                false => b,
            };
            out.extend(&b);
            out.push(u8::from(snappy));
            out.extend([0; 4]);
            let mut h = Vec::new();
            varint(&mut h, at);
            varint(&mut h, b.len() as u64);
            h
        };
        let mut index = Vec::new();
        for part in rows.chunks(3) {
            let of = |(k, seq, v): &Row<'_>| {
                let mut key = k.to_vec();
                key.extend((seq << 8 | u64::from(v.is_some())).to_le_bytes());
                (key, v.unwrap_or_default().to_vec())
            };
            let part: Vec<_> = part.iter().map(of).collect();
            let last = part.last().unwrap().0.clone();
            index.push((last, save(block(&part), snappy)));
        }
        let mut foot = save(block(&[]), false);
        foot.extend(save(block(&index), false));
        foot.resize(40, 0);
        foot.extend(0xdb47_7524_8b80_fb57u64.to_le_bytes());
        out.extend(foot);
        fs::write(path, out).unwrap();
    }

    /// IndexedDB 폴더 하나.
    #[derive(Default)]
    pub struct Idb {
        databases: Vec<String>,
        stores: Vec<(Store, String)>,
        rows: BTreeMap<(u64, u64, u64, Vec<u8>), (u64, Option<Vec<u8>>)>,
        blobs: Vec<(u64, Vec<u8>)>,
        seq: u64,
    }

    fn key(db: u64, store: u64, index: u64, rest: &[u8]) -> Vec<u8> {
        let bytes = |n: u64| (8 - (n | 1).leading_zeros() as usize / 8).max(1);
        let (a, b, c) = (bytes(db), bytes(store), bytes(index));
        let mut k = vec![((a - 1) << 5 | (b - 1) << 2 | (c - 1)) as u8];
        for (n, len) in [(db, a), (store, b), (index, c)] {
            k.extend(&n.to_le_bytes()[..len]);
        }
        k.extend(rest);
        k
    }

    fn row_key(k: &str) -> Vec<u8> {
        let mut out = vec![1];
        sized_utf16(&mut out, k);
        out
    }

    impl Idb {
        fn set(&mut self, at: (u64, u64, u64), rest: Vec<u8>, v: Option<Vec<u8>>) {
            self.seq += 1;
            self.rows.insert((at.0, at.1, at.2, rest), (self.seq, v));
        }

        pub fn store(&mut self, database: &str, name: &str) -> Store {
            let db = match self.databases.iter().position(|d| d == database) {
                Some(i) => i as u64 + 1,
                None => {
                    self.databases.push(database.into());
                    let db = self.databases.len() as u64;
                    let mut k = vec![201];
                    sized_utf16(&mut k, "https_teams.live.com_0@1");
                    sized_utf16(&mut k, database);
                    self.set((0, 0, 0), k, Some(vec![db as u8]));
                    db
                }
            };
            let id = self.stores.iter().filter(|s| s.0.db() == db).count() as u64 + 1;
            let s = Store::new(db, id);
            self.stores.push((s, name.into()));
            self.set((db, 0, 0), vec![50, id as u8, 0], Some(utf16(name)));
            // 이름 말고 다른 정보도 같은 자리에 있다
            self.set((db, 0, 0), vec![50, id as u8, 1], Some(vec![0]));
            s
        }

        fn raw(&mut self, s: Store, k: &str, value: &[u8]) {
            let mut v = vec![1];
            v.extend(value);
            self.set((s.db(), s.id(), 1), row_key(k), Some(v));
        }

        pub fn put(&mut self, s: Store, k: &str, v: &Value) {
            self.raw(s, k, &blink(v));
        }

        pub fn put_snapped(&mut self, s: Store, k: &str, v: &Value) {
            let mut b = vec![0xff, 0x11, 2];
            b.extend(snap::raw::Encoder::new().compress_vec(&blink(v)).unwrap());
            self.raw(s, k, &b);
        }

        /// 값을 따로 파일에 둔다. 앞에 다른 첨부가 하나 있다.
        pub fn put_blob(&mut self, s: Store, k: &str, v: &Value) {
            let b = blink(v);
            let n = 0x1ff + self.blobs.len() as u64;
            let mut list = Vec::new();
            for (n, size) in [(3, 1), (n, b.len() as u64)] {
                list.push(0);
                varint(&mut list, n);
                sized_utf16(&mut list, "");
                varint(&mut list, size);
            }
            let mut wrap = vec![0xff, 0x11, 1];
            varint(&mut wrap, b.len() as u64);
            varint(&mut wrap, 1);
            self.blobs.push((n, b));
            self.set((s.db(), s.id(), 3), row_key(k), Some(list));
            self.raw(s, k, &wrap);
        }

        pub fn remove(&mut self, s: Store, k: &str) {
            self.set((s.db(), s.id(), 1), row_key(k), None);
        }

        /// `tables` 면 표 파일로, 아니면 로그로.
        pub fn save(&self, dir: &Path, tables: bool) {
            let _ = fs::remove_dir_all(dir);
            fs::create_dir_all(dir).unwrap();
            let rows: Vec<(Vec<u8>, u64, &Option<Vec<u8>>)> = self
                .rows
                .iter()
                .map(|((d, s, i, k), (seq, v))| (key(*d, *s, *i, k), *seq, v))
                .collect();
            if tables {
                let rows: Vec<Row<'_>> = rows
                    .iter()
                    .map(|(k, q, v)| (k.as_slice(), *q, v.as_deref()))
                    .collect();
                table(&dir.join("000005.ldb"), &rows, true);
            } else {
                let mut log = LogWriter::default();
                rows.iter()
                    .for_each(|(k, q, v)| log.put(*q, k, v.as_deref()));
                log.save(&dir.join("000003.log"));
            }
            for (n, b) in &self.blobs {
                let to = dir
                    .with_extension("blob")
                    .join("1")
                    .join(format!("{:02x}", n >> 8));
                fs::create_dir_all(&to).unwrap();
                fs::write(to.join(format!("{n:x}")), b).unwrap();
            }
        }
    }
}
