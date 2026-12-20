//! config.yml 의 바뀐 줄만 고친다. 주석·키 순서는 그대로 두고,
//! `revision`(파일 해시)이 다르면 사용자가 에디터로 막 고친 것으로 보고 거부한다.

use std::path::Path;

use serde_yaml::Value;
use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex};

use crate::Paths;

#[derive(Debug, Clone)]
pub enum EditOp {
    Set {
        path: Vec<String>,
        value: Value,
    },
    /// 경로의 키를 지운다 (`Default` 버튼 → 기본값 복원).
    Delete {
        path: Vec<String>,
    },
}

impl EditOp {
    pub fn set(path: &[&str], value: impl Into<Value>) -> Self {
        Self::Set {
            path: path.iter().map(|s| s.to_string()).collect(),
            value: value.into(),
        }
    }
    pub fn delete(path: &[&str]) -> Self {
        Self::Delete {
            path: path.iter().map(|s| s.to_string()).collect(),
        }
    }
}

pub fn revision_of(text: &str) -> String {
    sha256_hex(text)[..16].to_string()
}

pub fn edit_config_file(
    paths: &Paths,
    revision: Option<&str>,
    ops: &[EditOp],
) -> AppResult<String> {
    let file = paths.config_file();
    let current = std::fs::read_to_string(&file).unwrap_or_default();
    check_revision(&current, revision)?;
    for op in ops {
        if let EditOp::Set { value, .. } = op {
            reject_secret(&serde_yaml::to_string(value).unwrap_or_default())?;
        }
    }
    let next = edit_yaml_text(&current, ops)?;
    crate::parse(&next)?;
    write_atomic(&file, &next)?;
    Ok(revision_of(&next))
}

/// 원문 통째로 바꾼다 (Settings → 고급 → 설정 파일). 파싱 · 비밀 검사를 거친다.
pub fn replace_config_file(paths: &Paths, revision: Option<&str>, text: &str) -> AppResult<String> {
    let file = paths.config_file();
    let current = std::fs::read_to_string(&file).unwrap_or_default();
    check_revision(&current, revision)?;
    reject_secret(text)?;
    crate::parse(text)?;
    let mut next = text.to_string();
    if !next.ends_with('\n') {
        next.push('\n');
    }
    write_atomic(&file, &next)?;
    Ok(revision_of(&next))
}

fn check_revision(current: &str, revision: Option<&str>) -> AppResult<()> {
    if let Some(rev) = revision
        && rev != revision_of(current)
    {
        return Err(
            AppError::conflict("config.yml changed in the meantime; reload and retry")
                .with_key("server.error.conflict", Default::default()),
        );
    }
    Ok(())
}

fn reject_secret(text: &str) -> AppResult<()> {
    if tting_task_manager_scrub::has_secret(text) {
        return Err(AppError::invalid("secret_in_config")
            .with_key("server.error.secret_in_config", Default::default()));
    }
    Ok(())
}

fn write_atomic(file: &Path, text: &str) -> AppResult<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    let tmp = file.with_extension("yml.tmp");
    std::fs::write(&tmp, text).map_err(AppError::internal)?;
    std::fs::rename(&tmp, file).map_err(AppError::internal)?;
    Ok(())
}

pub(crate) fn edit_yaml_text(text: &str, ops: &[EditOp]) -> AppResult<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for op in ops {
        match op {
            EditOp::Set { path, value } => set(&mut lines, path, value)?,
            EditOp::Delete { path } => {
                expand_inline(&mut lines, path)?;
                delete(&mut lines, path);
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn is_content(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with('#')
}

fn key_of(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with('#') || t.starts_with("- ") {
        return None;
    }
    let colon = t.find(':')?;
    let k = t[..colon].trim().trim_matches('"').trim_matches('\'');
    let rest = &t[colon + 1..];
    if rest.is_empty() || rest.starts_with(' ') {
        Some(k)
    } else {
        None
    }
}

/// 줄 `idx` 의 자식 블록 끝(배타).
fn block_end(lines: &[String], idx: usize) -> usize {
    let ind = indent_of(&lines[idx]);
    let mut end = idx + 1;
    let mut last_content = idx + 1;
    while end < lines.len() {
        let l = &lines[end];
        if is_content(l) {
            if indent_of(l) <= ind && !l.trim_start().starts_with("- ") {
                break;
            }
            if indent_of(l) < ind {
                break;
            }
            last_content = end + 1;
        }
        end += 1;
    }
    last_content.max(idx + 1)
}

fn find(lines: &[String], path: &[String]) -> Vec<usize> {
    let mut found = Vec::new();
    let (mut lo, mut hi, mut parent_ind): (usize, usize, Option<usize>) = (0, lines.len(), None);
    for key in path {
        let mut hit = None;
        let mut child_ind = None;
        for (i, l) in lines.iter().enumerate().take(hi).skip(lo) {
            if !is_content(l) {
                continue;
            }
            let ind = indent_of(l);
            if let Some(p) = parent_ind
                && ind <= p
            {
                continue;
            }
            let want = *child_ind.get_or_insert(ind);
            if ind != want {
                continue;
            }
            if key_of(l) == Some(key.as_str()) {
                hit = Some(i);
                break;
            }
        }
        match hit {
            Some(i) => {
                found.push(i);
                parent_ind = Some(indent_of(&lines[i]));
                lo = i + 1;
                hi = block_end(lines, i);
            }
            None => break,
        }
    }
    found
}

fn render_scalar(v: &Value) -> AppResult<String> {
    // 여러 줄 글은 블록 스칼라로 풀려 `key: value` 한 줄이 깨진다. 큰따옴표 안의 `\n` 으로 한 줄에 쓴다
    if let Value::String(text) = v
        && text.contains('\n')
    {
        return serde_json::to_string(text).map_err(AppError::internal);
    }
    let s = serde_yaml::to_string(v).map_err(AppError::internal)?;
    Ok(s.trim_start_matches("---\n").trim_end().to_string())
}

fn render_entry(key: &str, v: &Value, ind: usize) -> AppResult<Vec<String>> {
    let pad = " ".repeat(ind);
    match v {
        Value::Mapping(m) if !m.is_empty() => {
            let mut out = vec![format!("{pad}{key}:")];
            for (k, vv) in m {
                let k = k
                    .as_str()
                    .ok_or_else(|| AppError::invalid("config keys must be strings"))?;
                out.extend(render_entry(k, vv, ind + 2)?);
            }
            Ok(out)
        }
        Value::Sequence(s) if !s.is_empty() => {
            let body = serde_yaml::to_string(v).map_err(AppError::internal)?;
            let mut out = vec![format!("{pad}{key}:")];
            for l in body.trim_start_matches("---\n").lines() {
                out.push(format!("{pad}  {l}"));
            }
            Ok(out)
        }
        _ => Ok(vec![format!("{pad}{key}: {}", render_scalar(v)?)]),
    }
}

/// 경로 중간이 한 줄 매핑(`key: {a: 1}`)이면 그 안에는 줄을 더할 수 없어 여러 줄로 편다.
fn expand_inline(lines: &mut Vec<String>, path: &[String]) -> AppResult<()> {
    loop {
        let found = find(lines, path);
        let Some(&idx) = found.last().filter(|_| found.len() < path.len()) else {
            return Ok(());
        };
        let line = &lines[idx];
        let raw = line.split_once(':').map_or("", |(_, v)| v.trim());
        if !raw.starts_with('{') {
            return Ok(());
        }
        let Ok(v @ Value::Mapping(_)) = serde_yaml::from_str::<Value>(raw) else {
            return Ok(());
        };
        let ind = indent_of(line);
        let empty = v.as_mapping().is_some_and(serde_yaml::Mapping::is_empty);
        let new = if empty {
            vec![format!("{}{}:", " ".repeat(ind), path[found.len() - 1])]
        } else {
            render_entry(&path[found.len() - 1], &v, ind)?
        };
        lines.splice(idx..idx + 1, new);
        if empty {
            return Ok(());
        }
    }
}

fn set(lines: &mut Vec<String>, path: &[String], value: &Value) -> AppResult<()> {
    if path.is_empty() {
        return Err(AppError::invalid("empty config path"));
    }
    expand_inline(lines, path)?;
    let found = find(lines, path);
    if found.len() == path.len() {
        let idx = *found.last().unwrap();
        let ind = indent_of(&lines[idx]);
        let end = block_end(lines, idx);
        let new = render_entry(path.last().unwrap(), value, ind)?;
        lines.splice(idx..end, new);
        return Ok(());
    }
    // 있는 데까지 내려간 뒤 나머지를 그 블록 끝에 붙인다.
    let (insert_at, ind) = match found.last() {
        Some(&p) => {
            let end = block_end(lines, p);
            let child_ind = lines[p + 1..end]
                .iter()
                .find(|l| is_content(l))
                .map(|l| indent_of(l))
                .unwrap_or(indent_of(&lines[p]) + 2);
            (end, child_ind)
        }
        None => (lines.len(), 0),
    };
    let rest = &path[found.len()..];
    let mut v = value.clone();
    for k in rest[1..].iter().rev() {
        let mut m = serde_yaml::Mapping::new();
        m.insert(Value::String(k.clone()), v);
        v = Value::Mapping(m);
    }
    let new = render_entry(&rest[0], &v, ind)?;
    lines.splice(insert_at..insert_at, new);
    Ok(())
}

fn delete(lines: &mut Vec<String>, path: &[String]) {
    let found = find(lines, path);
    if found.len() == path.len() && !path.is_empty() {
        let idx = *found.last().unwrap();
        let end = block_end(lines, idx);
        lines.drain(idx..end);
    }
}

#[cfg(test)]
mod secret_tests {
    use super::*;

    #[test]
    fn secret_values_are_rejected() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        let token = format!("sk-ant-{}", "a".repeat(30));
        let e = edit_config_file(
            &paths,
            None,
            &[EditOp::set(&["tting", "api_url"], token.as_str())],
        )
        .unwrap_err();
        assert_eq!(e.key(), Some("server.error.secret_in_config"));
        let e = replace_config_file(&paths, None, &format!("language: en\nfoo: {token}\n"))
            .unwrap_err();
        assert_eq!(e.key(), Some("server.error.secret_in_config"));
        assert!(!paths.config_file().exists());
        let rev = replace_config_file(&paths, None, "language: ko\n").unwrap();
        assert_eq!(crate::load(&paths).unwrap().language(), Some("ko"));
        assert!(replace_config_file(&paths, Some("stale"), "language: en\n").is_err());
        replace_config_file(&paths, Some(&rev), "language: en\n").unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "# 설정\nlanguage: ko   # 언어\ndptool:\n  env: alpha\n  # api 는 선택\nmodels:\n  conversation: claude-opus-5-5\n  judge: claude-sonnet-5-5\nvaults:\n  window:\n    title: window\n    default: true\n";

    #[test]
    fn set_existing_scalar_keeps_comments() {
        let out = edit_yaml_text(SRC, &[EditOp::set(&["dptool", "env"], "prod")]).unwrap();
        assert!(out.contains("  env: prod\n"));
        assert!(out.contains("# 설정"));
        assert!(out.contains("  # api 는 선택"));
        assert_eq!(out.lines().count(), SRC.lines().count());
    }

    #[test]
    fn set_missing_nested_appends_inside_parent() {
        let out = edit_yaml_text(
            SRC,
            &[EditOp::set(
                &["dptool", "api", "url"],
                "http://127.0.0.1:7787",
            )],
        )
        .unwrap();
        let c = crate::parse(&out).unwrap();
        let d = c.section("dptool").unwrap();
        assert_eq!(d["api"]["url"], Value::from("http://127.0.0.1:7787"));
        assert_eq!(d["env"], Value::from("alpha"));
    }

    #[test]
    fn set_new_top_level_section() {
        let out = edit_yaml_text(SRC, &[EditOp::set(&["mytool", "env"], "alpha")]).unwrap();
        let c = crate::parse(&out).unwrap();
        assert_eq!(c.section("mytool").unwrap()["env"], Value::from("alpha"));
    }

    #[test]
    fn inline_mappings_open_up() {
        let src = "accounts: {}\nmore:\n  a: {x: 1, y: {z: 2}}  # 메모\n  b: {x: 3}\n";
        let ops = [
            EditOp::set(&["accounts", "one"], "v"),
            EditOp::set(&["more", "a", "y", "w"], 4),
            EditOp::delete(&["more", "a", "x"]),
        ];
        let out = edit_yaml_text(src, &ops).unwrap();
        let v: Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(v["accounts"]["one"], Value::from("v"));
        assert_eq!(v["more"]["a"]["y"]["z"], Value::from(2));
        assert_eq!(v["more"]["a"]["y"]["w"], Value::from(4));
        assert!(v["more"]["a"].get("x").is_none());
        assert!(out.contains("  b: {x: 3}\n"), "건드리지 않은 줄은 그대로");
    }

    #[test]
    fn delete_removes_block() {
        let out = edit_yaml_text(SRC, &[EditOp::delete(&["vaults", "window"])]).unwrap();
        let c = crate::parse(&out).unwrap();
        assert!(c.vaults.is_empty());
        assert!(out.contains("models:"));
    }

    #[test]
    fn revision_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path(), dir.path());
        std::fs::write(paths.config_file(), SRC).unwrap();
        let rev = revision_of(SRC);
        let next =
            edit_config_file(&paths, Some(&rev), &[EditOp::set(&["language"], "en")]).unwrap();
        assert!(edit_config_file(&paths, Some(&rev), &[EditOp::set(&["language"], "ja")]).is_err());
        edit_config_file(&paths, Some(&next), &[EditOp::set(&["language"], "ja")]).unwrap();
        assert_eq!(crate::load(&paths).unwrap().language(), Some("ja"));
    }

    proptest::proptest! {
        /// 어떤 값으로 바꿔도 다시 읽으면 그 값이고, 다른 키는 그대로다.
        #[test]
        fn set_roundtrip(v in "[a-z0-9:_.-]{1,30}") {
            let out = edit_yaml_text(SRC, &[EditOp::set(&["models", "judge"], v.as_str())]).unwrap();
            let c = crate::parse(&out).unwrap();
            proptest::prop_assert_eq!(&c.models.judge, &v);
            proptest::prop_assert_eq!(c.models.conversation.as_str(), "claude-opus-5-5");
            proptest::prop_assert_eq!(&c.section("dptool").unwrap()["env"], &Value::from("alpha"));
        }
    }
}
