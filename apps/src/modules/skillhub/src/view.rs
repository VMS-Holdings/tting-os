//! 화면에 보내는 모양(`skillhub.*` 응답)과, 폴더에서 읽은 것 · 기록에서 센 것을 합치는 계산.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::folder::Info;
use crate::inventory::leaf;
use crate::library::{Entry, InstallState, Origin};
use crate::lint::Check;
use crate::providers::{
    Found, Homes, McpEntry, McpStatus, Provider, Recording, Scope, Source, Transport,
};
use crate::review::Review;
use crate::usage::{Kind, Tokens, Total};

pub(crate) const LIBRARY_KEY: &str = "library:";
/// 사용자가 정한 폴더의 스킬: 뒤에 그 스킬 폴더의 경로가 온다.
pub(crate) const DIR_KEY: &str = "dir:";
/// 사용 빈도 · 날짜별 표가 보는 기간(오늘 포함).
pub(crate) const RECENT_DAYS: i64 = 30;
const TOP_TOOLS: usize = 5;
const CONNECTOR_SHOWN: &str = "claude.ai ";
const CONNECTOR_SEGMENT: &str = "claude_ai_";
const CHARS_PER_TOKEN: i64 = 4;

#[derive(Debug, Clone, Serialize)]
pub struct ProviderOut {
    pub id: Provider,
    pub installed: bool,
    pub skills_dir: Option<String>,
    pub usage: Recording,
    pub token_usage: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct UsageOut {
    pub calls: i64,
    pub calls_30d: i64,
    pub lifetime_calls: Option<i64>,
    pub last_used: Option<DateTime<Utc>>,
    pub tokens: i64,
    pub cache_read: i64,
}

impl UsageOut {
    fn add(&mut self, t: &Total) {
        self.calls += t.calls;
        self.calls_30d += t.calls_recent;
        self.tokens += t.tokens.spent();
        self.cache_read += t.tokens.cache_read;
        self.last_used = self.last_used.max(t.last_at);
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct LoadTokens {
    pub description: u64,
    pub body: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Saved {
    Same,
    Differs,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct TokenSplit {
    pub input: i64,
    pub output: i64,
    pub cache_write: i64,
    pub cache_read: i64,
}

impl TokenSplit {
    fn add(&mut self, t: &Tokens) {
        self.input += t.input;
        self.output += t.output;
        self.cache_write += t.cache_write;
        self.cache_read += t.cache_read;
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillOut {
    pub key: String,
    pub provider: Provider,
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: Source,
    pub origin: Option<String>,
    pub path: Option<String>,
    pub dir: Option<String>,
    pub enabled: bool,
    pub files: usize,
    pub lines: usize,
    pub load_tokens: LoadTokens,
    pub usage: UsageOut,
    pub score: Option<u8>,
    pub saved: Option<Saved>,
    pub removable: bool,
    /// 이 줄에 합친 기록 속 이름들.
    #[serde(skip)]
    pub(crate) usage_names: Vec<String>,
    #[serde(skip)]
    pub(crate) split: TokenSplit,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolCalls {
    pub name: String,
    pub calls: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolOut {
    pub name: String,
    pub calls: i64,
    pub last_used: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpOut {
    pub key: String,
    pub provider: Provider,
    pub name: String,
    pub display: Option<String>,
    pub transport: Transport,
    pub target: Option<String>,
    pub scope: Scope,
    pub origin: Option<String>,
    pub enabled: bool,
    pub needs_login: bool,
    /// 마지막으로 붙어 본 결과. 이 앱이 켜진 뒤 본 적이 없으면 없다.
    pub status: Option<McpStatus>,
    pub issue: Option<String>,
    pub can_login: bool,
    pub checking: bool,
    pub login: Option<LoginOut>,
    pub usage: UsageOut,
    pub result_tokens: i64,
    pub tools: Vec<ToolCalls>,
    #[serde(skip)]
    pub(crate) all_tools: Vec<ToolOut>,
    #[serde(skip)]
    pub(crate) split: TokenSplit,
    #[serde(skip)]
    result_chars: i64,
    #[serde(skip)]
    pub(crate) cli_name: Option<String>,
    #[serde(skip)]
    pub(crate) cwd: Option<std::path::PathBuf>,
}

/// 브라우저에서 로그인을 기다리는 중. 브라우저가 열리지 않았을 때 다시 열 주소를 준다.
#[derive(Debug, Clone, Serialize)]
pub struct LoginOut {
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpCheckOut {
    pub provider: Provider,
    pub running: bool,
    pub checked_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LibraryOut {
    pub key: String,
    pub name: String,
    pub description: String,
    pub saved_at: DateTime<Utc>,
    pub origin: Option<Origin>,
    pub files: usize,
    pub load_tokens: LoadTokens,
    pub score: Option<u8>,
    pub installs: BTreeMap<Provider, InstallState>,
}

/// 사용자가 정한 폴더 하나.
#[derive(Debug, Clone, Serialize)]
pub struct DirOut {
    /// 설정에 적힌 경로.
    pub path: String,
    pub shown: String,
    pub found: bool,
    pub skills: Vec<LibraryOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanOut {
    pub running: bool,
    pub scanned_at: Option<DateTime<Utc>>,
    pub files: i64,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub providers: Vec<ProviderOut>,
    pub skills: Vec<SkillOut>,
    pub mcp: Vec<McpOut>,
    pub library: Vec<LibraryOut>,
    pub dirs: Vec<DirOut>,
    pub scan: ScanOut,
    pub mcp_checks: Vec<McpCheckOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayOut {
    pub day: NaiveDate,
    pub calls: i64,
    pub tokens: i64,
}

#[derive(Debug, Serialize)]
pub struct FileOut {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct SkillDetail {
    pub skill: SkillOut,
    pub checks: Vec<Check>,
    pub file_list: Vec<FileOut>,
    pub text: Option<String>,
    pub days: Vec<DayOut>,
    pub tokens: TokenSplit,
    pub review: Option<Review>,
}

#[derive(Debug, Serialize)]
pub struct McpDetail {
    pub mcp: McpOut,
    pub tools: Vec<ToolOut>,
    pub days: Vec<DayOut>,
    pub tokens: TokenSplit,
}

pub(crate) struct SkillRow {
    pub found: Found,
    pub info: Arc<Info>,
    pub saved: Option<Saved>,
}

pub(crate) struct LibraryRow {
    pub key: String,
    pub entry: Entry,
    pub info: Arc<Info>,
    pub installs: BTreeMap<Provider, InstallState>,
}

pub(crate) struct DirRows {
    pub path: String,
    pub found: bool,
    pub skills: Vec<LibraryRow>,
}

pub(crate) fn dir_out(homes: &Homes, d: &DirRows) -> DirOut {
    DirOut {
        shown: homes.display(Path::new(&d.path)),
        path: d.path.clone(),
        found: d.found,
        skills: d.skills.iter().map(library_out).collect(),
    }
}

pub(crate) fn recent_from(today: NaiveDate) -> NaiveDate {
    today - Duration::days(RECENT_DAYS - 1)
}

fn load_tokens(info: &Info) -> LoadTokens {
    LoadTokens {
        description: info.description_tokens,
        body: info.body_tokens,
    }
}

fn shown_dirs(homes: &Homes, dir: &Path) -> (Option<String>, Option<String>) {
    (
        Some(homes.display(dir)),
        dir.parent().map(|p| homes.display(p)),
    )
}

fn skill_out(homes: &Homes, row: &SkillRow) -> SkillOut {
    let f = &row.found;
    let (path, dir) = shown_dirs(homes, &f.dir);
    SkillOut {
        key: format!("{}:{}", f.provider.id(), f.id),
        provider: f.provider,
        id: f.id.clone(),
        name: row.info.name.clone(),
        description: row.info.description.clone(),
        source: f.source,
        origin: f.origin.clone(),
        path,
        dir,
        enabled: f.enabled,
        files: row.info.listing.files.len(),
        lines: row.info.lines,
        load_tokens: load_tokens(&row.info),
        usage: UsageOut::default(),
        score: Some(row.info.score()),
        saved: row.saved,
        removable: f.removable,
        usage_names: Vec::new(),
        split: TokenSplit::default(),
    }
}

/// 폴더 없이 기록에만 나온 스킬(Claude 가 묶어 내는 것 등).
fn unknown_skill(provider: Provider, id: &str) -> SkillOut {
    SkillOut {
        key: format!("{}:{id}", provider.id()),
        provider,
        id: id.to_string(),
        name: id.to_string(),
        description: String::new(),
        source: Source::Unknown,
        origin: None,
        path: None,
        dir: None,
        enabled: true,
        files: 0,
        lines: 0,
        load_tokens: LoadTokens {
            description: 0,
            body: 0,
        },
        usage: UsageOut::default(),
        score: None,
        saved: None,
        removable: false,
        usage_names: Vec::new(),
        split: TokenSplit::default(),
    }
}

/// 보관함의 스킬을 스킬 상세와 같은 모양으로.
pub(crate) fn library_skill(homes: &Homes, row: &LibraryRow) -> SkillOut {
    let (path, dir) = shown_dirs(homes, &row.entry.dir);
    let provider = row
        .entry
        .origin
        .as_ref()
        .map_or(Provider::Claude, |o| o.provider);
    SkillOut {
        key: row.key.clone(),
        name: row.info.name.clone(),
        description: row.info.description.clone(),
        source: Source::User,
        path,
        dir,
        files: row.info.listing.files.len(),
        lines: row.info.lines,
        load_tokens: load_tokens(&row.info),
        score: Some(row.info.score()),
        saved: Some(Saved::Same),
        ..unknown_skill(provider, &row.entry.name)
    }
}

pub(crate) fn library_out(row: &LibraryRow) -> LibraryOut {
    LibraryOut {
        key: row.key.clone(),
        name: row.entry.name.clone(),
        description: row.info.description.clone(),
        saved_at: row.entry.saved_at,
        origin: row.entry.origin.clone(),
        files: row.info.listing.files.len(),
        load_tokens: load_tokens(&row.info),
        score: Some(row.info.score()),
        installs: row.installs.clone(),
    }
}

/// 기록 속 이름을 스킬 줄에 붙인다. id 가 같은 줄이 먼저고, 없으면 폴더 이름이 같은 줄이다.
/// Claude 는 플러그인 스킬을 `pdf` 처럼 접두사 없이 부르기도 해, 그런 줄이 하나뿐일 때만 붙인다.
fn skill_index(rows: &[SkillOut], provider: Provider, name: &str) -> Option<usize> {
    let own = |r: &&(usize, &SkillOut)| r.1.provider == provider && r.1.source != Source::Unknown;
    let indexed: Vec<(usize, &SkillOut)> = rows.iter().enumerate().collect();
    if let Some((i, _)) = indexed
        .iter()
        .find(|r| r.1.provider == provider && r.1.id == name)
    {
        return Some(*i);
    }
    // Claude 는 이름이 겹치면 `apps/web:deploy` 처럼 스킬 폴더가 있는 경로를 앞에 붙여 부른다.
    // 경로는 그 세션의 작업 폴더 기준이라 끝이 맞는 폴더로 찾고, 둘 이상이면 붙이지 않는다.
    if let Some((scope, folder)) = name.rsplit_once(':') {
        let dir = format!("/{scope}/.claude/skills");
        let in_scope = |r: &&(usize, &SkillOut)| {
            leaf(&r.1.id) == folder && r.1.dir.as_deref().is_some_and(|d| d.ends_with(&dir))
        };
        let found: Vec<&(usize, &SkillOut)> = indexed.iter().filter(own).filter(in_scope).collect();
        if let [one] = found.as_slice() {
            return Some(one.0);
        }
    }
    let by_folder: Vec<&(usize, &SkillOut)> = indexed
        .iter()
        .filter(own)
        .filter(|r| leaf(&r.1.id) == name)
        .collect();
    match by_folder.as_slice() {
        [one] => Some(one.0),
        [] => None,
        _ if provider == Provider::Claude => None,
        many => many.iter().min_by_key(|r| r.1.source).map(|r| r.0),
    }
}

pub(crate) fn skills(
    homes: &Homes,
    found: &[SkillRow],
    totals: &[Total],
    lifetime: &BTreeMap<String, (i64, Option<DateTime<Utc>>)>,
) -> Vec<SkillOut> {
    let mut rows: Vec<SkillOut> = found.iter().map(|r| skill_out(homes, r)).collect();
    for t in totals.iter().filter(|t| t.kind == Kind::Skill) {
        let i = skill_index(&rows, t.provider, &t.name).unwrap_or_else(|| {
            rows.push(unknown_skill(t.provider, &t.name));
            rows.len() - 1
        });
        rows[i].usage.add(t);
        rows[i].split.add(&t.tokens);
        if !rows[i].usage_names.contains(&t.name) {
            rows[i].usage_names.push(t.name.clone());
        }
    }
    for (id, (count, last)) in lifetime {
        let i = skill_index(&rows, Provider::Claude, id).unwrap_or_else(|| {
            rows.push(unknown_skill(Provider::Claude, id));
            rows.len() - 1
        });
        rows[i].usage.lifetime_calls = Some(*count);
        rows[i].usage.last_used = rows[i].usage.last_used.max(*last);
    }
    rows.sort_by(|a, b| (a.provider, &a.id).cmp(&(b.provider, &b.id)));
    rows
}

fn mcp_out(e: &McpEntry) -> McpOut {
    McpOut {
        key: format!("{}:{}", e.provider.id(), e.name),
        provider: e.provider,
        name: e.name.clone(),
        display: e.display.clone(),
        transport: e.transport,
        target: e.target.clone(),
        scope: e.scope,
        origin: e.origin.clone(),
        enabled: e.enabled,
        needs_login: e.needs_login,
        status: None,
        issue: None,
        can_login: false,
        checking: false,
        login: None,
        usage: UsageOut::default(),
        result_tokens: 0,
        tools: Vec::new(),
        all_tools: Vec::new(),
        split: TokenSplit::default(),
        result_chars: 0,
        cli_name: e.cli_name.clone(),
        cwd: e.cwd.clone(),
    }
}

/// 설정에는 없고 기록에만 나온 서버: 뺀 서버, 지운 플러그인의 서버, 설정 파일에 적히지 않은 claude.ai 커넥터.
fn seen_only(provider: Provider, name: &str, shown: Option<&String>) -> McpEntry {
    let connector = shown.is_some_and(|s| s.starts_with(CONNECTOR_SHOWN))
        || name.starts_with(CONNECTOR_SEGMENT);
    let scope = if connector {
        Scope::Connector
    } else {
        Scope::Unknown
    };
    McpEntry {
        provider,
        name: name.to_string(),
        display: None,
        transport: Transport::Unknown,
        target: None,
        scope,
        origin: None,
        enabled: true,
        needs_login: false,
        cli_name: None,
        cwd: None,
    }
}

pub(crate) fn mcp(
    entries: &[McpEntry],
    totals: &[Total],
    shown: &HashMap<(Provider, String), String>,
) -> Vec<McpOut> {
    let mut rows: Vec<McpOut> = entries.iter().map(mcp_out).collect();
    for t in totals.iter().filter(|t| t.kind == Kind::Mcp) {
        let at = rows
            .iter()
            .position(|r| r.provider == t.provider && r.name == t.name);
        let i = at.unwrap_or_else(|| {
            let known = shown.get(&(t.provider, t.name.clone()));
            rows.push(mcp_out(&seen_only(t.provider, &t.name, known)));
            rows.len() - 1
        });
        let row = &mut rows[i];
        row.usage.add(t);
        row.split.add(&t.tokens);
        row.result_chars += t.result_chars;
        if !t.tool.is_empty() {
            row.all_tools.push(ToolOut {
                name: t.tool.clone(),
                calls: t.calls,
                last_used: t.last_at,
            });
        }
    }
    for row in &mut rows {
        if row.display.is_none() {
            row.display = shown.get(&(row.provider, row.name.clone())).cloned();
        }
        row.result_tokens = (row.result_chars + CHARS_PER_TOKEN - 1) / CHARS_PER_TOKEN;
        row.all_tools
            .sort_by(|a, b| (b.calls, &a.name).cmp(&(a.calls, &b.name)));
        row.tools = row
            .all_tools
            .iter()
            .take(TOP_TOOLS)
            .map(|t| ToolCalls {
                name: t.name.clone(),
                calls: t.calls,
            })
            .collect();
    }
    rows.sort_by(|a, b| (a.provider, &a.name).cmp(&(b.provider, &b.name)));
    rows
}

/// 최근 기간의 모든 날짜를 오래된 것부터. 기록이 없는 날은 0 이다.
pub(crate) fn days(today: NaiveDate, seen: &[(NaiveDate, i64, i64)]) -> Vec<DayOut> {
    (0..RECENT_DAYS)
        .rev()
        .map(|back| {
            let day = today - Duration::days(back);
            let hit = seen.iter().find(|(d, _, _)| *d == day);
            DayOut {
                day,
                calls: hit.map_or(0, |h| h.1),
                tokens: hit.map_or(0, |h| h.2),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(provider: Provider, kind: Kind, name: &str, tool: &str, calls: i64) -> Total {
        Total {
            provider,
            kind,
            name: name.into(),
            tool: tool.into(),
            calls,
            calls_recent: calls,
            tokens: Tokens {
                input: 1,
                output: 2,
                cache_write: 3,
                cache_read: 40,
            },
            result_chars: 9,
            last_at: DateTime::from_timestamp_millis(1_797_000_000_000 + calls),
        }
    }

    fn row(provider: Provider, id: &str) -> SkillOut {
        SkillOut {
            source: Source::User,
            ..unknown_skill(provider, id)
        }
    }

    #[test]
    fn usage_names_find_their_rows() {
        let plugin = |provider, id: &str| SkillOut {
            source: Source::Plugin,
            ..unknown_skill(provider, id)
        };
        let rows = [
            row(Provider::Claude, "design:research"),
            plugin(Provider::Agy, "tools:deploy"),
            row(Provider::Agy, "deploy"),
            row(Provider::Codex, "ops:notes"),
            plugin(Provider::Claude, "anthropic-skills:pdf"),
            row(Provider::Claude, "a:docs"),
            row(Provider::Claude, "b:docs"),
            plugin(Provider::Grok, "x:same"),
            row(Provider::Grok, "y:same"),
            unknown_skill(Provider::Claude, "seen:only"),
        ];
        let at = |provider, name: &str| skill_index(&rows, provider, name);
        assert_eq!(at(Provider::Claude, "design:research"), Some(0));
        assert_eq!(
            at(Provider::Claude, "pdf"),
            Some(4),
            "the only folder of that name"
        );
        assert_eq!(
            at(Provider::Claude, "docs"),
            None,
            "two folders: not guessed"
        );
        assert_eq!(
            at(Provider::Claude, "only"),
            None,
            "rows without a folder are matched by id"
        );
        assert_eq!(at(Provider::Claude, "seen:only"), Some(9));
        assert_eq!(at(Provider::Agy, "deploy"), Some(2), "an exact id wins");
        assert_eq!(at(Provider::Codex, "notes"), Some(3));
        assert_eq!(
            at(Provider::Grok, "same"),
            Some(8),
            "the user folder before the plugin"
        );
        assert_eq!(at(Provider::Grok, "notes"), None);
    }

    #[test]
    fn a_path_before_the_name_picks_that_project() {
        let project = |dir: &str| SkillOut {
            source: Source::Project,
            dir: Some(format!("~/{dir}/.claude/skills")),
            ..unknown_skill(Provider::Claude, "db-access")
        };
        let rows = [project("work/api"), project("work/web"), project("web")];
        let at = |name: &str| skill_index(&rows, Provider::Claude, name);
        assert_eq!(at("work/web:db-access"), Some(1));
        assert_eq!(at("api:db-access"), Some(0), "the only folder that ends so");
        assert_eq!(at("web:db-access"), None, "two folders end so: not guessed");
        assert_eq!(at("work/gone:db-access"), None, "a removed project");
        assert_eq!(at("work/web:other"), None);
    }

    #[test]
    fn servers_seen_only_in_records_get_a_scope() {
        let entries = [McpEntry {
            display: Some("my server".into()),
            ..seen_only(Provider::Claude, "my_server", None)
        }];
        let totals = [
            total(
                Provider::Claude,
                Kind::Mcp,
                "claude_ai_Linear",
                "list_issues",
                3,
            ),
            total(
                Provider::Claude,
                Kind::Mcp,
                "claude_ai_Linear",
                "get_issue",
                5,
            ),
            total(Provider::Claude, Kind::Mcp, "claude_ai_Linear", "", 0),
            total(
                Provider::Claude,
                Kind::Mcp,
                "plugin_tting_tting",
                "whoami",
                1,
            ),
            total(Provider::Claude, Kind::Mcp, "mystery", "x", 1),
            total(Provider::Claude, Kind::Skill, "pdf", "", 9),
        ];
        let shown = HashMap::from([(
            (Provider::Claude, "claude_ai_Linear".to_string()),
            "claude.ai Linear".to_string(),
        )]);
        let rows = mcp(&entries, &totals, &shown);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "claude_ai_Linear",
                "my_server",
                "mystery",
                "plugin_tting_tting"
            ]
        );
        let linear = &rows[0];
        assert_eq!(linear.scope, Scope::Connector);
        assert_eq!(linear.display.as_deref(), Some("claude.ai Linear"));
        assert_eq!(
            (
                linear.usage.calls,
                linear.usage.tokens,
                linear.usage.cache_read
            ),
            (8, 18, 120)
        );
        assert_eq!(linear.result_tokens, 7, "27 chars round up");
        assert_eq!(
            linear
                .tools
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            ["get_issue", "list_issues"]
        );
        assert_eq!(linear.split.cache_write, 9);
        assert_eq!(rows[1].usage.calls, 0);
        assert_eq!(
            (rows[2].scope, rows[3].scope),
            (Scope::Unknown, Scope::Unknown),
            "a server of a plugin that is not installed any more"
        );
        let json = serde_json::to_value(linear).unwrap();
        assert!(json["tools"][0].get("last_used").is_none());
        assert!(json.get("all_tools").is_none());
    }

    #[test]
    fn days_are_zero_filled_oldest_first() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let out = days(today, &[(today, 2, 30), (today - Duration::days(40), 9, 9)]);
        assert_eq!(out.len(), 30);
        assert_eq!(out[0].day, recent_from(today));
        assert_eq!((out[29].day, out[29].calls, out[29].tokens), (today, 2, 30));
        assert_eq!(out.iter().map(|d| d.calls).sum::<i64>(), 2);
        assert_eq!(serde_json::to_value(&out[0]).unwrap()["day"], "2026-11-17");
    }
}
