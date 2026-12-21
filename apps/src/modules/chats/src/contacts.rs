//! macOS 연락처의 이름. 메시지 앱은 번호와 메일 주소만 적어 둔다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tting_task_manager_db::rusqlite::{Connection, Result};

use crate::db;

const FILE: &str = "AddressBook-v22.abcddb";
/// 나라 번호를 빼고 견줄 수 있는 가장 짧은 번호.
const TAIL: usize = 7;

#[derive(Debug, Default)]
pub struct Contacts {
    /// 끝 [`TAIL`] 자리 → (번호, 이름)
    phones: HashMap<String, Vec<(String, String)>>,
    mails: HashMap<String, String>,
}

/// 숫자만. 앞의 0 은 뺀다: `010-1234-5678` 과 `+82 10-1234-5678` 이 같은 번호다.
fn digits(s: &str) -> String {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    d.trim_start_matches('0').to_string()
}

fn tail(d: &str) -> &str {
    &d[d.len().saturating_sub(TAIL)..]
}

/// 한쪽에만 나라 번호가 있어도 같은 번호다.
pub fn same_phone(a: &str, b: &str) -> bool {
    let (a, b) = (digits(a), digits(b));
    let (short, long) = if a.len() < b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    !short.is_empty() && (short == long || (short.len() >= TAIL && long.ends_with(short.as_str())))
}

/// 한글 · 한자 이름은 성을 앞에 붙여 쓴다.
fn full_name(first: &str, last: &str) -> String {
    let cjk = |s: &str| {
        !s.is_empty()
            && s.chars().all(
                |c| matches!(c, '가'..='힣' | '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'),
            )
    };
    match (first.trim(), last.trim()) {
        (f, l) if cjk(f) && cjk(l) => format!("{l}{f}"),
        (f, l) => format!("{f} {l}").trim().to_string(),
    }
}

impl Contacts {
    /// 연락처를 못 읽으면 이름 없이 번호로 보인다.
    pub fn read(dir: &Path) -> Self {
        let mut out = Self::default();
        let accounts = std::fs::read_dir(dir.join("Sources"));
        let accounts = accounts.into_iter().flatten().flatten();
        let files = accounts.map(|e| e.path().join(FILE));
        let files: Vec<PathBuf> = files.chain([dir.join(FILE)]).collect();
        for f in files.iter().filter(|f| f.exists()) {
            let read = db::open(f).map_err(|e| e.to_string());
            if let Err(e) = read.and_then(|c| out.add(&c).map_err(|e| e.to_string())) {
                tracing::debug!(error = %e, "contacts not read");
            }
        }
        out
    }

    fn add(&mut self, c: &Connection) -> Result<()> {
        let of = |table: &str, value: &str| {
            db::all(
                c,
                &format!(
                    "SELECT v.{value}, COALESCE(r.ZFIRSTNAME, ''), COALESCE(r.ZLASTNAME, ''),
                            COALESCE(r.ZNICKNAME, ''), COALESCE(r.ZORGANIZATION, '')
                     FROM {table} v JOIN ZABCDRECORD r ON r.Z_PK = v.ZOWNER WHERE v.{value} IS NOT NULL"
                ),
                |r| {
                    let s = |i| r.get::<_, String>(i);
                    let names = [full_name(&s(1)?, &s(2)?), s(3)?, s(4)?];
                    let name = names.into_iter().find(|n| !n.trim().is_empty());
                    Ok((s(0)?, name.unwrap_or_default()))
                },
            )
        };
        for (number, name) in of("ZABCDPHONENUMBER", "ZFULLNUMBER")? {
            let d = digits(&number);
            if !d.is_empty() && !name.is_empty() {
                let same = self.phones.entry(tail(&d).to_string()).or_default();
                same.push((d, name));
            }
        }
        for (mail, name) in of("ZABCDEMAILADDRESS", "ZADDRESS")? {
            if !name.is_empty() {
                self.mails.insert(mail.trim().to_lowercase(), name);
            }
        }
        Ok(())
    }

    /// 번호나 메일 주소의 이름.
    pub fn name(&self, id: &str) -> Option<&str> {
        if id.contains('@') {
            return self
                .mails
                .get(&id.trim().to_lowercase())
                .map(String::as_str);
        }
        let d = digits(id);
        let near = self.phones.get(tail(&d))?;
        let hit = near.iter().find(|(n, _)| same_phone(n, &d))?;
        Some(&hit.1)
    }

    pub fn name_or<'a>(&'a self, id: &'a str) -> &'a str {
        self.name(id).unwrap_or(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_the_same_with_or_without_its_country() {
        for (a, b, same) in [
            ("+821012345678", "010-1234-5678", true),
            ("+1 (415) 555-0100", "4155550100", true),
            ("1588-1234", "15881234", true),
            ("114", "114", true),
            ("114", "010-1234-5114", false),
            ("+821012345678", "010-9999-5678", false),
            ("", "", false),
        ] {
            assert_eq!(same_phone(a, b), same, "{a} {b}");
        }
    }

    #[test]
    fn names_are_written_the_way_people_write_them() {
        assert_eq!(full_name("민지", "박"), "박민지");
        assert_eq!(full_name("Mina", "Park"), "Mina Park");
        assert_eq!(full_name("", "Park"), "Park");
    }
}
