//! 건의사항에 실제 이름이 남지 않게 하는 마지막 그물. 글은 AI 가 지어낸 이름으로 바꿔 쓰고(`app-mcp-tools-feedback`),
//! 여기서는 앱이 아는 실제 이름(사람 · 워크스페이스 · 프로젝트 · 연결 계정)과 메일 주소 · 홈 폴더만 바꾼다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use tting_task_manager_config::Config;

const EMAIL_STAND_IN: &str = "person@company.example";
/// 지어낸 주소에만 쓰이는 예약 도메인(RFC 2606). 이 주소는 그대로 둔다.
const RESERVED_DOMAINS: [&str; 4] = [".example", "example.com", "example.org", "example.net"];
const ASCII_MIN_CHARS: usize = 3;
const OTHER_MIN_CHARS: usize = 2;

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+-]+@(?P<domain>[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+)").expect("email")
});

static HOME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?P<root>/Users/|/home/|[A-Za-z]:[\\/]Users[\\/])[^/\\\s"'`]+"#).expect("home")
});

/// 실제 이름과 그 자리에 설 이름. 같은 종류 안에서 차례로 번호를 단다.
pub(crate) struct StandIns {
    by_name: HashMap<String, String>,
    pattern: Option<Regex>,
}

impl StandIns {
    /// `keep` 은 바꾸지 않을 이름(앱과 공개 저장소의 이름).
    pub(crate) fn of(cfg: &Config, keep: &[&str]) -> Self {
        let mut names = Names::new(keep);
        for (i, w) in cfg.workspaces.iter().enumerate() {
            names.add(&w.name, format!("workspace-{}", i + 1));
        }
        for (i, p) in cfg.workspaces.iter().flat_map(|w| &w.projects).enumerate() {
            let stand_in = format!("project-{}", i + 1);
            names.add(&p.name, stand_in.clone());
            if let Some((owner, repo)) = p.git.as_ref().and_then(|g| owner_and_repo(&g.url)) {
                names.add(repo, stand_in);
                names.add(owner, format!("org-{}", i + 1));
            }
        }
        for (i, p) in cfg.people.iter().enumerate() {
            let fields = [&p.name, &p.email, &p.github, &p.linear, &p.slack];
            for v in fields.into_iter().flatten().chain([&p.handle]) {
                names.add(v, format!("person-{}", i + 1));
            }
        }
        for (i, c) in cfg.connections.values().enumerate() {
            let stand_in = format!("account-{}", i + 1);
            if let Some(u) = &c.username {
                names.add(u, stand_in.clone());
            }
            let identity = serde_json::to_value(&c.identity).unwrap_or_default();
            for (key, v) in identity.as_object().into_iter().flatten() {
                if let (true, Some(s)) = (key != "id", v.as_str()) {
                    names.add(s, stand_in.clone());
                }
            }
        }
        names.build()
    }

    pub(crate) fn apply(&self, text: &str) -> String {
        let named = match &self.pattern {
            Some(re) => self.rename(re, text),
            None => text.to_string(),
        };
        let mailed = EMAIL.replace_all(&named, |c: &Captures<'_>| {
            let domain = c["domain"].to_lowercase();
            if RESERVED_DOMAINS.iter().any(|r| domain.ends_with(r)) {
                c[0].to_string()
            } else {
                EMAIL_STAND_IN.to_string()
            }
        });
        HOME.replace_all(&mailed, "${root}user").into_owned()
    }

    /// 영문 · 숫자로 시작하거나 끝나는 이름은 낱말 경계에서만 바꾼다 — 다른 낱말 속 같은 글자는 건드리지 않는다.
    fn rename(&self, re: &Regex, text: &str) -> String {
        let word = |c: char| c.is_ascii_alphanumeric();
        let (mut out, mut last) = (String::with_capacity(text.len()), 0);
        for m in re.find_iter(text) {
            let s = m.as_str();
            let inside = (s.starts_with(word) && text[..m.start()].ends_with(word))
                || (s.ends_with(word) && text[m.end()..].starts_with(word));
            let Some(stand_in) = self.by_name.get(&s.to_lowercase()).filter(|_| !inside) else {
                continue;
            };
            out.push_str(&text[last..m.start()]);
            out.push_str(stand_in);
            last = m.end();
        }
        out.push_str(&text[last..]);
        out
    }
}

struct Names {
    keep: Vec<String>,
    by_name: HashMap<String, String>,
}

impl Names {
    fn new(keep: &[&str]) -> Self {
        Self {
            keep: keep.iter().map(|k| k.to_lowercase()).collect(),
            by_name: HashMap::new(),
        }
    }

    fn add(&mut self, name: &str, stand_in: String) {
        let name = name.trim().to_lowercase();
        let min = if name.is_ascii() {
            ASCII_MIN_CHARS
        } else {
            OTHER_MIN_CHARS
        };
        if name.chars().count() >= min && !self.keep.contains(&name) {
            self.by_name.entry(name).or_insert(stand_in);
        }
    }

    fn build(self) -> StandIns {
        let mut names: Vec<&String> = self.by_name.keys().collect();
        names.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        let alternatives: Vec<String> = names.iter().map(|n| regex::escape(n)).collect();
        let pattern = (!alternatives.is_empty())
            .then(|| Regex::new(&format!("(?i){}", alternatives.join("|"))).ok())
            .flatten();
        StandIns {
            by_name: self.by_name,
            pattern,
        }
    }
}

/// `https://host/owner/repo.git` · `git@host:owner/repo.git` 의 소유자와 저장소 이름.
fn owner_and_repo(url: &str) -> Option<(&str, &str)> {
    let path = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let mut parts = path.rsplit(['/', ':']);
    let repo = parts.next().filter(|s| !s.is_empty())?;
    let owner = parts.next().filter(|s| !s.is_empty())?;
    Some((owner, repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stand_ins() -> StandIns {
        let cfg: Config = serde_json::from_value(serde_json::json!({
            "workspaces": [{"name": "brightmart", "projects": [
                {"name": "ads-console", "git": {"url": "git@github.com:brightmart-inc/ads-console-web.git"}},
                {"name": "api"},
            ]}],
            "people": [
                {"handle": "mina", "name": "박미나", "email": "mina@brightmart.co.kr", "me": true},
                {"handle": "jo", "name": "조 현"},
            ],
            "connections": {"c1": {"name": "Notion", "provider": "notion", "username": "mina.park",
                "identity": {"id": "u-1", "label": "Brightmart HQ"}}},
        }))
        .unwrap();
        StandIns::of(&cfg, &["tting-task-manager"])
    }

    #[test]
    fn known_names_become_stand_ins() {
        let out = stand_ins().apply(
            "박미나(mina)가 Brightmart 의 ads-console 과 ads-console-web 을 열었다. Brightmart HQ Notion 은 mina.park 계정이다.",
        );
        assert_eq!(
            out,
            "person-1(person-1)가 workspace-1 의 project-1 과 project-1 을 열었다. account-1 Notion 은 account-1 계정이다."
        );
    }

    #[test]
    fn names_inside_other_words_stay() {
        let out = stand_ins().apply("rapid api 호출이 terminal 에서 멈췄다. API 는 그대로다");
        assert_eq!(
            out,
            "rapid project-2 호출이 terminal 에서 멈췄다. project-2 는 그대로다"
        );
    }

    #[test]
    fn short_names_and_kept_names_stay() {
        let cfg: Config = serde_json::from_value(serde_json::json!({
            "workspaces": [{"name": "default", "projects": [{"name": "tting-task-manager"}]}],
            "people": [{"handle": "jo"}],
        }))
        .unwrap();
        let text = "jo 가 default 워크스페이스의 tting-task-manager 를 열었다";
        assert_eq!(
            StandIns::of(&cfg, &["default", "tting-task-manager"]).apply(text),
            text
        );
    }

    #[test]
    fn real_mail_addresses_and_home_folders_go() {
        let out = stand_ins().apply(
            "kim@partner.io 와 lee@northwind.example 에게 /Users/mina.p/work/plan.md 와 C:\\Users\\Mina\\plan.md 를 보냈다",
        );
        assert_eq!(
            out,
            "person@company.example 와 lee@northwind.example 에게 /Users/user/work/plan.md 와 C:\\Users\\user\\plan.md 를 보냈다"
        );
    }

    #[test]
    fn git_urls_give_owner_and_repo() {
        assert_eq!(
            owner_and_repo("https://github.com/acme/shop.git"),
            Some(("acme", "shop"))
        );
        assert_eq!(
            owner_and_repo("git@github.com:acme/shop"),
            Some(("acme", "shop"))
        );
        assert_eq!(owner_and_repo("shop"), None);
    }
}
