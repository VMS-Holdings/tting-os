//! V8 이 직렬화한 값을 JSON 으로. IndexedDB 의 값이 이 형식이다.
//! 형식: https://chromium.googlesource.com/v8/v8/+/main/src/objects/value-serializer.cc

use serde_json::{Map, Number, Value};

use crate::leveldb::varint;

/// 같은 객체를 다시 가리키는 참조를 이만큼까지 따라간다. 자기를 가리키는 객체가 있다.
const REFS_DEEP: usize = 6;
const NESTED: usize = 200;
/// 참조를 펼치다 끝없이 커지지 않게 한다.
const VALUES_MAX: usize = 4_000_000;
/// `ArrayBufferView` 에 깃발이 붙는 첫 판.
const VIEW_FLAGS: u64 = 14;

/// 읽을 수 없는 값이면 `None`.
pub fn read(b: &[u8]) -> Option<Value> {
    let mut r = Reader {
        b,
        p: 0,
        version: 0,
        seen: Vec::new(),
        refs: 0,
        nested: 0,
        left: VALUES_MAX,
    };
    if b.first() == Some(&0xff) {
        r.p = 1;
        r.version = varint(b, &mut r.p)?;
    }
    r.value()
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
    version: u64,
    /// 객체마다 값이 시작하는 자리. 참조는 차례로 가리킨다
    seen: Vec<usize>,
    /// 따라가는 중인 참조의 깊이
    refs: usize,
    nested: usize,
    left: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let c = *self.b.get(self.p)?;
        self.p += 1;
        Some(c)
    }

    fn int(&mut self) -> Option<u64> {
        varint(self.b, &mut self.p)
    }

    fn take(&mut self, n: u64) -> Option<&[u8]> {
        let end = self.p.checked_add(usize::try_from(n).ok()?)?;
        let s = self.b.get(self.p..end)?;
        self.p = end;
        Some(s)
    }

    fn double(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// 다음 값의 표. 자리를 맞추는 0 은 건너뛴다.
    fn tag(&mut self) -> Option<u8> {
        loop {
            match self.byte()? {
                0 => {}
                t => return Some(t),
            }
        }
    }

    fn ends_with(&mut self, end: u8) -> Option<bool> {
        let at = self.p;
        if self.tag()? == end {
            return Some(true);
        }
        self.p = at;
        Some(false)
    }

    fn value(&mut self) -> Option<Value> {
        self.left = self.left.checked_sub(1)?;
        if self.nested >= NESTED {
            return None;
        }
        self.nested += 1;
        let v = self.any();
        self.nested -= 1;
        v
    }

    fn any(&mut self) -> Option<Value> {
        let t = self.tag()?;
        if self.refs == 0 && b"DyxnzsRoAa;'B~".contains(&t) {
            self.seen.push(self.p - 1);
        }
        Some(match t {
            b'_' | b'0' | b'-' => Value::Null,
            b'T' | b'y' => Value::Bool(true),
            b'F' | b'x' => Value::Bool(false),
            b'I' => {
                let n = self.int()?;
                Value::from((n >> 1) as i64 ^ -((n & 1) as i64))
            }
            b'U' => Value::from(self.int()?),
            b'N' | b'n' | b'D' => number(self.double()?),
            b'Z' | b'z' => {
                let n = self.int()? >> 1;
                self.take(n)?;
                Value::Null
            }
            b'"' => {
                let n = self.int()?;
                Value::String(self.take(n)?.iter().map(|c| char::from(*c)).collect())
            }
            b'c' => {
                let n = self.int()?;
                let two = self.take(n)?.as_chunks::<2>().0.iter();
                let units: Vec<u16> = two.map(|c| u16::from_le_bytes(*c)).collect();
                Value::String(String::from_utf16_lossy(&units))
            }
            b'S' => {
                let n = self.int()?;
                Value::String(String::from_utf8_lossy(self.take(n)?).into_owned())
            }
            b's' => self.value()?,
            b'R' => {
                let source = self.value()?;
                self.int()?;
                source
            }
            b'^' => self.again()?,
            b'o' => {
                let o = self.pairs(b'{')?;
                self.int()?;
                Value::Object(o)
            }
            b';' => {
                let o = self.pairs(b':')?;
                self.int()?;
                Value::Object(o)
            }
            // 이가 빠진 배열: 있는 칸만 차례로
            b'a' => {
                self.int()?;
                let o = self.pairs(b'@')?;
                self.int()?;
                self.int()?;
                Value::Array(o.into_iter().map(|(_, v)| v).collect())
            }
            b'A' => {
                let n = self.int()?;
                let mut a = Vec::new();
                for _ in 0..n {
                    a.push(self.value()?);
                }
                self.pairs(b'$')?;
                self.int()?;
                self.int()?;
                Value::Array(a)
            }
            b'\'' => {
                let mut a = Vec::new();
                while !self.ends_with(b',')? {
                    a.push(self.value()?);
                }
                self.int()?;
                Value::Array(a)
            }
            b'B' | b'~' => {
                let n = self.int()?;
                if t == b'~' {
                    self.int()?;
                }
                self.take(n)?;
                self.view()?;
                Value::Null
            }
            _ => return None,
        })
    }

    /// 버퍼 바로 뒤에 그것을 보는 배열이 올 수 있다.
    fn view(&mut self) -> Option<()> {
        let at = self.p;
        if self.tag() != Some(b'V') {
            self.p = at;
            return Some(());
        }
        if self.refs == 0 {
            self.seen.push(at);
        }
        self.byte()?;
        self.int()?;
        self.int()?;
        if self.version >= VIEW_FLAGS {
            self.int()?;
        }
        Some(())
    }

    fn pairs(&mut self, end: u8) -> Option<Map<String, Value>> {
        let mut o = Map::new();
        while !self.ends_with(end)? {
            let key = match self.value()? {
                Value::String(s) => s,
                k => k.to_string(),
            };
            let v = self.value()?;
            o.insert(key, v);
        }
        Some(o)
    }

    /// 앞에 나온 객체. 그 자리로 돌아가 다시 읽는다.
    fn again(&mut self) -> Option<Value> {
        let id = usize::try_from(self.int()?).ok()?;
        let start = *self.seen.get(id)?;
        if self.refs >= REFS_DEEP || self.b.get(start) == Some(&b'V') {
            return Some(Value::Null);
        }
        let back = std::mem::replace(&mut self.p, start);
        self.refs += 1;
        let v = self.value();
        self.refs -= 1;
        self.p = back;
        v
    }
}

fn number(f: f64) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    if f.fract() == 0.0 && f.abs() < EXACT {
        return Value::from(f as i64);
    }
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::disk::v8;
    use serde_json::json;

    #[test]
    fn reads_what_the_writer_writes() {
        let v = json!({
            "text": "안녕 & <b>", "latin": "café", "n": -3, "big": 1_797_843_618_590i64, "f": 1.5,
            "yes": true, "none": null, "list": [1, "two", {"three": [3]}],
        });
        assert_eq!(read(&v8(&v)), Some(v));
    }

    #[test]
    fn repeated_and_circular_references() {
        // {a: {k: 1}, b: ^1, me: ^0}
        let b = b"\xff\x0fo\"\x01ao\"\x01kI\x02{\x01\"\x01b^\x01\"\x02me^\x00{\x03";
        let v = read(b).unwrap();
        assert_eq!(v["b"], json!({"k": 1}));
        assert_eq!(v["me"]["b"], json!({"k": 1}));
    }

    #[test]
    fn other_containers() {
        // 이가 빠진 배열, Map, Set, 버퍼와 그것을 보는 배열 뒤의 값
        assert_eq!(
            read(b"\xff\x0fa\x03I\x00\"\x01xI\x04\"\x01y@\x02\x03"),
            Some(json!(["x", "y"]))
        );
        assert_eq!(read(b"\xff\x0f;\"\x01kT:\x02"), Some(json!({"k": true})));
        assert_eq!(read(b"\xff\x0f'I\x02I\x04,\x02"), Some(json!([1, 2])));
        assert_eq!(
            read(b"\xff\x0fo\"\x01bB\x02\x01\x02VB\x00\x02\x00\"\x01kF{\x02"),
            Some(json!({"b": null, "k": false}))
        );
    }

    #[test]
    fn broken_values_are_none() {
        let b = v8(&json!({"a": [1, 2, "세 번째"]}));
        for cut in 0..b.len() {
            assert_eq!(read(&b[..cut]), None, "{cut}");
        }
        assert_eq!(read(b"\xff\x0f\\"), None);
        assert_eq!(
            read(&[b"\xff\x0f".as_slice(), &b"A\x01".repeat(5000)].concat()),
            None
        );
    }
}
