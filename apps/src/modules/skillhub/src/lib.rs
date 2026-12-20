//! 「스킬」 화면: 코딩 에이전트(Claude · Antigravity · Codex · Grok)의 스킬 · MCP 서버 · 사용 기록과 보관함.
//!
//! 에이전트 폴더에 쓰는 일(저장 · 넣기 · 빼기 · 지우기), 모델 평가, MCP 서버 상태 확인 · 로그인은 화면에서 사람이 누를 때만 한다.

mod auth;
mod events;
mod folder;
mod inventory;
mod library;
mod lint;
mod providers;
mod review;
mod schema;
mod setup;
mod tools;
mod usage;
mod view;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Timelike, Utc};
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::time::{day_range, local, today_kst};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_model::{JsonModel, LiveModel, ModelCall};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc, require_screen};

pub use providers::{AGENT_HOME_ENV, Homes, Provider};
pub use setup::{HOOK_COMMAND, MCP_NAME, MCP_PATH};
pub use tools::{on_call, record_tool, tools};

use folder::Info;
use providers::{McpEntry, PROVIDERS};
use setup::Part;
use usage::{Event, Kind, Total};
use view::{
    DIR_KEY, DirRows, LIBRARY_KEY, LibraryOut, LibraryRow, McpDetail, McpOut, Overview,
    ProviderOut, Saved, ScanOut, SkillDetail, SkillOut, SkillRow,
};

const SCOPE: &str = "skillhub";
const RESCAN_AFTER: chrono::Duration = chrono::Duration::minutes(10);
const REVIEW_TIMEOUT: Duration = Duration::from_secs(180);
const DETAIL_TEXT_CHARS: usize = 40_000;
const DETAIL_FILES: usize = 200;
/// 기록 파일을 다시 보는 간격. 바뀐 파일의 새 줄만 읽는다.
const WATCH_EVERY: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Default)]
struct ScanState {
    running: bool,
    /// 끝나면 바뀐 것이 없어도 화면에 알린다.
    asked: bool,
    finished: Option<DateTime<Utc>>,
    /// 마지막으로 읽을 때 있던 기록 파일 수.
    files: Option<usize>,
}

/// 바깥에 닿는 것. 시험은 임시 폴더 · 가짜 모델 · 열지 않는 폴더 열기를 넣는다.
pub struct Outside {
    pub homes: Homes,
    pub model: Arc<dyn JsonModel>,
    pub reveal: Arc<dyn Fn(&Path) -> AppResult<()> + Send + Sync>,
    /// hook 이 부를 `tting-task-manager` 명령줄 도구.
    pub cli: PathBuf,
}

/// 여러 요청이 함께 기다리는 평가 한 번. 오류는 기다리는 쪽마다 다시 만들어 준다.
type ReviewJob = Shared<BoxFuture<'static, Result<review::Review, Arc<AppError>>>>;

pub struct Hub {
    ctx: Arc<Ctx>,
    out: Outside,
    cache: Arc<folder::Cache>,
    scan: Mutex<ScanState>,
    /// 에이전트 설정 파일은 한 번에 하나만 고친다.
    setup: tokio::sync::Mutex<()>,
    reviews: Mutex<HashMap<String, ReviewJob>>,
    auth: auth::Auth,
}

static HUBS: OnceLock<Mutex<Vec<(usize, Arc<Hub>)>>> = OnceLock::new();

const CLI_BIN: &str = "tting-task-manager";

/// 앱 서버와 같은 폴더에 놓이는 실행 파일.
fn beside_me(name: &str) -> PathBuf {
    let me = std::env::current_exe().unwrap_or_default();
    me.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

pub fn hub(ctx: &Arc<Ctx>) -> Arc<Hub> {
    let live = Outside {
        homes: Homes::from_env().with_inbox(ctx.paths.usage_dir()),
        model: Arc::new(LiveModel),
        reveal: Arc::new(tting_task_manager_platform::reveal_in_file_manager),
        cli: beside_me(CLI_BIN),
    };
    hub_with(ctx, live)
}

/// 바깥에 닿는 것을 정해 만든다. 이미 있으면 그것을 돌려준다.
pub fn hub_with(ctx: &Arc<Ctx>, out: Outside) -> Arc<Hub> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = HUBS
        .get_or_init(Default::default)
        .lock()
        .expect("skillhub lock");
    if let Some((_, h)) = all.iter().find(|(k, _)| *k == key) {
        return h.clone();
    }
    let h = Arc::new(Hub {
        ctx: ctx.clone(),
        out,
        cache: Arc::default(),
        scan: Mutex::default(),
        setup: tokio::sync::Mutex::default(),
        reviews: Mutex::default(),
        auth: auth::Auth::default(),
    });
    all.push((key, h.clone()));
    h
}

/// 스킬 키가 가리키는 폴더. 경로는 지금 읽은 목록에서만 나온다.
struct Located {
    folder: String,
    dir: PathBuf,
    info: Arc<Info>,
}

/// 보관함 · 내 디렉토리의 스킬과 `SKILL.md` 본문(머리말을 뺀 글).
#[derive(Debug, Clone)]
pub struct KeptText {
    pub key: String,
    pub name: String,
    /// 화면에 적는 폴더 (`~/…`). 보관함은 없다.
    pub dir: Option<String>,
    pub text: String,
}

/// 끝난 평가를 진행 표에서 뺀다. 평가가 도중에 죽어도 빠진다.
struct ReviewSlot {
    hub: Arc<Hub>,
    key: String,
}

impl Drop for ReviewSlot {
    fn drop(&mut self) {
        let mut running = self.hub.reviews.lock().expect("skillhub reviews lock");
        running.remove(&self.key);
    }
}

fn same_error(e: &AppError) -> AppError {
    let text = e.text().to_string();
    let copy = match e {
        AppError::Invalid(_) => AppError::invalid(text),
        AppError::NotFound(_) => AppError::not_found(text),
        AppError::Conflict(_) => AppError::conflict(text),
        AppError::Forbidden(_) => AppError::forbidden(text),
        AppError::Unavailable(_) => AppError::unavailable(text),
        AppError::Internal(_) => AppError::internal(text),
    };
    match e.key() {
        Some(key) => copy.with_key(key, e.vars().clone()),
        None => copy,
    }
}

/// 폴더와 설정 파일에서 읽은 것 한 벌.
struct Snapshot {
    providers: Vec<ProviderOut>,
    skills: Vec<SkillRow>,
    mcp: Vec<McpEntry>,
    lifetime: BTreeMap<String, (i64, Option<DateTime<Utc>>)>,
    library: Vec<LibraryRow>,
    dirs: Vec<DirRows>,
}

impl Snapshot {
    fn take(
        homes: &Homes,
        cache: &folder::Cache,
        library_dir: &std::path::Path,
        dirs: Vec<String>,
    ) -> Self {
        let providers = PROVIDERS
            .into_iter()
            .map(|p| {
                let agent = p.agent();
                let installed = agent.installed(homes);
                let write_root = agent.user_roots(homes).into_iter().next();
                ProviderOut {
                    id: p,
                    installed,
                    skills_dir: write_root
                        .filter(|_| installed)
                        .map(|r| homes.display(&r.dir)),
                    usage: agent.recording(homes),
                    token_usage: agent.token_usage(),
                }
            })
            .collect::<Vec<_>>();
        let row = |key: String, entry: library::Entry| {
            let info = cache.info(&entry.dir);
            let state = |p: &ProviderOut| {
                if !p.installed {
                    return library::InstallState::Unavailable;
                }
                let roots = p.id.agent().user_roots(homes);
                library::state(info.hash(), &roots, &entry.name, |dir| {
                    cache.info(dir).hash().map(str::to_string)
                })
            };
            LibraryRow {
                installs: providers.iter().map(|p| (p.id, state(p))).collect(),
                key,
                entry,
                info,
            }
        };
        let library: Vec<LibraryRow> = library::list(library_dir)
            .into_iter()
            .map(|e| row(format!("{LIBRARY_KEY}{}", e.name), e))
            .collect();
        let dirs = dirs
            .into_iter()
            .map(|path| {
                let dir = std::path::Path::new(&path);
                let skills = library::list_dir(dir).into_iter();
                DirRows {
                    found: dir.is_dir(),
                    skills: skills
                        .map(|e| row(format!("{DIR_KEY}{}", e.dir.display()), e))
                        .collect(),
                    path,
                }
            })
            .collect();
        let skills = inventory::skills(homes)
            .into_iter()
            .map(|found| {
                let info = cache.info(&found.dir);
                let folder = found.dir.file_name().map(|n| n.to_string_lossy());
                let kept = library
                    .iter()
                    .find(|l| Some(l.entry.name.as_str()) == folder.as_deref());
                let saved = kept.map(|l| match (info.hash(), l.info.hash()) {
                    (Some(a), Some(b)) if a == b => Saved::Same,
                    _ => Saved::Differs,
                });
                SkillRow { found, info, saved }
            })
            .collect();
        let claude = Provider::Claude.agent().installed(homes);
        Self {
            providers,
            skills,
            mcp: inventory::mcp(homes),
            lifetime: if claude {
                providers::lifetime_counters(homes)
            } else {
                BTreeMap::new()
            },
            library,
            dirs,
        }
    }

    /// 보관함이나 사용자가 정한 폴더의 스킬. 에이전트의 스킬이면 `None`.
    fn kept(&self, key: &str) -> Option<AppResult<&LibraryRow>> {
        if !key.starts_with(LIBRARY_KEY) && !key.starts_with(DIR_KEY) {
            return None;
        }
        let mut rows = self
            .library
            .iter()
            .chain(self.dirs.iter().flat_map(|d| &d.skills));
        let row = rows.find(|l| l.key == key);
        Some(row.ok_or_else(|| AppError::not_found(format!("skill {key}"))))
    }

    fn installed(&self, p: Provider) -> bool {
        self.providers.iter().any(|x| x.id == p && x.installed)
    }
}

struct Rows {
    snapshot: Snapshot,
    skills: Vec<SkillOut>,
    mcp: Vec<McpOut>,
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(AppError::internal)
}

fn kept<'a>(snapshot: &'a Snapshot, key: &str) -> AppResult<&'a LibraryRow> {
    snapshot
        .kept(key)
        .unwrap_or_else(|| Err(AppError::invalid(format!("not a kept skill: {key}"))))
}

fn parse_key(key: &str) -> AppResult<(Provider, &str)> {
    key.split_once(':')
        .and_then(|(p, id)| Some((Provider::parse(p)?, id)))
        .filter(|(_, id)| !id.is_empty())
        .ok_or_else(|| AppError::invalid(format!("bad skillhub key: {key}")))
}

impl Hub {
    fn library_dir(&self) -> PathBuf {
        self.ctx.paths.skill_library_dir()
    }

    async fn snapshot(&self) -> AppResult<Snapshot> {
        let (homes, cache, dir) = (
            self.out.homes.clone(),
            self.cache.clone(),
            self.library_dir(),
        );
        let dirs = self.ctx.config().skills.dirs;
        blocking(move || Snapshot::take(&homes, &cache, &dir, dirs)).await
    }

    async fn rows(&self) -> AppResult<Rows> {
        let snapshot = self.snapshot().await?;
        let from = view::recent_from(today_kst());
        let (totals, shown) = self
            .ctx
            .app_sqlite()?
            .read(move |c| Ok((usage::totals(c, from)?, usage::shown_names(c)?)))
            .await?;
        let totals: Vec<Total> = totals
            .into_iter()
            .filter(|t| snapshot.installed(t.provider))
            .collect();
        let skills = view::skills(
            &self.out.homes,
            &snapshot.skills,
            &totals,
            &snapshot.lifetime,
        );
        let mut entries = snapshot.mcp.clone();
        self.auth.add_unlisted(&mut entries);
        let mut mcp = view::mcp(&entries, &totals, &shown);
        self.auth.decorate(&mut mcp, &self.out.homes);
        Ok(Rows {
            snapshot,
            skills,
            mcp,
        })
    }

    /// 한 번에 하나만 돈다. `force` 가 아니면 마지막으로 읽은 지 오래됐을 때만 시작한다.
    /// 돌려주는 값은 시작을 정한 그 순간의 상태다: 방금 시작했으면 `running` 이다.
    fn start_scan(self: &Arc<Self>, force: bool) -> ScanState {
        let state = {
            let mut s = self.scan.lock().expect("skillhub scan lock");
            let stale = s.finished.is_none_or(|t| Utc::now() - t > RESCAN_AFTER);
            s.asked |= force || (stale && !s.running);
            if s.running || !s.asked {
                return *s;
            }
            s.running = true;
            *s
        };
        let hub = self.clone();
        tokio::spawn(async move { hub.read_logs().await });
        state
    }

    async fn read_logs(&self) {
        let started = std::time::Instant::now();
        let done = match self.ctx.app_sqlite() {
            Ok(db) => usage::scan(db, &self.out.homes).await,
            Err(e) => Err(e),
        };
        let ms = started.elapsed().as_millis() as u64;
        match &done {
            Ok(n) => {
                tracing::debug!(
                    files = n.files,
                    bytes = n.bytes,
                    added = n.added,
                    ms,
                    "usage scan finished"
                )
            }
            Err(e) => tracing::warn!(error = %e, "usage scan failed"),
        }
        let added = done.as_ref().is_ok_and(|n| n.added > 0);
        let asked = {
            let mut s = self.scan.lock().expect("skillhub scan lock");
            s.running = false;
            s.finished = Some(Utc::now());
            s.files = done.ok().map(|n| n.files).or(s.files);
            std::mem::take(&mut s.asked)
        };
        if added || asked {
            self.ctx.events.changed(SCOPE);
        }
    }

    /// 화면이 열려 있지 않아도 쓴 것이 곧바로 쌓이게, 앱이 떠 있는 동안 계속 본다.
    async fn watch(self: Arc<Self>) {
        self.rename_setup().await;
        loop {
            self.keep_hooks().await;
            let idle = {
                let mut s = self.scan.lock().expect("skillhub scan lock");
                !std::mem::replace(&mut s.running, true)
            };
            if idle {
                self.read_logs().await;
            }
            tokio::time::sleep(WATCH_EVERY).await;
        }
    }

    /// 앱 이름이 바뀌기 전에 넣어 둔 전용 MCP · 스킬을 새 이름으로 바꿔 넣는다. 실패한 에이전트는 다음에 켤 때 다시 한다.
    async fn rename_setup(&self) {
        let _one = self.setup.lock().await;
        let source = setup::skill_source(&self.ctx.paths.code_skills_dir());
        let mut changed = false;
        for p in PROVIDERS {
            let (homes, library, src) =
                (self.out.homes.clone(), self.library_dir(), source.clone());
            let installed = blocking(move || p.agent().installed(&homes)).await;
            if !installed.unwrap_or(false) {
                continue;
            }
            let homes = self.out.homes.clone();
            let skill = blocking(move || setup::rename_skill(&homes, p, &src, &library)).await;
            let mcp = setup::rename_mcp(&self.out.homes, p, &self.mcp_url()).await;
            for done in [skill.and_then(|r| r), mcp] {
                match done {
                    Ok(done) => changed |= done,
                    Err(e) => {
                        tracing::warn!(agent = p.id(), error = %e, "setup kept under the old app name")
                    }
                }
            }
        }
        if changed {
            self.ctx.events.changed(SCOPE);
        }
    }

    async fn keep_hooks(&self) {
        for p in PROVIDERS.into_iter().filter(|p| p.agent().needs_hook()) {
            if let Err(e) = self.keep_hook(p).await {
                tracing::debug!(agent = p.id(), error = %e, "usage hook not kept");
            }
        }
    }

    async fn keep_hook(&self, p: Provider) -> AppResult<()> {
        let wanted = self.ctx.app_sqlite()?;
        if !self.out.cli.is_file() || !wanted.read(move |c| setup::hook_wanted(c, p)).await? {
            return Ok(());
        }
        let _one = self.setup.lock().await;
        let (homes, command) = (self.out.homes.clone(), self.hook_command(p));
        if blocking(move || setup::keep_hook(&homes, p, &command)).await?? {
            self.ctx.events.changed(SCOPE);
        }
        Ok(())
    }

    fn hook_command(&self, p: Provider) -> String {
        tting_task_manager_platform::shell_command(
            &self.out.cli,
            &format!("{HOOK_COMMAND} {}", p.id()),
        )
    }

    pub async fn setup(&self) -> AppResult<setup::Setup> {
        let homes = self.out.homes.clone();
        let source = setup::skill_source(&self.ctx.paths.code_skills_dir());
        let url = self.mcp_url();
        blocking(move || setup::view(&homes, &source, url)).await
    }

    fn mcp_url(&self) -> String {
        format!("{}{MCP_PATH}", self.ctx.config().ports.app_url())
    }

    pub async fn set_setup(&self, p: Provider, part: Part, on: bool) -> AppResult<setup::Setup> {
        {
            let _one = self.setup.lock().await;
            match part {
                Part::Mcp => setup::set_mcp(&self.out.homes, p, on, &self.mcp_url()).await?,
                Part::Skill => self.set_skill(p, on).await?,
                Part::Hook => self.set_hook(p, on).await?,
            }
        }
        self.ctx.events.changed(SCOPE);
        self.setup().await
    }

    async fn set_skill(&self, p: Provider, on: bool) -> AppResult<()> {
        let homes = self.out.homes.clone();
        let source = setup::skill_source(&self.ctx.paths.code_skills_dir());
        let library = self.library_dir();
        blocking(move || setup::set_skill(&homes, p, on, &source, &library)).await?
    }

    async fn set_hook(&self, p: Provider, on: bool) -> AppResult<()> {
        if !p.agent().needs_hook() {
            return Err(AppError::invalid(format!("{} needs no hook", p.id())));
        }
        let db = self.ctx.app_sqlite()?;
        db.write(move |tx| setup::want_hook(tx, p, on)).await?;
        let (homes, command) = (self.out.homes.clone(), self.hook_command(p));
        blocking(move || setup::set_hook(&homes, on.then_some(command.as_str()))).await?
    }

    async fn index(&self) -> AppResult<events::Index> {
        let rows = self.rows().await?;
        Ok(events::Index::new(&rows.skills, &rows.mcp))
    }

    /// `[from, to]` 날의 사용. `keys` 로 거르려면 목록을 읽어야 해서, 필요할 때만 `index` 를 만든다.
    async fn used(
        &self,
        from: NaiveDate,
        to: NaiveDate,
        f: events::FilterArgs,
        index: Option<&events::Index>,
    ) -> AppResult<Vec<usage::Row>> {
        let names = match (&f.keys, index) {
            (None, _) => None,
            (Some(keys), Some(index)) => Some(index.names_of(keys)),
            (Some(keys), None) => Some(self.index().await?.names_of(keys)),
        };
        let filter = usage::Filter {
            agent: f.agent,
            kind: f.kind,
            q: f.q,
            names,
        };
        let (start, end) = (day_range(from).0, day_range(to).1);
        let db = self.ctx.app_sqlite()?;
        db.read(move |c| usage::rows(c, start, end, &filter)).await
    }

    pub async fn usage(&self, days: i64, f: events::FilterArgs) -> AppResult<events::Grid> {
        let today = today_kst();
        let days = days.clamp(1, events::MAX_DAYS);
        let from = today - chrono::Duration::days(days - 1);
        let agent = f.agent.clone();
        let all = events::FilterArgs { agent: None, ..f };
        let rows = self.used(from, today, all, None).await?;
        let first = self.ctx.app_sqlite()?.read(usage::first_at).await?;
        Ok(events::grid(&rows, agent.as_deref(), today, days, first))
    }

    pub(crate) async fn names(
        &self,
        days: i64,
        f: events::FilterArgs,
        limit: usize,
    ) -> AppResult<Vec<events::NameCalls>> {
        let today = today_kst();
        let from = today - chrono::Duration::days(days.clamp(1, events::MAX_DAYS) - 1);
        let index = self.index().await?;
        let rows = self.used(from, today, f, Some(&index)).await?;
        let rows = rows.into_iter().map(|r| index.event(r)).collect();
        Ok(events::names(rows, limit))
    }

    pub async fn events(&self, a: EventArgs) -> AppResult<events::EventPage> {
        if a.hour.is_some_and(|h| h > 23) {
            return Err(AppError::invalid("hour must be 0 to 23"));
        }
        let limit = a.limit.unwrap_or(events::PAGE).clamp(1, events::MAX_ROWS);
        let index = self.index().await?;
        let mut rows = self.used(a.day, a.day, a.filter, Some(&index)).await?;
        rows.retain(|r| a.hour.is_none_or(|h| local(r.at).hour() == h));
        let more = rows.len() > limit;
        rows.truncate(limit);
        Ok(events::EventPage {
            items: rows.into_iter().map(|r| index.event(r)).collect(),
            more,
        })
    }

    /// 기록 파일을 읽지 못하는 AI 가 전용 MCP 로 알려 온 사용.
    async fn record(&self, agent: String, e: Event) -> AppResult<()> {
        let db = self.ctx.app_sqlite()?;
        let id = tting_task_manager_base::ids::new_id();
        db.write(move |tx| usage::add_event(tx, &agent, &id, &e))
            .await?;
        self.ctx.events.changed(SCOPE);
        Ok(())
    }

    /// 이 프로세스가 아직 읽지 않았으면 지난번까지 읽어 둔 파일 수를 보인다.
    async fn scan_out(&self, s: ScanState) -> AppResult<ScanOut> {
        let known = self.ctx.app_sqlite()?.read(usage::file_count).await?;
        Ok(ScanOut {
            running: s.running,
            scanned_at: s.finished,
            files: s.files.map_or(known, |n| n as i64),
        })
    }

    pub async fn overview(self: &Arc<Self>) -> AppResult<Overview> {
        // 확인 상태를 목록보다 먼저 읽는다: 「끝남」으로 보이면 목록에 그 결과가 들어 있다
        let mcp_checks = self.auth.checks(&self.out.homes);
        let rows = self.rows().await?;
        let scan = self.start_scan(false);
        Ok(Overview {
            providers: rows.snapshot.providers,
            skills: rows.skills,
            mcp: rows.mcp,
            library: rows
                .snapshot
                .library
                .iter()
                .map(view::library_out)
                .collect(),
            dirs: rows
                .snapshot
                .dirs
                .iter()
                .map(|d| view::dir_out(&self.out.homes, d))
                .collect(),
            scan: self.scan_out(scan).await?,
            mcp_checks,
        })
    }

    pub async fn rescan(self: &Arc<Self>) -> AppResult<ScanOut> {
        let scan = self.start_scan(true);
        self.scan_out(scan).await
    }

    async fn days(
        &self,
        provider: Provider,
        kind: Kind,
        names: Vec<String>,
    ) -> AppResult<Vec<view::DayOut>> {
        let today = today_kst();
        let from = view::recent_from(today);
        let seen = self
            .ctx
            .app_sqlite()?
            .read(move |c| usage::days(c, provider, kind, &names, from))
            .await?;
        Ok(view::days(today, &seen))
    }

    pub async fn skill(&self, key: &str) -> AppResult<SkillDetail> {
        let rows = self.rows().await?;
        let missing = || AppError::not_found(format!("skill {key}"));
        let (skill, info) = match rows.snapshot.kept(key) {
            Some(row) => {
                let row = row?;
                (
                    view::library_skill(&self.out.homes, row),
                    Some(row.info.clone()),
                )
            }
            None => {
                parse_key(key)?;
                let skill = rows
                    .skills
                    .into_iter()
                    .find(|s| s.key == key)
                    .ok_or_else(missing)?;
                let found = rows.snapshot.skills.iter();
                let info = found
                    .filter(|r| r.found.provider == skill.provider && r.found.id == skill.id)
                    .map(|r| r.info.clone())
                    .next();
                (skill, info)
            }
        };
        let read = info.clone();
        let (text, mark) = blocking(move || {
            let text = read.as_ref().and_then(|i| i.text());
            let mark = read
                .zip(text.as_ref())
                .map(|(i, t)| review::fingerprint(&i, t));
            (text, mark)
        })
        .await?;
        let days = self
            .days(skill.provider, Kind::Skill, skill.usage_names.clone())
            .await?;
        let review = review::get(self.ctx.app_sqlite()?, key, mark).await?;
        let files = info.iter().flat_map(|i| &i.listing.files);
        Ok(SkillDetail {
            checks: info.as_ref().map(|i| i.checks.clone()).unwrap_or_default(),
            file_list: files
                .take(DETAIL_FILES)
                .map(|f| view::FileOut {
                    path: f.rel.clone(),
                    bytes: f.bytes,
                })
                .collect(),
            text: text.map(|t| clip(&tting_task_manager_scrub::scrub(&t), DETAIL_TEXT_CHARS)),
            days,
            tokens: skill.split,
            review,
            skill,
        })
    }

    pub async fn mcp(&self, key: &str) -> AppResult<McpDetail> {
        parse_key(key)?;
        let rows = self.rows().await?;
        let mcp = rows
            .mcp
            .into_iter()
            .find(|m| m.key == key)
            .ok_or_else(|| AppError::not_found(format!("MCP server {key}")))?;
        Ok(McpDetail {
            tools: mcp.all_tools.clone(),
            days: self
                .days(mcp.provider, Kind::Mcp, vec![mcp.name.clone()])
                .await?,
            tokens: mcp.split,
            mcp,
        })
    }

    async fn kept_row(&self, key: &str) -> AppResult<LibraryOut> {
        self.ctx.events.changed(SCOPE);
        let snapshot = self.snapshot().await?;
        kept(&snapshot, key).map(view::library_out)
    }

    pub async fn save(&self, key: &str, replace: bool) -> AppResult<LibraryOut> {
        let (provider, id) = parse_key(key)?;
        let snapshot = self.snapshot().await?;
        let row = snapshot.skills.iter();
        let found = row
            .map(|r| &r.found)
            .find(|f| f.provider == provider && f.id == id)
            .ok_or_else(|| AppError::not_found(format!("skill {key} has no folder")))?;
        let name = inventory::leaf(&found.id).to_string();
        library::check_name(&name)?;
        let origin = library::Origin {
            provider,
            id: id.to_string(),
        };
        let (dir, source, saved) = (self.library_dir(), found.dir.clone(), name.clone());
        blocking(move || library::save(&dir, &saved, &source, origin, replace)).await??;
        self.kept_row(&format!("{LIBRARY_KEY}{name}")).await
    }

    async fn roots(&self, provider: Provider) -> AppResult<Vec<providers::UserRoot>> {
        let homes = self.out.homes.clone();
        let (installed, roots) = blocking(move || {
            let agent = provider.agent();
            (agent.installed(&homes), agent.user_roots(&homes))
        })
        .await?;
        if !installed || roots.is_empty() {
            return Err(AppError::unavailable(format!(
                "{} is not installed on this computer",
                provider.id()
            )));
        }
        Ok(roots)
    }

    /// 보관함이나 사용자가 정한 폴더의 스킬을 에이전트에 넣는다.
    pub async fn install(
        &self,
        key: &str,
        provider: Provider,
        replace: bool,
    ) -> AppResult<LibraryOut> {
        let roots = self.roots(provider).await?;
        let entry = kept(&self.snapshot().await?, key)?.entry.clone();
        let library = self.library_dir();
        blocking(move || {
            library::put(&library, &entry.dir, &entry.name, provider, &roots, replace)
        })
        .await??;
        self.kept_row(key).await
    }

    pub async fn uninstall(&self, key: &str, provider: Provider) -> AppResult<LibraryOut> {
        let roots = self.roots(provider).await?;
        let entry = kept(&self.snapshot().await?, key)?.entry.clone();
        let library = self.library_dir();
        blocking(move || library::uninstall(&library, &entry.dir, &entry.name, provider, &roots))
            .await??;
        self.kept_row(key).await
    }

    pub async fn delete(&self, name: &str) -> AppResult<Value> {
        let (dir, n) = (self.library_dir(), name.to_string());
        blocking(move || library::delete(&dir, &n)).await??;
        self.ctx.events.changed(SCOPE);
        Ok(json!({}))
    }

    pub async fn kept_texts(&self) -> AppResult<Vec<KeptText>> {
        let snapshot = self.snapshot().await?;
        let homes = self.out.homes.clone();
        blocking(move || {
            let of = |l: &LibraryRow, dir: Option<String>| {
                Some(KeptText {
                    key: l.key.clone(),
                    name: l.entry.name.clone(),
                    dir,
                    text: folder::parse(&l.info.text()?).body.trim().to_string(),
                })
            };
            let library = snapshot.library.iter().filter_map(|l| of(l, None));
            let dirs = snapshot.dirs.iter().flat_map(|d| {
                let shown = homes.display(Path::new(&d.path));
                d.skills
                    .iter()
                    .filter_map(move |l| of(l, Some(shown.clone())))
            });
            library.chain(dirs).collect()
        })
        .await
    }

    /// 본문을 바꾸고 머리말은 그대로 둔다. 그 사이 파일이 `was` 와 달라졌으면 쓰지 않는다.
    pub async fn rewrite(&self, key: &str, was: &str, text: &str) -> AppResult<()> {
        let snapshot = self.snapshot().await?;
        let dir = kept(&snapshot, key)?.entry.dir.clone();
        let (was, text) = (was.trim().to_string(), text.trim().to_string());
        blocking(move || folder::rewrite(&dir, &was, &text)).await??;
        self.ctx.events.changed(SCOPE);
        Ok(())
    }

    async fn located(&self, key: &str) -> AppResult<Located> {
        let snapshot = self.snapshot().await?;
        let missing = || AppError::not_found(format!("skill {key} has no folder"));
        match snapshot.kept(key) {
            Some(row) => row.map(|l| Located {
                folder: l.entry.name.clone(),
                dir: l.entry.dir.clone(),
                info: l.info.clone(),
            }),
            None => {
                let (provider, id) = parse_key(key)?;
                let mut rows = snapshot.skills.into_iter();
                let row = rows.find(|r| r.found.provider == provider && r.found.id == id);
                row.map(|r| Located {
                    folder: inventory::leaf(&r.found.id).to_string(),
                    dir: r.found.dir,
                    info: r.info,
                })
                .ok_or_else(missing)
            }
        }
    }

    pub async fn reveal(&self, key: &str) -> AppResult<Value> {
        let at = self.located(key).await?;
        let open = self.out.reveal.clone();
        blocking(move || open(&at.dir)).await??;
        Ok(json!({}))
    }

    /// 평가는 요청과 떨어진 작업으로 돌아, 화면이 기다리다 끊겨도 끝까지 가서 저장된다.
    /// 같은 스킬을 평가하는 중에 또 부르면 모델을 다시 부르지 않고 그 결과를 함께 기다린다.
    pub async fn review(self: &Arc<Self>, key: String) -> AppResult<review::Review> {
        let job = {
            let mut running = self.reviews.lock().expect("skillhub reviews lock");
            match running.get(&key) {
                Some(job) => job.clone(),
                None => {
                    let slot = ReviewSlot {
                        hub: self.clone(),
                        key: key.clone(),
                    };
                    let task = tokio::spawn(async move {
                        let done = slot.hub.judge(&slot.key).await;
                        done.map_err(Arc::new)
                    });
                    let job = async move {
                        task.await
                            .unwrap_or_else(|e| Err(Arc::new(AppError::internal(e))))
                    }
                    .boxed()
                    .shared();
                    running.insert(key, job.clone());
                    job
                }
            }
        };
        job.await.map_err(|e| same_error(&e))
    }

    async fn judge(&self, key: &str) -> AppResult<review::Review> {
        let Located { folder, info, .. } = self.located(key).await?;
        let read = info.clone();
        let (text, mark) = blocking(move || {
            let text = read.text();
            let mark = text.as_ref().map(|t| review::fingerprint(&read, t));
            (text, mark)
        })
        .await?;
        let (Some(text), Some(mark)) = (text, mark) else {
            return Err(review::missing_file(key));
        };
        let system = self
            .ctx
            .skills
            .get()
            .require_section(review::SKILL, "system")?
            .to_string();
        let model = self.ctx.config().models.judge;
        let lang = self.ctx.lang();
        let call = ModelCall {
            model: &model,
            system: &system,
            input: &review::input(&folder, &info, &text),
            schema: &schema::REVIEW,
            timeout: REVIEW_TIMEOUT,
            language: &lang,
        };
        let verdict = review::verdict(&self.out.model.run(call).await?.value)?;
        let saved = review::put(self.ctx.app_sqlite()?, key, &mark, &model, verdict).await?;
        self.ctx.events.changed(SCOPE);
        Ok(saved)
    }
}

#[derive(Deserialize)]
struct UsageArgs {
    days: i64,
    #[serde(flatten)]
    filter: events::FilterArgs,
}

#[derive(Deserialize)]
pub struct EventArgs {
    pub day: NaiveDate,
    pub hour: Option<u32>,
    pub limit: Option<usize>,
    #[serde(flatten)]
    pub filter: events::FilterArgs,
}

#[derive(Deserialize)]
struct SetupArgs {
    agent: Provider,
    part: Part,
    on: bool,
}

#[derive(Deserialize)]
struct KeyArgs {
    key: String,
}

#[derive(Deserialize)]
struct SaveArgs {
    key: String,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize)]
struct InstallArgs {
    key: String,
    provider: Provider,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize)]
struct UninstallArgs {
    key: String,
    provider: Provider,
}

#[derive(Deserialize)]
struct NameArgs {
    name: String,
}

#[derive(Deserialize)]
struct McpCheckArgs {
    provider: Provider,
    key: Option<String>,
    #[serde(default = "yes")]
    force: bool,
}

fn yes() -> bool {
    true
}

pub fn spawn_loops(ctx: Arc<Ctx>) {
    tokio::spawn(hub(&ctx).watch());
}

/// hook 이 준 입력에서 남길 줄들. 어느 에이전트의 hook 인지 모르면 없다.
pub fn hook_lines(agent: &str, input: &[u8]) -> Vec<String> {
    match (Provider::parse(agent), serde_json::from_slice(input)) {
        (Some(Provider::Cursor), Ok(input)) => usage::cursor::lines(&input, Utc::now()),
        _ => Vec::new(),
    }
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "skillhub.overview", |c, _: NoArgs| async move {
        hub(&c).overview().await
    });
    r.handle(&ctx, "skillhub.skill", |c, a: KeyArgs| async move {
        hub(&c).skill(&a.key).await
    });
    r.handle(&ctx, "skillhub.mcp", |c, a: KeyArgs| async move {
        hub(&c).mcp(&a.key).await
    });
    r.handle(&ctx, "skillhub.rescan", |c, _: NoArgs| async move {
        hub(&c).rescan().await
    });
    r.handle(&ctx, "skillhub.usage", |c, a: UsageArgs| async move {
        hub(&c).usage(a.days, a.filter).await
    });
    r.handle(&ctx, "skillhub.events", |c, a: EventArgs| async move {
        hub(&c).events(a).await
    });
    r.handle(&ctx, "skillhub.setup", |c, _: NoArgs| async move {
        hub(&c).setup().await
    });
    r.handle(&ctx, "skillhub.setup_set", |c, a: SetupArgs| async move {
        require_screen()?;
        hub(&c).set_setup(a.agent, a.part, a.on).await
    });
    r.handle(&ctx, "skillhub.save", |c, a: SaveArgs| async move {
        require_screen()?;
        hub(&c).save(&a.key, a.replace).await
    });
    r.handle(&ctx, "skillhub.install", |c, a: InstallArgs| async move {
        require_screen()?;
        hub(&c).install(&a.key, a.provider, a.replace).await
    });
    r.handle(
        &ctx,
        "skillhub.uninstall",
        |c, a: UninstallArgs| async move {
            require_screen()?;
            hub(&c).uninstall(&a.key, a.provider).await
        },
    );
    r.handle(&ctx, "skillhub.delete", |c, a: NameArgs| async move {
        require_screen()?;
        hub(&c).delete(&a.name).await
    });
    r.handle(&ctx, "skillhub.review", |c, a: KeyArgs| async move {
        require_screen()?;
        hub(&c).review(a.key).await
    });
    r.handle(&ctx, "skillhub.reveal", |c, a: KeyArgs| async move {
        require_screen()?;
        hub(&c).reveal(&a.key).await
    });
    r.handle(
        &ctx,
        "skillhub.mcp_check",
        |c, a: McpCheckArgs| async move {
            require_screen()?;
            hub(&c).check_mcp(a.provider, a.key, a.force).await
        },
    );
    r.handle(&ctx, "skillhub.mcp_login", |c, a: KeyArgs| async move {
        require_screen()?;
        hub(&c).login_mcp(&a.key).await
    });
    r.handle(
        &ctx,
        "skillhub.mcp_login_cancel",
        |c, a: KeyArgs| async move {
            require_screen()?;
            hub(&c).cancel_login(&a.key).await
        },
    );
    r
}
