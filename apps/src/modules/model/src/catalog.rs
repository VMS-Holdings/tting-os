//! 고를 수 있는 모델 목록. 앱에 적어 두지 않고 CLI 에서 읽는다: Claude Code 는 초기화 응답, Antigravity 는 `agy models`.
//! 앱 서버가 `<data>/agent-models.json` 에 쓰고 두 서버가 읽는다. 고른 모델이 목록에서 사라졌거나 그 CLI 를 쓸 수 없으면
//! [`Catalog::resolve`] 가 대신할 것을 고른다.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::chat_models::{
    AGY_PREFIX, EFFORTS, Engine, engine_of_model, is_valid_model_setting, split_effort, with_effort,
};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Models, SystemModels};

const FILE: &str = "agent-models.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineModels {
    /// 앱이 쓰는 id (Antigravity 는 `agy:` 를 붙인다). CLI 가 준 차례.
    pub models: Vec<String>,
    /// CLI 가 기본으로 두는 모델.
    pub top: String,
    /// 모델마다 받는 노력. 빈 목록이면 노력을 고를 수 없는 모델이고, 없으면 CLI 가 알려 주지 않은 모델이다.
    #[serde(default)]
    pub efforts: BTreeMap<String, Vec<String>>,
    pub read_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub claude: Option<EngineModels>,
    pub agy: Option<EngineModels>,
    /// 이 컴퓨터에 없거나 로그인하지 않은 CLI.
    pub off: Vec<Engine>,
}

/// 버전 숫자를 뺀 이름. `claude-opus-5-5` → `claude-opus`, `gemini-4-neon-high` → `gemini-neon-high`.
fn family(id: &str) -> Vec<&str> {
    id.split('-')
        .filter(|t| !t.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .collect()
}

/// 이름 속 버전 숫자. 날짜(`20251001`)는 버전이 아니다.
fn version(id: &str) -> Vec<u32> {
    id.split(['-', '.'])
        .filter(|t| t.len() < 8)
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn without_effort(mut f: Vec<&str>) -> Vec<&str> {
    f.retain(|t| *t != "none" && !EFFORTS.contains(t));
    f
}

impl EngineModels {
    fn new(models: Vec<String>, top: Option<String>) -> AppResult<Self> {
        let top = top
            .or_else(|| models.first().cloned())
            .ok_or_else(|| AppError::unavailable("the CLI returned no models"))?;
        Ok(Self {
            models,
            top,
            efforts: BTreeMap::new(),
            read_at: Utc::now(),
        })
    }

    /// 같은 계열의 가장 새 버전, 계열이 없으면 CLI 의 기본 모델.
    fn replacement(&self, model: &str) -> &str {
        let newest = |same: &dyn Fn(&str) -> bool| {
            self.models
                .iter()
                .enumerate()
                .filter(|(_, m)| same(m))
                .max_by_key(|(i, m)| (version(m), Reverse(*i)))
                .map(|(_, m)| m.as_str())
        };
        let fam = family(model);
        let base = without_effort(fam.clone());
        newest(&|m| family(m) == fam)
            .or_else(|| newest(&|m| without_effort(family(m)) == base))
            .unwrap_or(&self.top)
    }
}

impl Catalog {
    pub fn engine(&self, e: Engine) -> Option<&EngineModels> {
        match e {
            Engine::Claude => self.claude.as_ref(),
            Engine::Agy => self.agy.as_ref(),
        }
    }

    /// 실제로 부를 모델. 그 모델의 CLI 를 쓸 수 없고 다른 CLI 는 쓸 수 있으면 그쪽의 기본 모델로 대신한다.
    /// 이미 시작한 대화는 CLI 를 바꿀 수 없으므로 [`same_engine`](Self::same_engine) 을 쓴다.
    pub fn resolve(&self, model: &str) -> String {
        let e = engine_of_model(model);
        let other = e.other();
        match self.engine(other) {
            Some(l) if self.off.contains(&e) && !self.off.contains(&other) => l.top.clone(),
            _ => self.same_engine(model),
        }
    }

    /// 목록에 있으면 그대로, 사라졌으면 같은 CLI 의 다른 모델. 목록을 읽은 적이 없거나
    /// `opus` 처럼 CLI 가 푸는 이름이면 건드리지 않는다. 그 모델이 받지 않는 노력은 뗀다.
    pub fn same_engine(&self, model: &str) -> String {
        let (id, effort) = split_effort(model);
        let e = engine_of_model(id);
        let alias = e == Engine::Claude && !id.starts_with("claude-");
        let list = self.engine(e);
        let used = match list {
            Some(l) if !alias && !l.models.iter().any(|m| m == id) => l.replacement(id),
            _ => id,
        };
        let takes = list.and_then(|l| l.efforts.get(used));
        let effort = effort.filter(|e| takes.is_none_or(|t| t.iter().any(|x| x == e)));
        with_effort(used, effort)
    }

    pub fn efforts(&self) -> BTreeMap<String, Vec<String>> {
        self.claude
            .as_ref()
            .map(|c| c.efforts.clone())
            .unwrap_or_default()
    }
}

/// `claude` 의 초기화 응답(`control_response`)에 든 모델.
pub fn parse_claude(stdout: &str) -> AppResult<EngineModels> {
    let list = stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| v.pointer("/response/response/models")?.as_array().cloned())
        .unwrap_or_default();
    let id = |m: &Value| {
        let id = m["resolvedModel"].as_str().or(m["value"].as_str())?;
        (id.starts_with("claude-") && is_valid_model_setting(id)).then(|| id.to_string())
    };
    let top = list.iter().find(|m| m["value"] == "default").and_then(id);
    let (mut models, mut efforts) = (Vec::<String>::new(), BTreeMap::new());
    for m in list.iter().filter(|m| m["value"] != "default") {
        let Some(i) = id(m).filter(|i| !models.contains(i)) else {
            continue;
        };
        let takes = |e: &&str| {
            m["supportedEffortLevels"]
                .as_array()
                .is_some_and(|l| l.iter().any(|x| x == e))
        };
        let levels = EFFORTS.iter().copied().filter(takes).map(String::from);
        efforts.insert(i.clone(), levels.collect());
        models.push(i);
    }
    Ok(EngineModels {
        efforts,
        ..EngineModels::new(models, top)?
    })
}

/// `agy models`: 한 줄에 `id<탭>이름`.
pub fn parse_agy(stdout: &str) -> AppResult<EngineModels> {
    let models = stdout
        .lines()
        .filter_map(|l| Some(l.split_once('\t')?.0.trim()))
        .map(|id| format!("{AGY_PREFIX}{id}"))
        .filter(|id| is_valid_model_setting(id))
        .collect();
    EngineModels::new(models, None)
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static SEEN: RwLock<Option<(SystemTime, Arc<Catalog>)>> = RwLock::new(None);

/// 서버가 뜰 때 한 번. 부르지 않은 프로세스(시험)에서는 목록이 비어 모델을 바꾸지 않는다.
pub fn init(data_dir: &Path) {
    let _ = PATH.set(data_dir.join(FILE));
}

/// 지금 목록. 파일이 바뀌면 다시 읽는다.
pub fn current() -> Arc<Catalog> {
    let Some((path, at)) = PATH
        .get()
        .and_then(|p| Some((p, std::fs::metadata(p).ok()?.modified().ok()?)))
    else {
        return Arc::default();
    };
    if let Some((seen, c)) = &*SEEN.read().expect("catalog lock")
        && *seen == at
    {
        return c.clone();
    }
    let c: Arc<Catalog> = Arc::new(
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default(),
    );
    *SEEN.write().expect("catalog lock") = Some((at, c.clone()));
    c
}

pub fn save(c: &Catalog) -> AppResult<()> {
    let Some(path) = PATH.get() else {
        return Ok(());
    };
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(c)?)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(AppError::internal)
}

pub fn resolve(model: &str) -> String {
    current().resolve(model)
}

/// 고르는 목록: CLI 에서 읽은 것. 아직 읽지 못했으면 설정 `models.chat`.
pub fn choices(m: &Models) -> Vec<String> {
    let c = current();
    let all: Vec<String> = [&c.claude, &c.agy]
        .into_iter()
        .flatten()
        .flat_map(|e| e.models.iter().cloned())
        .collect();
    if all.is_empty() { m.chat.clone() } else { all }
}

/// 역할별로 실제로 부를 모델.
pub fn system(m: &Models) -> SystemModels {
    let (c, s) = (current(), m.system());
    SystemModels {
        conversation: c.resolve(&s.conversation),
        run: c.resolve(&s.run),
        judge: c.resolve(&s.judge),
        batch: c.resolve(&s.batch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = r#"{"type":"system","subtype":"init"}
{"type":"control_response","response":{"subtype":"success","response":{"models":[
{"value":"default","resolvedModel":"claude-opus-5-5"},{"value":"opus","resolvedModel":"claude-opus-5-5","supportedEffortLevels":["low","medium","high","xhigh","max"]},
{"value":"sonnet[1m]","resolvedModel":"claude-sonnet-5-5[1m]"},{"value":"sonnet","resolvedModel":"claude-sonnet-5-5"},
{"value":"haiku","resolvedModel":"claude-haiku-5-5"},{"value":"claude-haiku-4-5-20251001","resolvedModel":"claude-haiku-4-5-20251001"},
{"value":"claude-opus-5","resolvedModel":"claude-opus-5","supportedEffortLevels":["low","high"]}]}}}"#;
    const AGY: &str = "Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\ngemini-4-neon-low\tGemini 4 Neon (Low)\ngemini-5-neon-high\tGemini 5 Neon (High)\nclaude-opus-5-5-high\tClaude Opus 5.5 (High)\n";

    fn catalog() -> Catalog {
        Catalog {
            claude: Some(parse_claude(&CLAUDE.replace(",\n", ",").replace("[\n", "[")).unwrap()),
            agy: Some(parse_agy(AGY).unwrap()),
            off: vec![],
        }
    }

    #[test]
    fn reads_what_each_cli_lists() {
        let c = catalog();
        let claude = c.claude.unwrap();
        assert_eq!(
            claude.models,
            [
                "claude-opus-5-5",
                "claude-sonnet-5-5",
                "claude-haiku-5-5",
                "claude-haiku-4-5-20251001",
                "claude-opus-5"
            ]
        );
        assert_eq!(claude.top, "claude-opus-5-5");
        assert_eq!(claude.efforts["claude-opus-5"], ["low", "high"]);
        assert!(claude.efforts["claude-haiku-4-5-20251001"].is_empty());
        let agy = c.agy.unwrap();
        assert_eq!(agy.models.len(), 4);
        assert_eq!(agy.top, "agy:gemini-4-neon-high");
        assert!(parse_agy("not signed in\n").is_err());
        assert!(parse_claude("{}").is_err());
    }

    #[test]
    fn a_model_the_cli_dropped_is_replaced_within_that_cli() {
        let c = catalog();
        for (saved, used) in [
            ("claude-opus-5-5", "claude-opus-5-5"),
            ("claude-opus-5", "claude-opus-5"),
            ("claude-opus-4-1", "claude-opus-5-5"),
            ("claude-haiku-3-5-20241022", "claude-haiku-5-5"),
            ("claude-fable-5-2", "claude-opus-5-5"),
            ("opus", "opus"),
            ("opus-high", "opus-high"),
            ("claude-opus-5-5-max", "claude-opus-5-5-max"),
            ("claude-opus-5-max", "claude-opus-5"),
            ("claude-opus-4-1-high", "claude-opus-5-5-high"),
            ("claude-haiku-4-5-20251001-low", "claude-haiku-4-5-20251001"),
            ("agy:gemini-3-neon-high", "agy:gemini-5-neon-high"),
            ("agy:gemini-3-neon-medium", "agy:gemini-5-neon-high"),
            ("agy:gemini-3-carbon-high", "agy:gemini-4-neon-high"),
        ] {
            assert_eq!(c.resolve(saved), used, "{saved}");
        }
        let none = Catalog::default();
        assert_eq!(none.resolve("claude-opus-4-1"), "claude-opus-4-1");
        assert_eq!(none.resolve("claude-opus-4-1-low"), "claude-opus-4-1-low");
        assert_eq!(none.resolve("agy:gone"), "agy:gone");
    }

    #[test]
    fn a_cli_that_cannot_be_used_gives_way_to_the_other_one() {
        let off = |off: &[Engine]| Catalog {
            off: off.to_vec(),
            ..catalog()
        };
        let agy_only = off(&[Engine::Claude]);
        assert_eq!(
            agy_only.resolve("claude-opus-5-5-high"),
            "agy:gemini-4-neon-high"
        );
        assert_eq!(
            agy_only.resolve("agy:gemini-4-neon-low"),
            "agy:gemini-4-neon-low"
        );
        assert_eq!(
            agy_only.same_engine("claude-opus-5-5-high"),
            "claude-opus-5-5-high",
            "시작한 대화는 CLI 를 바꾸지 않는다"
        );
        assert_eq!(
            off(&[Engine::Agy]).resolve("agy:gemini-4-neon-low"),
            "claude-opus-5-5"
        );
        let neither = off(&[Engine::Claude, Engine::Agy]);
        assert_eq!(neither.resolve("claude-opus-5-5"), "claude-opus-5-5");
    }
}
