//! 사용량 조회 · 캐시. Primary 계정만 부르고, 비활성 계정은 마지막 캐시를 보여 준다.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use regex::Regex;
use serde_json::{Value, json};
use tokio::time::Instant;
use tting_task_manager_base::{AppError, AppResult};

use super::{Accounts, PROVIDERS, argv, read_json, write_private};

pub const READABLE: [&str; 3] = ["claude", "antigravity", "codex"];

/// 세션 기록을 남기지 않고 MCP 서버를 띄우지 않는다.
const CLAUDE_USAGE: [&str; 4] = [
    "-p",
    "/usage",
    "--no-session-persistence",
    "--strict-mcp-config",
];

/// 화면이 쓰는 제공자 id. 안에서는 `antigravity`, 화면 · `agents.today` 는 `agy`.
pub fn view_id(provider: &str) -> &str {
    match provider {
        "antigravity" => "agy",
        other => other,
    }
}

/// 읽지 못한 까닭. `Unreadable` 은 CLI 출력 형식이 달라진 것이고, 로그에 남길 출력 앞부분(비밀을 가린 것)을 든다.
#[derive(Debug)]
enum ReadError {
    Unreadable(String),
    Failed(AppError),
}

impl From<AppError> for ReadError {
    fn from(e: AppError) -> Self {
        Self::Failed(e)
    }
}

impl ReadError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "unreadable",
            Self::Failed(_) => "failed",
        }
    }
    fn message(&self) -> String {
        match self {
            Self::Unreadable(_) => "usage output format not recognized".into(),
            Self::Failed(e) => e.to_string(),
        }
    }
}

impl Accounts {
    /// Primary 계정 사용량 조회 (비활성 계정은 부르지 않는다).
    async fn fetch_usage(&self, provider: &str) -> Result<Vec<Value>, ReadError> {
        let (out, limits) = match provider {
            "claude" => {
                let o = self
                    .runner
                    .run(
                        "claude",
                        &argv(&CLAUDE_USAGE),
                        None,
                        Duration::from_secs(90),
                    )
                    .await?;
                let limits = claude_limits(&o.stdout, Utc::now());
                (o, limits)
            }
            "antigravity" => {
                let o = self
                    .runner
                    .run(
                        "agy",
                        &argv(&["usage", "--json"]),
                        None,
                        Duration::from_secs(60),
                    )
                    .await?;
                let limits = serde_json::from_str::<Value>(o.stdout.trim())
                    .map(|v| agy_limits(&v))
                    .unwrap_or_default();
                (o, limits)
            }
            "codex" => {
                let input = [
                    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"tting-task-manager","version":env!("CARGO_PKG_VERSION")}}}),
                    json!({"jsonrpc":"2.0","method":"initialized"}),
                    json!({"jsonrpc":"2.0","id":2,"method":"account/rateLimits/read"}),
                ]
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                    + "\n";
                let o = self
                    .runner
                    .run(
                        "codex",
                        &argv(&["app-server"]),
                        Some(&input),
                        Duration::from_secs(60),
                    )
                    .await?;
                let reply = o
                    .stdout
                    .lines()
                    .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                    .find(|v| v.get("id") == Some(&json!(2)));
                if let Some(e) = reply.as_ref().and_then(|r| r.get("error")) {
                    return Err(AppError::unavailable(format!("codex rateLimits: {e}")).into());
                }
                let limits = reply
                    .and_then(|r| r.get("result").map(codex_limits))
                    .unwrap_or_default();
                (o, limits)
            }
            _ => {
                return Err(AppError::unavailable(format!(
                    "{provider} does not support usage lookup"
                ))
                .into());
            }
        };
        if !limits.is_empty() {
            return Ok(limits);
        }
        if !out.ok {
            return Err(AppError::unavailable(format!(
                "{provider} usage: {}",
                tting_task_manager_scrub::scrubbed_line(&out.stderr, 200)
            ))
            .into());
        }
        Err(ReadError::Unreadable(tting_task_manager_scrub::scrubbed_line(
            &out.stdout,
            200,
        )))
    }
}

/// `<이름>: N% used · … · resets <언제>` 한 줄. 통계 줄(`97%  …`)은 이름 · 쌍점이 없어 맞지 않는다.
static LIMIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:[-*•]\s*)?([a-z][^:：%]{0,59}?)\s*[:：]\s*(\d{1,3}(?:\.\d+)?)\s*%\s*(used|left|remaining)?(.*)$",
    )
    .expect("re")
});
static RESETS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bresets?\b\s*[:：]?\s*(?:at\s+)?([^·|]+)").expect("re"));
/// `Dec 20 at 9pm (Asia/Seoul)` · `3pm (Asia/Seoul)` · `21:30 (Asia/Seoul)`.
static WHEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:([a-z]{3})[a-z]*\.?\s+(\d{1,2})(?:,?\s+(\d{4}))?(?:\s+at|,)?\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\s*\(([^)]+)\)$",
    )
    .expect("re")
});
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// `claude -p /usage` 출력의 맨 위 한도 구역만 읽는다. 한도 줄도 `Resets …` 줄도 아닌 줄이 나오면 구역이 끝난 것이다.
fn claude_limits(text: &str, now: DateTime<Utc>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for line in text.lines() {
        if let Some(c) = LIMIT_RE.captures(line) {
            let n: f64 = c[2].parse().unwrap_or(0.0);
            let left = c
                .get(3)
                .is_some_and(|m| !m.as_str().eq_ignore_ascii_case("used"));
            let used = if left { 100.0 - n } else { n };
            let mut limit = json!({"label": c[1].trim(), "percent": used.clamp(0.0, 100.0)});
            if let Some(when) = RESETS_RE.captures(&c[4]) {
                set_resets(&mut limit, &when[1], now);
            }
            out.push(limit);
        } else if line.trim().is_empty() {
            continue;
        } else if let Some(last) = out.last_mut() {
            let more = line.trim_start().to_ascii_lowercase().starts_with("reset");
            let when = RESETS_RE
                .captures(line)
                .filter(|_| more && !has_resets(last));
            let Some(when) = when else { break };
            set_resets(last, &when[1], now);
        }
    }
    out
}

fn has_resets(limit: &Value) -> bool {
    limit.get("resets_at").is_some() || limit.get("resets").is_some()
}

fn set_resets(limit: &mut Value, when: &str, now: DateTime<Utc>) {
    let when = when.trim();
    match claude_reset_at(when, now) {
        Some(t) => limit["resets_at"] = json!(t),
        None => limit["resets"] = json!(when),
    }
}

/// 시간대가 적힌 초기화 시각만 바꾼다. 날짜가 없으면 다음에 오는 그 시각, 해가 없으면 다음에 오는 그 날짜.
fn claude_reset_at(text: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let c = WHEN_RE.captures(text)?;
    let tz = tting_task_manager_base::time::zone(&c[7])?;
    let here = now.with_timezone(&tz).naive_local();
    let hour: u32 = c[4].parse().ok()?;
    let half = c.get(6).map(|m| m.as_str().to_ascii_lowercase());
    let hour = match half.as_deref() {
        Some("pm") if hour < 12 => hour + 12,
        Some("am") if hour == 12 => 0,
        _ => hour,
    };
    let min: u32 = match c.get(5) {
        Some(m) => m.as_str().parse().ok()?,
        None => 0,
    };
    let at = |day: NaiveDate| {
        let local = day.and_hms_opt(hour, min, 0)?;
        tz.from_local_datetime(&local)
            .earliest()
            .map(|t| t.to_utc())
    };
    let Some(month) = c.get(1) else {
        let today = at(here.date())?;
        return if today > now {
            Some(today)
        } else {
            at(here.date().succ_opt()?)
        };
    };
    let month = MONTHS
        .iter()
        .position(|m| m.eq_ignore_ascii_case(month.as_str()))? as u32
        + 1;
    let day: u32 = c[2].parse().ok()?;
    if let Some(y) = c.get(3) {
        return at(NaiveDate::from_ymd_opt(
            y.as_str().parse().ok()?,
            month,
            day,
        )?);
    }
    let this_year = at(NaiveDate::from_ymd_opt(here.year(), month, day)?)?;
    if this_year + chrono::Duration::days(1) > now {
        Some(this_year)
    } else {
        at(NaiveDate::from_ymd_opt(here.year() + 1, month, day)?)
    }
}

/// `agy usage --json` 의 `response` 줄(`묶음\t한도 이름\tN%\t초기화 시각`), 없으면 `command.data.groups[].buckets[]`.
fn agy_limits(v: &Value) -> Vec<Value> {
    let rows: Vec<Value> = v
        .get("response")
        .and_then(Value::as_str)
        .unwrap_or("")
        .lines()
        .filter_map(agy_row)
        .collect();
    if !rows.is_empty() {
        return rows;
    }
    let groups = v.pointer("/command/data/groups").and_then(Value::as_array);
    let mut out = Vec::new();
    for g in groups.into_iter().flatten() {
        let group = g["name"].as_str().unwrap_or("");
        for b in g["buckets"].as_array().into_iter().flatten() {
            let Some(left) = b.get("remaining_fraction").and_then(Value::as_f64) else {
                continue;
            };
            let name = b["name"].as_str().unwrap_or("");
            out.push(agy_limit(
                group,
                name,
                left * 100.0,
                b["reset_time"].as_str(),
            ));
        }
    }
    out
}

fn agy_row(line: &str) -> Option<Value> {
    let mut cols = line.split('\t').map(str::trim);
    let (group, name, percent) = (cols.next()?, cols.next()?, cols.next()?);
    let n: f64 = percent.strip_suffix('%')?.trim().parse().ok()?;
    Some(agy_limit(group, name, n, cols.next()))
}

/// 한도 이름이 `… Used` 가 아니면 남은 % 다 (쓴 % = 100 − 남은 %). 초기화 시각은 ISO 이고 빌 수 있다.
fn agy_limit(group: &str, name: &str, n: f64, reset: Option<&str>) -> Value {
    let (name, used) = match strip_word(name, "used") {
        Some(rest) => (rest, n),
        None => (strip_word(name, "remaining").unwrap_or(name), 100.0 - n),
    };
    let label = [group, name]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let mut limit = json!({"label": label, "percent": used.clamp(0.0, 100.0)});
    if let Some(r) = reset.map(str::trim).filter(|r| !r.is_empty()) {
        match DateTime::parse_from_rfc3339(r) {
            Ok(t) => limit["resets_at"] = json!(t.to_utc()),
            Err(_) => limit["resets"] = json!(r),
        }
    }
    limit
}

fn strip_word<'a>(name: &'a str, word: &str) -> Option<&'a str> {
    let cut = name.len().checked_sub(word.len())?;
    (name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(word))
        .then(|| name[..cut].trim_end())
}

/// codex `account/rateLimits/read` 의 `rateLimits.primary · secondary` (`resetsAt` 은 유닉스 초).
fn codex_limits(v: &Value) -> Vec<Value> {
    let rl = v.get("rateLimits").unwrap_or(v);
    ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let w = rl.get(*k)?;
            let p = w
                .get("usedPercent")
                .or_else(|| w.get("used_percent"))
                .and_then(Value::as_f64)?;
            let mins = w
                .get("windowDurationMins")
                .or_else(|| w.get("window_minutes"))
                .and_then(Value::as_i64);
            let label = match mins {
                Some(10080) => "Weekly limit".to_string(),
                Some(m) if m >= 1440 => format!("{}-day limit", m / 1440),
                Some(m) if m >= 60 => format!("{}-hour limit", m / 60),
                Some(m) => format!("{m}-minute limit"),
                None => k.to_string(),
            };
            let mut limit = json!({"label": label, "percent": p});
            let resets = w
                .get("resetsAt")
                .or_else(|| w.get("resets_at"))
                .and_then(Value::as_i64)
                .and_then(|s| DateTime::from_timestamp(s, 0));
            if let Some(t) = resets {
                limit["resets_at"] = json!(t);
            }
            Some(limit)
        })
        .collect()
}

/// `<apps_home>/data/agent-usage.json`: `{ <provider>: { <account>: { as_of, windows, ... } } }`.
pub struct UsageCache {
    pub path: PathBuf,
}

impl UsageCache {
    fn load(&self) -> BTreeMap<String, BTreeMap<String, Value>> {
        read_json(&self.path)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }
    fn put(&self, provider: &str, account: &str, limits: Vec<Value>) -> AppResult<Value> {
        let mut all = self.load();
        let entry = json!({"as_of": Utc::now(), "windows": limits});
        all.entry(provider.into())
            .or_default()
            .insert(account.into(), entry.clone());
        write_private(
            &self.path,
            &serde_json::to_string_pretty(&all).map_err(AppError::internal)?,
        )?;
        Ok(entry)
    }
}

/// 스스로 새로 읽는 때: `first` 뒤 한 번, 그 뒤 `every` 마다, 일이 끝났다는 신호는 지난 읽기에서 `gap` 뒤 한 번.
#[derive(Debug, Clone, Copy)]
pub struct PollPlan {
    pub first: Duration,
    pub every: Duration,
    pub gap: Duration,
}

impl Default for PollPlan {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(20),
            every: Duration::from_secs(600),
            gap: Duration::from_secs(120),
        }
    }
}

/// 사용량을 새로 읽는 쪽. 한 번에 하나만 돈다. 제공자마다 Primary 하나만 부르고 캐시에 둔다.
pub struct UsagePoller {
    acc: Arc<Accounts>,
    cache: UsageCache,
    turn: tokio::sync::Mutex<()>,
    read_at: Mutex<HashMap<String, Instant>>,
    last_error: Mutex<HashMap<String, String>>,
    dirty: AtomicBool,
    wake: tokio::sync::Notify,
}

impl UsagePoller {
    pub fn new(acc: Arc<Accounts>, cache: UsageCache) -> Self {
        Self {
            acc,
            cache,
            turn: tokio::sync::Mutex::new(()),
            read_at: Mutex::default(),
            last_error: Mutex::default(),
            dirty: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
        }
    }

    pub fn cache(&self) -> &UsageCache {
        &self.cache
    }

    /// 설치 안 된 CLI 와, 기다리는 사이에 누가 읽어 둔 제공자는 부르지 않는다. 화면 id 별 `{account, usage, usage_at}` 또는 `{account, error, message}`.
    pub async fn refresh(&self, providers: &[&str]) -> BTreeMap<String, Value> {
        let asked = Instant::now();
        let _turn = self.turn.lock().await;
        let mut out = BTreeMap::new();
        for p in providers {
            let fresh = self.read_at.lock().expect("read_at lock").get(*p).copied();
            if !self.acc.installed(p) || fresh.is_some_and(|t| t >= asked) {
                continue;
            }
            out.insert(view_id(p).to_string(), self.read_one(p).await);
            self.read_at
                .lock()
                .expect("read_at lock")
                .insert(p.to_string(), Instant::now());
        }
        out
    }

    async fn read_one(&self, provider: &str) -> Value {
        self.acc.refresh_who(provider).await;
        let now = self.acc.current(provider);
        let id = now.as_ref().map_or("current", |w| &w.id);
        let who = now.as_ref().map(|w| w.name());
        let read = match self.acc.fetch_usage(provider).await {
            Ok(limits) => self
                .cache
                .put(provider, id, limits)
                .map_err(ReadError::Failed),
            Err(e) => Err(e),
        };
        if read.is_ok() {
            self.acc.keep_fresh(provider).await;
        }
        let mut errors = self.last_error.lock().expect("last_error lock");
        match read {
            Ok(entry) => {
                errors.remove(provider);
                json!({"account": who, "usage": entry["windows"], "usage_at": entry["as_of"]})
            }
            Err(e) => {
                let message = e.message();
                match (&e, errors.get(provider) == Some(&message)) {
                    (_, true) => tracing::debug!(provider, error = %message, "usage not read"),
                    (ReadError::Unreadable(head), _) => {
                        tracing::warn!(provider, head = %head, "usage output format not recognized")
                    }
                    _ => tracing::info!(provider, error = %message, "usage not read"),
                }
                errors.insert(provider.to_string(), message.clone());
                json!({"account": who, "error": e.code(), "message": message})
            }
        }
    }

    pub fn work_finished(&self) {
        self.dirty.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    async fn work_signal(&self) {
        while !self.dirty.load(Ordering::SeqCst) {
            self.wake.notified().await;
        }
    }

    pub async fn run(&self, plan: PollPlan, changed: impl Fn()) {
        tokio::time::sleep(plan.first).await;
        loop {
            self.dirty.store(false, Ordering::SeqCst);
            let out = self.refresh(&READABLE).await;
            if out.values().any(|v| v.get("error").is_none()) {
                changed();
            }
            let last = Instant::now();
            tokio::select! {
                _ = tokio::time::sleep(plan.every) => {}
                _ = self.work_signal() => tokio::time::sleep_until(last + plan.gap).await,
            }
        }
    }
}

/// `agents.overview` 의 providers: 지금 쓰는 계정의 한도 목록 `usage` · 읽은 시각 `usage_at`, 계정마다 `usage_cached_at`.
pub fn providers_view(acc: &Accounts, cache: &UsageCache) -> Vec<Value> {
    let all = cache.load();
    PROVIDERS
        .iter()
        .map(|p| {
            let now = acc.current(p);
            let usage_of = |id: &str| all.get(*p).and_then(|m| m.get(id));
            let accounts: Vec<Value> = acc
                .accounts_of(p)
                .into_iter()
                .map(|a| {
                    json!({
                        "id": a.id, "name": a.name(), "org": a.org,
                        "primary": now.as_ref().is_some_and(|w| w.id == a.id),
                        "usage_cached_at": usage_of(&a.id).map(|u| u["as_of"].clone()),
                    })
                })
                .collect();
            let entry = now
                .as_ref()
                .and_then(|w| usage_of(&w.id))
                .or_else(|| usage_of("current"));
            let limits = entry
                .and_then(|u| u["windows"].as_array())
                .filter(|w| !w.is_empty());
            json!({
                "id": view_id(p),
                "installed": acc.installed(p),
                "switchable": acc.switchable(p),
                "accounts": accounts,
                "primary": now.map(|w| w.name()),
                "usage": limits,
                "usage_at": entry.filter(|_| limits.is_some()).map(|u| u["as_of"].clone()),
                "keyring": *p == "codex" && acc.codex_keyring(),
                "login_since": acc.waiting_since(p),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    const CLAUDE_OUT: &str = "\
You are currently using your subscription to power your Claude Code usage

Current session: 31% used · resets 4pm (Asia/Seoul)
Current week (all models): 62% used · day 5 of 7 · resets Mar 9 at 6am (Asia/Seoul)
Current week (Quartz): 8% used · resets Mar 9 at 6am (Asia/Seoul)

What's contributing to your usage?
Approximate · sessions on this machine only · shares overlap

Last 24h · 412 requests · 9 sessions
  88%  Start fresh when you switch tasks · run /clear
  41%  Compact before you step away · run /compact
  Top skills: /example-skill 3%
  Top subagents: general-purpose 41%, fork 7%
Extra window: 77% used · resets Mar 9 at 6am (Asia/Seoul)
";

    #[test]
    fn claude_reads_only_the_limit_block_with_reset_times() {
        let now = at("2026-03-07T02:00:00Z");
        let w = claude_limits(CLAUDE_OUT, now);
        let labels: Vec<&str> = w.iter().map(|x| x["label"].as_str().unwrap()).collect();
        assert_eq!(
            labels,
            [
                "Current session",
                "Current week (all models)",
                "Current week (Quartz)"
            ]
        );
        assert_eq!(w[0]["percent"], 31.0);
        assert_eq!(w[1]["percent"], 62.0);
        assert_eq!(w[2]["percent"], 8.0);
        assert_eq!(w[0]["resets_at"], "2026-03-07T07:00:00Z");
        assert_eq!(w[1]["resets_at"], "2026-03-08T21:00:00Z");
        assert_eq!(w[2]["resets_at"], "2026-03-08T21:00:00Z");
        assert!(w.iter().all(|x| x.get("resets").is_none()));
    }

    #[test]
    fn claude_two_line_shape_and_text_that_is_not_a_time() {
        let now = at("2026-03-07T02:00:00Z");
        let w = claude_limits(
            "Current week (all models): 54% used · resets Mar 9 at 6am (Asia/Seoul)\nCurrent week (Quartz): 23% used · resets soon\n",
            now,
        );
        assert_eq!(w.len(), 2);
        assert_eq!(w[1]["resets"], "soon");
        assert!(w[1].get("resets_at").is_none());
        let w = claude_limits(
            "Current session: 12% used\n  Resets 5pm\nWeekly: 70% left\n",
            now,
        );
        assert_eq!(w[0]["resets"], "5pm");
        assert_eq!(w[1]["percent"], 30.0);
        assert!(!has_resets(&w[1]));
    }

    #[test]
    fn claude_output_without_limits_is_empty() {
        let now = at("2026-03-07T02:00:00Z");
        assert!(claude_limits("", now).is_empty());
        assert!(claude_limits("Usage is not available for this plan\n", now).is_empty());
        assert!(
            claude_limits(
                "  88%  Start fresh · run /clear\n  Top skills: /x 3%\n",
                now
            )
            .is_empty()
        );
    }

    #[test]
    fn reset_time_rolls_to_the_next_day_or_year() {
        let now = at("2026-12-30T10:00:00Z"); // 서울 19:00
        let utc = |s: &str| claude_reset_at(s, now).map(|t| t.to_rfc3339());
        assert_eq!(
            utc("3pm (Asia/Seoul)").unwrap(),
            "2026-12-31T06:00:00+00:00"
        );
        assert_eq!(
            utc("9:30pm (Asia/Seoul)").unwrap(),
            "2026-12-30T12:30:00+00:00"
        );
        assert_eq!(
            utc("21:30 (Asia/Seoul)").unwrap(),
            "2026-12-30T12:30:00+00:00"
        );
        assert_eq!(
            utc("12am (Asia/Seoul)").unwrap(),
            "2026-12-30T15:00:00+00:00"
        );
        assert_eq!(
            utc("Jan 2 at 9am (Asia/Seoul)").unwrap(),
            "2027-01-02T00:00:00+00:00"
        );
        assert_eq!(
            utc("Dec 31 at 9am (Asia/Seoul)").unwrap(),
            "2026-12-31T00:00:00+00:00"
        );
        assert_eq!(
            utc("Jan 2, 2028 at 9am (America/New_York)").unwrap(),
            "2028-01-02T14:00:00+00:00"
        );
        // 시간대가 없거나 모르는 이름 · 없는 날짜는 바꾸지 않는다
        assert!(utc("3pm").is_none());
        assert!(utc("3pm (Nowhere/Land)").is_none());
        assert!(utc("Feb 30 at 9am (Asia/Seoul)").is_none());
        assert!(utc("in 2h 10m").is_none());
    }

    fn agy_out(response: &str) -> Value {
        json!({"conversation_id": "", "status": "SUCCESS", "response": response, "duration_seconds": 0, "num_turns": 0})
    }

    #[test]
    fn agy_tab_rows_become_used_percent() {
        let v = agy_out(
            "Model Group A\tWeekly Limit Remaining\t35%\t2026-03-10T08:15:00Z\n\
             Model Group A\tFive Hour Limit Remaining\t90%\t2026-03-07T11:40:00+09:00\n\
             Model Group B\tWeekly Limit Remaining\t100%\t\n\
             Model Group B\tDaily Limit Used\t12%\n",
        );
        let w = agy_limits(&v);
        assert_eq!(w.len(), 4);
        assert_eq!(w[0]["label"], "Model Group A · Weekly Limit");
        assert_eq!(w[0]["percent"], 65.0);
        assert_eq!(w[0]["resets_at"], "2026-03-10T08:15:00Z");
        assert_eq!(w[1]["label"], "Model Group A · Five Hour Limit");
        assert_eq!(w[1]["percent"], 10.0);
        assert_eq!(w[1]["resets_at"], "2026-03-07T02:40:00Z");
        assert_eq!(w[2]["percent"], 0.0);
        assert!(!has_resets(&w[2]));
        assert_eq!(w[3]["label"], "Model Group B · Daily Limit");
        assert_eq!(w[3]["percent"], 12.0);
    }

    #[test]
    fn agy_falls_back_to_buckets_and_broken_shapes_are_empty() {
        let v = json!({"status": "SUCCESS", "response": "", "command": {"name": "usage", "data": {"groups": [
            {"name": "Model Group A", "buckets": [
                {"id": "a-weekly", "name": "Weekly Limit Remaining", "remaining_fraction": 0.25, "reset_time": "2026-03-10T08:15:00Z"},
                {"id": "a-5h", "name": "Five Hour Limit Remaining", "remaining_fraction": 1},
            ]},
        ]}}});
        let w = agy_limits(&v);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0]["label"], "Model Group A · Weekly Limit");
        assert_eq!(w[0]["percent"], 75.0);
        assert_eq!(w[0]["resets_at"], "2026-03-10T08:15:00Z");
        assert_eq!(w[1]["percent"], 0.0);
        assert!(agy_limits(&agy_out("Usage is unavailable right now")).is_empty());
        assert!(agy_limits(&agy_out("A\tB\tmany\t\n")).is_empty());
        assert!(agy_limits(&json!({"groups": [{"name": "old", "percent": 42.5}]})).is_empty());
        assert!(agy_limits(&json!([])).is_empty());
    }

    #[test]
    fn codex_windows_get_names_and_iso_reset_times() {
        let v = json!({"rateLimits": {
            "primary": {"usedPercent": 30, "windowDurationMins": 300, "resetsAt": 1_772_900_000},
            "secondary": {"usedPercent": 10, "windowDurationMins": 10080, "resetsAt": null},
        }});
        let w = codex_limits(&v);
        assert_eq!(w[0]["label"], "5-hour limit");
        assert_eq!(w[0]["percent"], 30.0);
        assert_eq!(w[0]["resets_at"], "2026-03-07T16:13:20Z");
        assert_eq!(w[1]["label"], "Weekly limit");
        assert!(!has_resets(&w[1]));
        assert!(codex_limits(&json!({"rateLimits": {"primary": null}})).is_empty());
    }
}
