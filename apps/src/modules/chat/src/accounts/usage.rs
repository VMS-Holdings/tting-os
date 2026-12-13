//! 사용량 조회 · 캐시. Primary 계정만 부르고, 비활성 계정은 마지막 캐시를 보여 준다.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};

use super::{Accounts, PROVIDERS, argv, read_json, write_private};

impl Accounts {
    /// Primary 계정 사용량 조회 (비활성 계정은 부르지 않는다).
    async fn fetch_usage(&self, provider: &str) -> AppResult<Value> {
        match provider {
            "claude" => {
                let o = self
                    .runner
                    .run(
                        "claude",
                        &argv(&["-p", "/usage"]),
                        None,
                        Duration::from_secs(90),
                    )
                    .await?;
                if !o.ok {
                    return Err(AppError::unavailable(format!(
                        "claude /usage: {}",
                        tting_os_scrub::scrubbed_line(&o.stderr, 200)
                    )));
                }
                Ok(json!({"windows": parse_percent_windows(&o.stdout)}))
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
                let v: Value = serde_json::from_str(o.stdout.trim())
                    .map_err(|e| AppError::unavailable(format!("agy usage JSON: {e}")))?;
                Ok(json!({"windows": agy_windows(&v), "raw": v}))
            }
            "codex" => {
                let input = [
                    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"tting-os","version":env!("CARGO_PKG_VERSION")}}}),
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
                let r = o
                    .stdout
                    .lines()
                    .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                    .find(|v| v.get("id") == Some(&json!(2)))
                    .ok_or_else(|| AppError::unavailable("no codex rateLimits response"))?;
                if let Some(e) = r.get("error") {
                    return Err(AppError::unavailable(format!("codex rateLimits: {e}")));
                }
                let res = r.get("result").cloned().unwrap_or(Value::Null);
                Ok(json!({"windows": codex_windows(&res), "raw": res}))
            }
            _ => Err(AppError::unavailable(format!(
                "{provider} does not support usage lookup"
            ))),
        }
    }
}

static PCT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:[-*•]\s*)?([A-Za-z][^:%\n]{1,60}?)\s*[:：]?\s*(\d{1,3}(?:\.\d+)?)\s*%")
        .expect("re")
});
static RESET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)reset[s]?\s*(?:at|in)?\s*[:：]?\s*(.+)$").expect("re"));

/// `claude -p /usage` 출력 → `[{label, percent, resets?}]`. 줄마다 `<이름> … NN%` 꼴을 찾는다.
fn parse_percent_windows(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for line in text.lines() {
        if let Some(c) = PCT_RE.captures(line) {
            let label = c[1].trim().trim_end_matches(['-', '·']).trim().to_string();
            let pct: f64 = c[2].parse().unwrap_or(0.0);
            out.push(json!({"label": label, "percent": pct}));
        } else if let (Some(last), Some(r)) = (out.last_mut(), RESET_RE.captures(line))
            && last.get("resets").is_none()
        {
            last["resets"] = json!(r[1].trim());
        }
    }
    out
}

/// `agy usage --json` → `[{label, percent}]` (배열·맵 모두 받는다).
fn agy_windows(v: &Value) -> Vec<Value> {
    let pct = |x: &Value| {
        ["percent", "used_percent", "usedPercent", "percentage"]
            .iter()
            .find_map(|k| x.get(*k).and_then(Value::as_f64))
    };
    let label = |x: &Value| {
        ["label", "name", "group", "model", "bucket"]
            .iter()
            .find_map(|k| x.get(*k).and_then(Value::as_str).map(String::from))
    };
    let items: Vec<(Option<String>, Value)> = match v {
        Value::Array(a) => a.iter().map(|x| (None, x.clone())).collect(),
        Value::Object(m) => {
            let inner = ["groups", "models", "windows", "buckets", "usage"]
                .iter()
                .find_map(|k| m.get(*k));
            match inner {
                Some(Value::Array(a)) => a.iter().map(|x| (None, x.clone())).collect(),
                Some(Value::Object(mm)) => mm
                    .iter()
                    .map(|(k, x)| (Some(k.clone()), x.clone()))
                    .collect(),
                _ => m
                    .iter()
                    .map(|(k, x)| (Some(k.clone()), x.clone()))
                    .collect(),
            }
        }
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|(k, x)| {
            let p = pct(&x)?;
            Some(json!({"label": label(&x).or(k).unwrap_or_default(), "percent": p}))
        })
        .collect()
}

/// codex `account/rateLimits/read` → `[{label, percent, resets?}]`.
fn codex_windows(v: &Value) -> Vec<Value> {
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
                Some(m) if m >= 1440 => format!("{}일", m / 1440),
                Some(m) => format!("{}시간", m / 60),
                None => k.to_string(),
            };
            Some(json!({"label": label, "percent": p, "resets": w.get("resetsAt").or_else(|| w.get("resets_at"))}))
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
    fn put(&self, provider: &str, account: &str, data: Value) -> AppResult<Value> {
        let mut all = self.load();
        let mut entry = data;
        entry["as_of"] = json!(Utc::now());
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

/// 사용량 새로 고침: provider 마다 Primary 하나만 부르고 캐시에 둔다.
pub async fn refresh_usage(
    acc: &Accounts,
    cache: &UsageCache,
    providers: &[&str],
) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for p in providers {
        if !acc.installed(p) {
            continue;
        }
        let who = acc.primary_of(p).unwrap_or_else(|| "current".into());
        let v = match acc.fetch_usage(p).await {
            Ok(u) => cache
                .put(p, &who, u)
                .unwrap_or_else(|e| json!({"error": e.to_string()})),
            Err(e) => json!({"error": e.to_string()}),
        };
        out.insert(p.to_string(), json!({"account": who, "usage": v}));
    }
    out
}

/// `agents.overview` 의 providers. 계정마다 캐시 사용량(as_of 포함)을 붙인다.
pub fn providers_view(acc: &Accounts, cache: &UsageCache) -> Vec<Value> {
    let all = cache.load();
    PROVIDERS
        .iter()
        .map(|p| {
            let primary = acc.primary_of(p);
            let usage_of = |name: &str| all.get(*p).and_then(|m| m.get(name)).cloned();
            let accounts: Vec<Value> = acc
                .accounts_of(p)
                .into_iter()
                .map(|a| {
                    let mut v = serde_json::to_value(&a).unwrap_or(Value::Null);
                    v["usage"] = usage_of(&a.name).unwrap_or(Value::Null);
                    v
                })
                .collect();
            let note = (*p == "codex" && acc.codex_store().as_deref() != Some("file")).then_some(
                "keyring 모드: 계정 전환 불가 (cli_auth_credentials_store = \"file\" 필요)",
            );
            json!({
                "id": p,
                "installed": acc.installed(p),
                "switchable": *p != "grok",
                "accounts": accounts,
                "primary": primary,
                "usage": primary.as_deref().and_then(usage_of).or_else(|| usage_of("current")),
                "note": note,
            })
        })
        .collect()
}
