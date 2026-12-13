//! 작은 ICU MessageFormat 파서 · 포매터.

use serde_json::Value;

use crate::Vars;
use crate::plural::plural_category;

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    /// `{name}`
    Arg(String),
    /// 복수형 안의 `#`
    Hash,
    Plural {
        arg: String,
        offset: f64,
        cases: Vec<(String, Vec<Part>)>,
    },
    Select {
        arg: String,
        cases: Vec<(String, Vec<Part>)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

struct P<'a> {
    s: &'a [char],
    i: usize,
}

impl Message {
    pub fn parse(src: &str) -> Result<Self, ParseError> {
        let chars: Vec<char> = src.chars().collect();
        let mut p = P { s: &chars, i: 0 };
        let parts = p.parts(false, false)?;
        if p.i != chars.len() {
            return Err(ParseError(format!("unexpected '}}' at {}", p.i)));
        }
        Ok(Self { parts })
    }

    /// 자리표 이름 전부 (검사기가 `en` 과 비교한다).
    pub fn arg_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_args(&self.parts, &mut out);
        out.sort();
        out.dedup();
        out
    }

    /// 복수형 블록마다 가진 범주 이름 (`=0` 같은 정확한 값은 뺀다).
    pub fn plural_case_sets(&self) -> Vec<Vec<String>> {
        let mut out = Vec::new();
        collect_plurals(&self.parts, &mut out);
        out
    }

    pub fn format(&self, lang: &str, vars: &Vars) -> String {
        let mut out = String::new();
        fmt_parts(&self.parts, lang, vars, None, &mut out);
        out
    }
}

fn collect_args(parts: &[Part], out: &mut Vec<String>) {
    for p in parts {
        match p {
            Part::Arg(a) => out.push(a.clone()),
            Part::Plural { arg, cases, .. } | Part::Select { arg, cases } => {
                out.push(arg.clone());
                for (_, c) in cases {
                    collect_args(c, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_plurals(parts: &[Part], out: &mut Vec<Vec<String>>) {
    for p in parts {
        match p {
            Part::Plural { cases, .. } => {
                out.push(
                    cases
                        .iter()
                        .filter(|(k, _)| !k.starts_with('='))
                        .map(|(k, _)| k.clone())
                        .collect(),
                );
                for (_, c) in cases {
                    collect_plurals(c, out);
                }
            }
            Part::Select { cases, .. } => {
                for (_, c) in cases {
                    collect_plurals(c, out);
                }
            }
            _ => {}
        }
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => format_number(n.as_f64().unwrap_or(0.0)),
        other => other.to_string(),
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn fmt_parts(parts: &[Part], lang: &str, vars: &Vars, hash: Option<f64>, out: &mut String) {
    for p in parts {
        match p {
            Part::Text(t) => out.push_str(t),
            Part::Arg(a) => match vars.get(a) {
                Some(v) => out.push_str(&value_text(v)),
                None => {
                    out.push('{');
                    out.push_str(a);
                    out.push('}');
                }
            },
            Part::Hash => match hash {
                Some(n) => out.push_str(&format_number(n)),
                None => out.push('#'),
            },
            Part::Plural { arg, offset, cases } => {
                let n = vars.get(arg).and_then(Value::as_f64).unwrap_or(0.0);
                let exact = format!("={}", format_number(n));
                let cat = plural_category(lang, n - offset).name();
                let pick = cases
                    .iter()
                    .find(|(k, _)| *k == exact)
                    .or_else(|| cases.iter().find(|(k, _)| k == cat))
                    .or_else(|| cases.iter().find(|(k, _)| k == "other"));
                if let Some((_, c)) = pick {
                    fmt_parts(c, lang, vars, Some(n - offset), out);
                }
            }
            Part::Select { arg, cases } => {
                let v = vars.get(arg).map(value_text).unwrap_or_default();
                let pick = cases
                    .iter()
                    .find(|(k, _)| *k == v)
                    .or_else(|| cases.iter().find(|(k, _)| k == "other"));
                if let Some((_, c)) = pick {
                    fmt_parts(c, lang, vars, hash, out);
                }
            }
        }
    }
}

impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn parts(&mut self, nested: bool, in_plural: bool) -> Result<Vec<Part>, ParseError> {
        let mut out = Vec::new();
        let mut text = String::new();
        while let Some(c) = self.peek() {
            match c {
                '}' if nested => break,
                '}' => return Err(ParseError(format!("unexpected '}}' at {}", self.i))),
                '{' => {
                    if !text.is_empty() {
                        out.push(Part::Text(std::mem::take(&mut text)));
                    }
                    self.i += 1;
                    out.push(self.arg()?);
                }
                '#' if in_plural => {
                    if !text.is_empty() {
                        out.push(Part::Text(std::mem::take(&mut text)));
                    }
                    self.i += 1;
                    out.push(Part::Hash);
                }
                '\'' => {
                    self.i += 1;
                    match self.peek() {
                        Some('\'') => {
                            text.push('\'');
                            self.i += 1;
                        }
                        Some(n) if n == '{' || n == '}' || (n == '#' && in_plural) => {
                            // '…' 사이를 글자 그대로
                            while let Some(q) = self.peek() {
                                self.i += 1;
                                if q == '\'' {
                                    if self.peek() == Some('\'') {
                                        text.push('\'');
                                        self.i += 1;
                                        continue;
                                    }
                                    break;
                                }
                                text.push(q);
                            }
                        }
                        _ => text.push('\''),
                    }
                }
                _ => {
                    text.push(c);
                    self.i += 1;
                }
            }
        }
        if !text.is_empty() {
            out.push(Part::Text(text));
        }
        Ok(out)
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn ident(&mut self) -> Result<String, ParseError> {
        self.ws();
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| !c.is_whitespace() && !matches!(c, ',' | '{' | '}'))
        {
            self.i += 1;
        }
        if start == self.i {
            return Err(ParseError(format!("expected name at {start}")));
        }
        Ok(self.s[start..self.i].iter().collect())
    }

    fn expect(&mut self, c: char) -> Result<(), ParseError> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(ParseError(format!("expected '{c}' at {}", self.i)))
        }
    }

    fn arg(&mut self) -> Result<Part, ParseError> {
        let name = self.ident()?;
        self.ws();
        match self.peek() {
            Some('}') => {
                self.i += 1;
                Ok(Part::Arg(name))
            }
            Some(',') => {
                self.i += 1;
                let kind = self.ident()?;
                match kind.as_str() {
                    "plural" | "select" => {
                        self.expect(',')?;
                        let mut offset = 0.0;
                        let mut cases = Vec::new();
                        loop {
                            self.ws();
                            if self.peek() == Some('}') {
                                self.i += 1;
                                break;
                            }
                            let key = self.ident()?;
                            if let Some(o) = key.strip_prefix("offset:") {
                                offset = o
                                    .parse()
                                    .map_err(|_| ParseError(format!("bad offset {o}")))?;
                                continue;
                            }
                            self.expect('{')?;
                            let body = self.parts(true, kind == "plural")?;
                            self.expect('}')?;
                            cases.push((key, body));
                        }
                        if !cases.iter().any(|(k, _)| k == "other") {
                            return Err(ParseError(format!("{name}: missing 'other'")));
                        }
                        Ok(if kind == "plural" {
                            Part::Plural {
                                arg: name,
                                offset,
                                cases,
                            }
                        } else {
                            Part::Select { arg: name, cases }
                        })
                    }
                    other => Err(ParseError(format!("unsupported type '{other}'"))),
                }
            }
            _ => Err(ParseError(format!("bad argument at {}", self.i))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vars;

    #[test]
    fn plural_and_select() {
        let m = Message::parse(
            "This item needs {count, plural, =0 {nothing} one {# resource} other {# resources}}",
        )
        .unwrap();
        assert_eq!(
            m.format("en", &vars! {"count" => 1}),
            "This item needs 1 resource"
        );
        assert_eq!(
            m.format("en", &vars! {"count" => 3}),
            "This item needs 3 resources"
        );
        assert_eq!(
            m.format("en", &vars! {"count" => 0}),
            "This item needs nothing"
        );
        assert_eq!(m.arg_names(), vec!["count"]);
        let s = Message::parse("{g, select, a {A {x}} other {O}}").unwrap();
        assert_eq!(s.format("en", &vars! {"g" => "a", "x" => 2}), "A 2");
        assert_eq!(s.arg_names(), vec!["g", "x"]);
    }

    #[test]
    fn quotes_and_errors() {
        let m = Message::parse("It''s '{literal}' {x}").unwrap();
        assert_eq!(m.format("en", &vars! {"x" => "ok"}), "It's {literal} ok");
        assert!(Message::parse("{n, plural, one {x}}").is_err());
        assert!(Message::parse("oops }").is_err());
        assert!(Message::parse("{n, number}").is_err());
    }
}
