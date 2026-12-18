//! 데이터를 내보내고 가져오는 MCP 도구(`get_data_schema` · `export_data` · `import_data` · `prepare_data_folder`)와 설정 화면 RPC(`data.*`).
//! 도구 설명은 `skills/app-sessions/data-mcp-tools/SKILL.md`, 형식은 크레이트 `tting-os-transfer`, 설명서는 `skills/agents/tting-os/DATA.md`.

mod bundle;
mod export;
mod import;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::time::parse_day;
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::{
    ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, object, str_arg, string,
};
use tting_os_runtime::Ctx;
use tting_os_server_kit::{AgentClient, NoArgs, Rpc, require_screen};
use tting_os_transfer::dated::GUIDE;
use tting_os_transfer::{Kind, MODES, Mode, SECTIONS, Tally, schema};

/// memory 서버가 큰 묶음을 한 번에 넣는 동안 기다린다.
const MEMORY_TIMEOUT: Duration = Duration::from_secs(600);

fn memory(ctx: &Ctx) -> AgentClient {
    AgentClient::new(&ctx.config().ports.memory_url(), MEMORY_TIMEOUT)
}

/// `sections` 에 든 레코드 종류. 비우면 전부.
fn kinds(a: &Value) -> AppResult<Vec<Kind>> {
    let list: Vec<String> = match a["sections"].as_array() {
        Some(l) => l
            .iter()
            .map(|s| s.as_str().unwrap_or("?").to_string())
            .collect(),
        None => Vec::new(),
    };
    kinds_of(&list)
}

fn kinds_of(list: &[String]) -> AppResult<Vec<Kind>> {
    if list.is_empty() {
        return Ok(Kind::ALL.to_vec());
    }
    if let Some(bad) = list.iter().find(|s| !SECTIONS.contains(&s.as_str())) {
        return Err(AppError::invalid(format!(
            "unknown section {bad}; use {}",
            SECTIONS.join(", ")
        )));
    }
    Ok(Kind::ALL
        .into_iter()
        .filter(|k| list.iter().any(|s| s == k.section()))
        .collect())
}

fn day(v: Option<&str>) -> AppResult<Option<chrono::NaiveDate>> {
    v.filter(|d| !d.is_empty()).map(parse_day).transpose()
}

fn range(from: Option<&str>, until: Option<&str>) -> AppResult<export::Range> {
    let r = export::Range {
        from: day(from)?,
        until: day(until)?,
    };
    if let (Some(f), Some(u)) = (r.from, r.until)
        && f > u
    {
        return Err(AppError::invalid("`from` is after `until`"));
    }
    Ok(r)
}

fn absolute(p: Option<&str>) -> AppResult<Option<PathBuf>> {
    match p.filter(|p| !p.is_empty()).map(PathBuf::from) {
        Some(p) if !p.is_absolute() => Err(AppError::invalid("give an absolute folder path")),
        p => Ok(p),
    }
}

fn mode(m: Option<&str>) -> AppResult<Mode> {
    match m {
        Some(m) => serde_json::from_value(json!(m))
            .map_err(|_| AppError::invalid(format!("unknown mode: {m}"))),
        None => Ok(Mode::default()),
    }
}

fn summary(t: &Tally, dry_run: bool) -> String {
    format!(
        "{}{} created · {} updated · {} unchanged · {} conflicts · {} failed · {} warnings",
        if dry_run {
            "Nothing was changed. Would be: "
        } else {
            ""
        },
        t.total(|c| c.created),
        t.total(|c| c.updated),
        t.total(|c| c.unchanged),
        t.total(|c| c.conflicts),
        t.total(|c| c.failed) + t.invalid,
        t.warned,
    )
}

fn result(t: Tally, dry_run: bool) -> AppResult<Value> {
    let mut v = serde_json::to_value(&t)?;
    v["dry_run"] = json!(dry_run);
    Ok(v)
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let names: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
    let sections = || arg("sections", array_of(enumeration(&SECTIONS)));

    reg.define_with(
        &ctx,
        &skills,
        "get_data_schema",
        vec![arg("record", enumeration(&names))],
        |_, a, _| async move {
            let Some(name) = str_arg(&a, "record") else {
                let mut v = schema::overview();
                v["guide"] = json!(GUIDE);
                return Ok(ToolOutput::new(
                    format!("{} kinds of records", Kind::ALL.len()),
                    v,
                ));
            };
            let k = Kind::parse(name)
                .ok_or_else(|| AppError::invalid(format!("unknown record: {name}")))?;
            Ok(ToolOutput::new(format!("Schema of {name}"), schema::of(k)))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "export_data",
        vec![
            sections(),
            arg("from", string()),
            arg("until", string()),
            arg("dir", string()),
            arg("to", enumeration(&["folder", "inline"])),
            arg("cursor", string()),
        ],
        |c, a, _| async move {
            let kinds = kinds(&a)?;
            if str_arg(&a, "to") == Some("inline") {
                let v = export::inline(&c, &kinds, str_arg(&a, "cursor")).await?;
                let n = v["records"].as_array().map_or(0, Vec::len);
                let more = if v["next_cursor"].is_null() {
                    "no more"
                } else {
                    "more with next_cursor"
                };
                return Ok(ToolOutput::new(format!("{n} records · {more}"), v));
            }
            let r = range(str_arg(&a, "from"), str_arg(&a, "until"))?;
            let dir = absolute(str_arg(&a, "dir"))?;
            let v = export::to_folder(&c, &kinds, r, dir).await?;
            Ok(ToolOutput::new(
                format!(
                    "Exported {} records of {} days to {}",
                    v["records"],
                    v["days"],
                    v["path"].as_str().unwrap_or_default()
                ),
                v,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "prepare_data_folder",
        vec![arg("dir", string())],
        |_, a, _| async move {
            let dir = absolute(str_arg(&a, "dir"))?
                .ok_or_else(|| AppError::invalid("`dir` is required"))?;
            let v = export::prepare(&dir)?;
            Ok(ToolOutput::new(format!("Prepared {}", dir.display()), v))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "import_data",
        vec![
            arg("path", string()),
            arg("records", array_of(object())),
            sections(),
            arg("mode", enumeration(&MODES)),
            arg("dry_run", boolean()),
        ],
        |c, a, _| async move {
            let input = match (str_arg(&a, "path"), a["records"].as_array()) {
                (Some(p), None) => import::Input::Path(p.into()),
                (None, Some(r)) => import::Input::Records(r.clone()),
                _ => return Err(AppError::invalid("give either `path` or `records`")),
            };
            let req = import::Req {
                input,
                kinds: kinds(&a)?,
                mode: mode(str_arg(&a, "mode"))?,
                dry_run: a["dry_run"] == true,
            };
            let dry_run = req.dry_run;
            let t = import::run(&c, req).await?;
            Ok(ToolOutput::new(summary(&t, dry_run), result(t, dry_run)?))
        },
    )
}

#[derive(Deserialize)]
struct ExportArgs {
    #[serde(default)]
    sections: Vec<String>,
    from: Option<String>,
    until: Option<String>,
    dir: Option<String>,
}

#[derive(Deserialize)]
struct ImportArgs {
    path: String,
    #[serde(default)]
    sections: Vec<String>,
    mode: Option<String>,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct DirArgs {
    dir: String,
}

/// 설정 → 가져오기 · 내보내기. 데이터를 바꾸거나 폴더에 쓰는 일은 화면에서 누를 때만 한다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "data.info", |c, _: NoArgs| async move {
        let downloads = dirs::download_dir().filter(|d| d.is_dir());
        let dir = downloads.unwrap_or_else(|| c.paths.data_dir().join("exports"));
        Ok(json!({"default_dir": dir, "sections": SECTIONS, "modes": MODES}))
    });
    r.handle(&ctx, "data.export", |c, a: ExportArgs| async move {
        require_screen()?;
        let kinds = kinds_of(&a.sections)?;
        let r = range(a.from.as_deref(), a.until.as_deref())?;
        export::to_folder(&c, &kinds, r, absolute(a.dir.as_deref())?).await
    });
    r.handle(&ctx, "data.import", |c, a: ImportArgs| async move {
        if !a.dry_run {
            require_screen()?;
        }
        let req = import::Req {
            input: import::Input::Path(PathBuf::from(&a.path)),
            kinds: kinds_of(&a.sections)?,
            mode: mode(a.mode.as_deref())?,
            dry_run: a.dry_run,
        };
        let t = import::run(&c, req).await?;
        result(t, a.dry_run)
    });
    r.handle(&ctx, "data.prepare", |_, a: DirArgs| async move {
        require_screen()?;
        export::prepare(&PathBuf::from(a.dir))
    });
    r
}
