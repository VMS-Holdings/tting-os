//! 명령이 만든 파일. 도구 입력에 경로가 없어, 명령과 출력에 나온 경로를 보고 명령이 돈 폴더를 훑어 그 사이에 생기거나 바뀐 것을 찾는다.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::made_files::{kind_of, skipped};

const TOOLS: [(&str, &str); 3] = [
    ("Bash", "command"),
    ("PowerShell", "command"),
    ("run_command", "CommandLine"),
];
/// 파일 시스템이 시각을 초로 적기도 한다
const SLACK: Duration = Duration::from_secs(1);
const OUTPUT_MAX: usize = 256 * 1024;
const SCAN_DEPTH: usize = 3;
const SCAN_ENTRIES: usize = 5_000;
/// 훑어서 이보다 많이 나오면 압축을 풀었거나 통째로 내려받은 것이라, 이름이 나온 것만 넣는다
const SCAN_FOUND: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Ran {
    command: String,
    /// 명령이 돌았을 수 있는 폴더: 대화의 폴더, 앞 명령이 옮겨 둔 폴더, 이 명령의 `cd`
    dirs: Vec<PathBuf>,
    since: SystemTime,
    pub(crate) background: bool,
}

impl Ran {
    /// 명령 도구가 시작했다. `at` 은 앞 명령이 끝난 폴더이고, 이 명령의 `cd` 를 따라 옮긴다.
    pub(crate) fn start(tool: &str, input: &Value, cwd: &Path, at: &mut PathBuf) -> Option<Self> {
        let key = TOOLS.iter().find(|(name, _)| *name == tool)?.1;
        let command = input[key].as_str()?.to_owned();
        let mut dirs = vec![cwd.to_path_buf(), at.clone()];
        for to in moves(&command) {
            *at = place(&to, at);
            dirs.push(at.clone());
        }
        if !at.is_dir() {
            *at = cwd.to_path_buf();
        }
        let mut seen = HashSet::new();
        dirs.retain(|d| seen.insert(d.clone()));
        Some(Self {
            command,
            dirs,
            since: SystemTime::now() - SLACK,
            background: input["run_in_background"] == true,
        })
    }

    /// 저장된 도구 줄로 다시 따라간다. 입력이 크면 명령은 줄 글(`이름: 명령`)에만 남는다.
    pub(crate) fn replay(
        tool: &str,
        text: Option<&str>,
        input: &Value,
        cwd: &Path,
        at: &mut PathBuf,
    ) -> Option<Self> {
        Self::start(tool, input, cwd, at).or_else(|| {
            let key = TOOLS.iter().find(|(name, _)| *name == tool)?.1;
            let command = text?.strip_prefix(tool)?.strip_prefix(": ")?;
            Self::start(tool, &serde_json::json!({ key: command }), cwd, at)
        })
    }

    pub(crate) fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    pub(crate) fn since(&self) -> SystemTime {
        self.since
    }

    pub(crate) fn age(&self) -> Duration {
        self.since.elapsed().unwrap_or_default()
    }

    pub(crate) fn shares(&self, other: &Path) -> bool {
        self.dirs
            .iter()
            .any(|d| d.starts_with(other) || other.starts_with(d))
    }

    /// 찾은 파일과, 새로 만든 것인지. `scan` 이 아니면 이름이 나온 것만 본다.
    pub(crate) fn files(&self, output: &str, scan: bool) -> Vec<(PathBuf, bool)> {
        let mut out = BTreeMap::new();
        let end = output.floor_char_boundary(OUTPUT_MAX);
        for name in names(&self.command)
            .into_iter()
            .chain(names(&output[..end]))
        {
            for dir in &self.dirs {
                let p = place(&name, dir);
                if let Some(created) = touched(&p, self.since) {
                    out.insert(p, created);
                }
            }
        }
        if scan {
            let found: Vec<_> = self
                .dirs
                .iter()
                .filter(|d| scannable(d))
                .flat_map(|d| walk(d, self.since))
                .collect();
            if found.len() <= SCAN_FOUND {
                out.extend(found);
            }
        }
        out.into_iter().collect()
    }
}

fn unquote(s: &str) -> String {
    let quoted = |q: char| s.len() > 1 && s.starts_with(q) && s.ends_with(q);
    if quoted('"') || quoted('\'') {
        return s[1..s.len() - 1].to_owned();
    }
    s.replace("\\ ", " ")
}

fn moves(command: &str) -> Vec<String> {
    static CD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?m)(?:^|[;&|(])\s*(?:cd|pushd|Set-Location)\s+("[^"\n]+"|'[^'\n]+'|(?:\\ |[^\s;&|()])+)"#,
        )
        .expect("re")
    });
    CD.captures_iter(command)
        .map(|c| unquote(&c[1]))
        .filter(|d| d != "-" && !d.contains('$'))
        .collect()
}

pub(crate) fn place(name: &str, dir: &Path) -> PathBuf {
    let p = match name.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            tting_task_manager_platform::user_home().join(rest.trim_start_matches(['/', '\\']))
        }
        _ => dir.join(name),
    };
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// 글에 나온, 아는 확장자로 끝나는 이름: 따옴표 안 · 띄어쓰기로 나뉜 조각 · 줄 전체(이름에 빈칸이 있을 때).
fn names(text: &str) -> Vec<String> {
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""([^"\n]+)"|'([^'\n]+)'|`([^`\n]+)`|((?:\\ |[^\s"'`<>|;&()=,])+)"#)
            .expect("re")
    });
    let mut out = Vec::new();
    for line in text.lines() {
        let whole = line.trim();
        let after = whole.rsplit_once(": ").map(|(_, r)| r);
        let parts = PART
            .captures_iter(line)
            .filter_map(|c| c.iter().skip(1).flatten().next().map(|m| m.as_str()));
        for s in parts.chain([whole]).chain(after) {
            if let Some(n) = to_extension(s) {
                out.push(n.replace("\\ ", " "));
            }
        }
    }
    let mut seen = HashSet::new();
    out.retain(|n| seen.insert(n.clone()));
    out
}

/// `보고서.pdf를` 처럼 뒤에 붙은 글을 뗀다.
fn to_extension(s: &str) -> Option<&str> {
    s.rmatch_indices('.').find_map(|(dot, _)| {
        let ext = s[dot + 1..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .map_or(s.len(), |n| dot + 1 + n);
        let name = &s[..ext];
        (dot > 0 && kind_of(Path::new(name)).is_some()).then_some(name)
    })
}

fn touched(p: &Path, since: SystemTime) -> Option<bool> {
    if kind_of(p).is_none() || skipped(p) {
        return None;
    }
    let meta = std::fs::metadata(p)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    let created = meta.created().is_ok_and(|t| t >= since);
    (created || meta.modified().is_ok_and(|t| t >= since)).then_some(created)
}

/// 훑어도 되는 폴더: 홈 · 임시 폴더는 남의 파일이 섞이고, git 저장소는 받아 온 파일과 가릴 수 없다.
fn scannable(dir: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let dir = real(dir);
    let temp = [std::env::temp_dir(), "/tmp".into(), "/var/tmp".into()];
    dir.is_dir()
        && dir.parent().is_some()
        && !real(&tting_task_manager_platform::user_home()).starts_with(&dir)
        && !temp.iter().any(|t| dir.starts_with(real(t)))
        && !dir.ancestors().any(|a| a.join(".git").exists())
}

fn walk(dir: &Path, since: SystemTime) -> Vec<(PathBuf, bool)> {
    walkdir::WalkDir::new(dir)
        .max_depth(SCAN_DEPTH)
        .into_iter()
        .filter_entry(|e| {
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            e.depth() == 0 || !(hidden || e.file_type().is_dir() && e.path().join(".git").exists())
        })
        .take(SCAN_ENTRIES)
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| Some((e.path().to_path_buf(), touched(e.path(), since)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ran(command: &str, cwd: &Path) -> Ran {
        let mut at = cwd.to_path_buf();
        Ran::start("Bash", &json!({"command": command}), cwd, &mut at).unwrap()
    }

    fn found(r: &Ran, output: &str, cwd: &Path) -> Vec<String> {
        let shown = |p: PathBuf| p.strip_prefix(cwd).unwrap().to_string_lossy().into_owned();
        r.files(output, false)
            .into_iter()
            .map(|(p, _)| shown(p).replace('\\', "/"))
            .collect()
    }

    #[test]
    fn names_come_from_the_command_and_its_output() {
        let text = "python make.py --out=chart.png \"분기 보고서.pdf\"\nsaved: out/표 정리.xlsx\n보고서.md를 만들었습니다 v1.2 https";
        let got = names(text);
        for want in [
            "make.py",
            "chart.png",
            "분기 보고서.pdf",
            "out/표 정리.xlsx",
            "보고서.md",
        ] {
            assert!(got.iter().any(|n| n == want), "{want}: {got:?}");
        }
        assert!(!got.iter().any(|n| n.ends_with("1.2")));
    }

    #[test]
    fn only_files_the_command_touched_count() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::fs::write(dir.join("old.md"), "old").unwrap();
        let hour = SystemTime::now() - Duration::from_secs(3600);
        let old = std::fs::File::options()
            .write(true)
            .open(dir.join("old.md"))
            .unwrap();
        old.set_modified(hour).unwrap();
        std::thread::sleep(SLACK + Duration::from_millis(100));
        let r = ran("cat old.md && cd sub && ./draw.sh > chart.png", dir);
        std::fs::write(dir.join("sub/chart.png"), "x").unwrap();
        std::fs::write(dir.join("quiet.csv"), "x").unwrap();
        assert_eq!(found(&r, "", dir), ["sub/chart.png"]);
        assert_eq!(
            found(&r, "wrote quiet.csv", dir),
            ["quiet.csv", "sub/chart.png"]
        );
    }

    #[test]
    fn a_later_command_starts_where_the_last_one_ended() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        let mut at = tmp.path().to_path_buf();
        let mut next =
            |c: &str| Ran::start("Bash", &json!({"command": c}), tmp.path(), &mut at).unwrap();
        next("cd sub");
        let r = next("./draw.sh");
        assert_eq!(r.dirs, [tmp.path().to_path_buf(), tmp.path().join("sub")]);
        assert!(r.shares(&tmp.path().join("sub/deep")));
        assert!(!r.shares(Path::new("/elsewhere")));
        next("cd gone");
        assert_eq!(at, tmp.path());
        assert!(Ran::start("Read", &json!({"file_path": "a.md"}), tmp.path(), &mut at).is_none());
    }

    #[test]
    fn a_folder_walk_skips_repositories_and_hidden_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let since = SystemTime::now() - Duration::from_secs(5);
        for f in [
            "a.png",
            "charts/b.png",
            "node_modules/x/c.md",
            ".cache/d.md",
            "clone/e.md",
            "clone/.git/config",
            "1/2/3/4/deep.md",
            "notes.bin",
        ] {
            let p = tmp.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let mut got: Vec<_> = walk(tmp.path(), since)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        got.sort();
        assert_eq!(
            got,
            [tmp.path().join("a.png"), tmp.path().join("charts/b.png")]
        );
        assert!(!scannable(tmp.path()), "임시 폴더는 훑지 않는다");
        assert!(!scannable(Path::new("/")));
    }
}
