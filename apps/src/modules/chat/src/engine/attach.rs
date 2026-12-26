//! 호스트가 맡은 CLI 에 붙기. 줄을 차례로 처리하며 처리한 번호와 상태를 호스트에 맡기고(`save`),
//! 앱 서버가 다시 뜨면 맡긴 상태에서 이어 간다.
//!
//! 앱 서버가 죽은 순간에 따라 밀린 줄 가운데 이미 DB 에 저장한 것이 있을 수 있다. 저장할 때마다 그 자리(`At`)를
//! 같은 트랜잭션에 적어 두었으므로, 거기까지는 상태만 따라가고(`fold`) 저장 · 이벤트는 다시 하지 않는다.

use std::collections::HashSet;

use tokio::sync::mpsc::UnboundedReceiver;
use tting_task_manager_cli_host::{Attached, Entry, EntryKind, SessionInfo};

use super::*;
use crate::acp::AcpParser;

/// 처리한 줄을 이만큼 모아 알린다. 호스트의 보관 한도보다 훨씬 작아야 CLI 가 기다리지 않는다.
const SAVE_BYTES: usize = 256 * 1024;
const SAVE_EVERY: Duration = Duration::from_secs(1);
/// 이어 갈 수 없는 CLI 가 스스로 끝날 시간. 앱 서버가 켜지기를 기다리게 하므로 짧게 둔다
const DROP_GRACE: Duration = Duration::from_secs(3);
/// 밀린 줄을 받는 시간
const BACKLOG_WITHIN: Duration = Duration::from_secs(30);

/// 띄울 때 정해져 바뀌지 않는 것.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Info {
    pub launch: String,
    pub kind: String,
    pub engine: Engine,
    pub model: String,
    pub ask: Vec<String>,
    pub deny: Vec<String>,
    pub lang: String,
    pub url: String,
    #[serde(default)]
    pub plugins: String,
    pub cwd: PathBuf,
    pub temp: Option<PathBuf>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Parsers {
    claude: StreamParser,
    acp: AcpParser,
}

/// 호스트에 맡긴 것.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Saved {
    run: RunState,
    parsers: Parsers,
    guard: LoopGuard,
}

pub(super) struct Adopted {
    r: Arc<Running>,
    parsers: Parsers,
    from: Attached,
}

/// 줄 하나에 든 일의 자리. 한 줄에 여러 일이 있고, 일 하나가 두 번까지 저장한다.
fn pos_of(n: u64, item: usize) -> i64 {
    ((n as i64) << 20) | ((item.min(0xFFFF) as i64) << 4)
}

/// 밀린 줄을 다시 볼 때 아는 것.
#[derive(Default)]
struct Past {
    /// DB 에 저장한 마지막 자리
    saved: i64,
    /// 이미 답한 요청. 다시 카드를 띄우거나 두 번 답하지 않는다
    answered: HashSet<String>,
}

impl Past {
    fn new() -> Self {
        Self {
            saved: -1,
            ..Self::default()
        }
    }
}

impl Running {
    fn new(session_id: &str, host: Arc<Conn>, info: Info, st: RunState, from: &Attached) -> Self {
        let now = Instant::now();
        Self {
            session_id: session_id.into(),
            kind: info.kind,
            engine: info.engine,
            model: info.model,
            ask: info.ask,
            deny: info.deny,
            lang: info.lang,
            url: info.url,
            plugins: info.plugins,
            pid: Some(from.pid),
            started: now.checked_sub(from.age).unwrap_or(now),
            cwd: info.cwd,
            host,
            launch: info.launch,
            pos: AtomicI64::new(0),
            save: Notify::new(),
            interrupted: AtomicBool::new(false),
            interrupted_cost: Notify::new(),
            ended: watch::channel(false).0,
            st: Mutex::new(st),
        }
    }

    /// 도구 호출을 상태에 적는다.
    pub(super) fn note_tool(&self, id: &str, name: &str, input: &Value) {
        let mut st = self.st.lock().expect("st lock");
        st.names.insert(id.into(), name.into());
        let st = &mut *st;
        let at = st.command_dir.get_or_insert_with(|| self.cwd.clone());
        if self.kind == "app"
            && let Some(ran) = Ran::start(name, input, &self.cwd, at)
        {
            st.commands.insert(id.into(), ran);
        }
    }

    /// 끝난 도구가 명령이면 그 기록. 뒤에서 도는 명령은 나중에 보게 남긴다.
    pub(super) fn note_tool_result(&self, id: &str) -> Option<Ran> {
        let mut st = self.st.lock().expect("st lock");
        let ran = st.commands.remove(id)?;
        st.command_ended = Some(SystemTime::now());
        if ran.background {
            st.left.push((id.into(), ran));
            return None;
        }
        Some(ran)
    }

    /// 앱 서버가 보냈던 줄 하나를 상태에 적는다.
    fn note_sent(&self, tag: &Value) {
        let mut st = self.st.lock().expect("st lock");
        if let Some(id) = tag["answer"].as_str() {
            st.approvals.remove(id);
        }
        if let Some(seq) = tag["prompt"].as_i64() {
            st.busy = true;
            st.sent = st.sent.max(seq);
            st.queue.retain(|p| p.seq > seq);
            st.turn_text.clear();
            st.draft.clear();
            st.prompt_id = tag["id"].as_u64();
        }
        if let Some(id) = tag["id"].as_u64().or(tag["call"].as_u64()) {
            st.next_id = st.next_id.max(id);
        }
    }

    fn note_text(&self, text: &str) {
        let mut st = self.st.lock().expect("st lock");
        st.turn_text.push_str(text);
        st.draft.push_str(text);
    }

    fn note_turn_end(&self) {
        let mut st = self.st.lock().expect("st lock");
        st.busy = false;
        st.approvals.clear();
    }
}

impl ChatEngine {
    /// CLI 하나에 하나씩 주는 MCP 설정 폴더들.
    pub(super) fn mcp_dir(&self) -> PathBuf {
        self.ctx.paths.runtime_dir().join("cli-mcp")
    }

    pub(super) fn snapshot(&self, session: &str, st: &RunState, parsers: &Parsers) -> Value {
        let guard = self.guard(session, |g| g.clone());
        json!({"run": st, "parsers": parsers, "guard": guard})
    }

    /// 갓 띄운 CLI 의 줄을 처리하기 시작한다.
    pub(super) fn start_process(
        self: &Arc<Self>,
        session: &str,
        host: Arc<Conn>,
        info: Info,
        st: RunState,
        from: Attached,
    ) -> Arc<Running> {
        let r = Arc::new(Running::new(session, host, info, st, &from));
        tokio::spawn(
            self.clone()
                .pump(r.clone(), Parsers::default(), from.entries, 0),
        );
        r
    }

    fn save(&self, r: &Running, parsers: &Parsers, seen: u64) {
        let state = {
            let st = r.st.lock().expect("st lock");
            self.snapshot(&r.session_id, &st, parsers)
        };
        r.host.ack(&r.session_id, seen, state);
    }

    /// 나오는 줄을 순서대로 처리한다 (DB 기록 → 이벤트). `seen` 까지는 처리했다.
    async fn pump(
        self: Arc<Self>,
        r: Arc<Running>,
        mut parsers: Parsers,
        mut entries: UnboundedReceiver<Entry>,
        mut seen: u64,
    ) {
        let past = Past::new();
        let mut waiting: Option<(tokio::time::Instant, usize)> = None;
        loop {
            let due = waiting.map_or_else(tokio::time::Instant::now, |(t, _)| t);
            tokio::select! {
                e = entries.recv() => {
                    let Some(e) = e else {
                        return self.on_host_lost(&r).await;
                    };
                    let size = match &e.kind {
                        EntryKind::Out { line } => line.len(),
                        _ => 0,
                    };
                    seen = e.n;
                    let was_busy = r.busy();
                    if self.step(&r, &mut parsers, e, &past).await {
                        return self.gone(&r, seen);
                    }
                    let (at, bytes) = waiting.unwrap_or((tokio::time::Instant::now() + SAVE_EVERY, 0));
                    waiting = Some((at, bytes + size));
                    // 턴이 끝난 것은 바로 맡긴다: 다시 볼 줄이 적다
                    if bytes + size < SAVE_BYTES && was_busy == r.busy() {
                        continue;
                    }
                }
                () = r.save.notified() => {}
                () = tokio::time::sleep_until(due), if waiting.is_some() => {}
            }
            waiting = None;
            self.save(&r, &parsers, seen);
        }
    }

    /// CLI 의 끝까지 처리했다. 호스트가 잊은 뒤에야 같은 대화의 CLI 를 새로 띄울 수 있다.
    fn gone(&self, r: &Arc<Running>, seen: u64) {
        r.host.finish(&r.session_id, seen);
        self.hosts.release(&r.host);
        self.left(r);
    }

    /// 줄 하나. CLI 가 끝났으면 `true`.
    async fn step(&self, r: &Arc<Running>, p: &mut Parsers, e: Entry, past: &Past) -> bool {
        let line = match e.kind {
            EntryKind::Out { line } => line,
            EntryKind::In { tag } => {
                r.note_sent(&tag);
                return false;
            }
            EntryKind::Exit(end) => {
                r.pos.store(pos_of(e.n, 0), Ordering::Relaxed);
                if end.why == Some(Why::Stop) {
                    r.st.lock().expect("st lock").cut = true;
                }
                self.settle_usage(r.engine, &r.session_id).await;
                if end.why == Some(Why::Move) && !r.st.lock().expect("st lock").moving {
                    // 이어 가려고 끊은 앱 서버가 이어 가기 전에 죽었다
                    self.pick_up(r).await;
                } else {
                    self.on_exit(r, end).await;
                }
                return true;
            }
        };
        r.touch();
        let mut done = Ok(());
        match r.engine {
            Engine::Claude => {
                for (i, x) in p.claude.feed(&line).into_iter().enumerate() {
                    let at = pos_of(e.n, i);
                    r.pos.store(at, Ordering::Relaxed);
                    done = if at <= past.saved || past.is_answered(&x) {
                        self.fold_claude(r, x, &p.claude);
                        Ok(())
                    } else {
                        self.on_claude(r, x, &p.claude).await
                    };
                    if done.is_err() {
                        break;
                    }
                }
            }
            Engine::Agy => {
                for (i, x) in p.acp.feed(&line).into_iter().enumerate() {
                    let at = pos_of(e.n, i);
                    r.pos.store(at, Ordering::Relaxed);
                    // 도구와 턴의 끝은 그 앞의 글을 따로 저장한다: 둘째까지 저장해야 끝난 일이다
                    let two = matches!(x, AcpIn::Tool { .. } | AcpIn::Response { .. })
                        && !r.st.lock().expect("st lock").draft.trim().is_empty();
                    done = if at + i64::from(two) <= past.saved || past.is_answered_acp(&x) {
                        self.fold_acp(r, x);
                        Ok(())
                    } else {
                        self.on_acp(r, x).await
                    };
                    if done.is_err() {
                        break;
                    }
                }
            }
        }
        if let Err(e) = done {
            tracing::warn!(session = %r.session_id, error = %e, "handle chat event failed");
        }
        false
    }

    /// 이미 저장한 일을 상태에만 적는다.
    fn fold_claude(&self, r: &Arc<Running>, x: Parsed, parser: &StreamParser) {
        match x {
            Parsed::TextDelta { text } => r.note_text(&text),
            Parsed::AssistantText { text, parent: None } => self.fold_answer(r, &text),
            Parsed::ToolUse {
                id, name, input, ..
            } => self.fold_tool(r, &id, &name, &input),
            Parsed::ToolResult {
                id,
                name,
                is_error,
                text,
                background,
                ..
            } => {
                if background {
                    r.st.lock().expect("st lock").background = parser.background.len();
                }
                self.fold_tool_result(r, &id, &name, is_error, &text);
            }
            Parsed::TaskDone { id, .. } => {
                r.st.lock().expect("st lock").background = parser.background.len();
                r.note_tool_result(&id);
            }
            Parsed::Result { .. } => r.note_turn_end(),
            Parsed::Init { .. }
            | Parsed::AssistantText { .. }
            | Parsed::Permission { .. }
            | Parsed::OtherControl { .. }
            | Parsed::Context { .. } => {}
        }
    }

    fn fold_acp(&self, r: &Arc<Running>, x: AcpIn) {
        match x {
            AcpIn::Text { text } => r.note_text(&text),
            AcpIn::Tool { id, name, input } => {
                self.fold_written(r);
                self.fold_tool(r, &id, &name, &input);
            }
            AcpIn::ToolDone {
                id,
                name,
                is_error,
                text,
            } => self.fold_tool_result(r, &id, &name, is_error, &text),
            AcpIn::Response { id, .. } => {
                let mut st = r.st.lock().expect("st lock");
                if st.prompt_id.is_some() && st.prompt_id == id.as_u64() {
                    st.prompt_id = None;
                    drop(st);
                    self.fold_written(r);
                    r.note_turn_end();
                }
            }
            AcpIn::Context { used, size } => {
                r.st.lock().expect("st lock").context = Some((used, size));
            }
            AcpIn::Permission { .. } | AcpIn::OtherRequest { .. } => {}
        }
    }

    fn fold_written(&self, r: &Arc<Running>) {
        let text = r.st.lock().expect("st lock").draft.clone();
        if !text.trim().is_empty() {
            self.fold_answer(r, &text);
        }
    }

    fn fold_answer(&self, r: &Arc<Running>, text: &str) {
        r.st.lock().expect("st lock").draft.clear();
        self.guard(&r.session_id, |g| g.on_response(text));
    }

    fn fold_tool(&self, r: &Arc<Running>, id: &str, name: &str, input: &Value) {
        r.note_tool(id, name, input);
        self.guard(&r.session_id, |g| g.on_call(&r.session_id, name, input));
    }

    fn fold_tool_result(&self, r: &Arc<Running>, id: &str, name: &str, is_error: bool, text: &str) {
        r.note_tool_result(id);
        self.guard(&r.session_id, |g| g.on_result(name, is_error, text));
    }

    /// 호스트에서 도는 CLI 에 다시 붙는다. 밀린 줄은 [`Self::go_on`] 이 처리한다: 그 결과를 들을 쪽이 먼저 준비돼야 한다.
    pub(super) async fn adopt(self: &Arc<Self>) -> AppResult<()> {
        let mut all: Vec<(Arc<Conn>, SessionInfo, Option<Info>)> = Vec::new();
        let mut hosts = Vec::new();
        for (conn, list) in self.hosts.discover().await {
            hosts.push(conn.clone());
            for s in list {
                let info = serde_json::from_value(s.info.clone()).ok();
                all.push((conn.clone(), s, info));
            }
        }
        // 한 대화에 둘이면 나중에 띄운 것만 남긴다
        all.sort_by_key(|(_, _, i)| std::cmp::Reverse(i.as_ref().map(|i: &Info| i.launch.clone())));
        let mut unwanted = Vec::new();
        for (conn, s, info) in all {
            let taken = self.get(&s.id).is_some();
            let ok = match info.filter(|_| !taken) {
                Some(info) => self.adopt_one(&conn, &s.id, info).await,
                None => Ok(false),
            };
            match ok {
                Ok(true) => {
                    tracing::info!(session = %s.id, pid = s.pid, "attached to a running CLI")
                }
                r => {
                    tracing::info!(session = %s.id, pid = s.pid, error = ?r.err(), "ending a CLI that cannot go on");
                    unwanted.push(tokio::spawn(discard(conn, s.id)));
                }
            }
        }
        for u in unwanted {
            let _ = u.await;
        }
        for h in &hosts {
            self.hosts.release(h);
        }
        self.clear_mcp_dirs();
        Ok(())
    }

    pub(super) fn is_adopted(&self, session: &str) -> bool {
        let all = self.adopted.lock().expect("adopted lock");
        all.iter().any(|a| a.r.session_id == session)
    }

    async fn adopt_one(
        self: &Arc<Self>,
        conn: &Arc<Conn>,
        session: &str,
        info: Info,
    ) -> AppResult<bool> {
        let s = store::get(self.ctx.app_sqlite()?, session).await?;
        if s.deleted_at.is_some() {
            return Ok(false);
        }
        let mut from = conn.attach(session).await?;
        let Saved {
            run: mut st,
            parsers,
            guard,
        } = serde_json::from_value(from.state.take()).map_err(AppError::internal)?;
        // 인사를 마치지 못한 Antigravity 는 답을 기다리던 쪽이 없어 이어 갈 수 없다
        if !st.ready {
            return Ok(false);
        }
        st.draft_saved = (!st.draft.is_empty()).then(Instant::now);
        self.guard(session, |g| *g = guard);
        let r = Arc::new(Running::new(session, conn.clone(), info, st, &from));
        self.running
            .lock()
            .expect("running lock")
            .insert(session.into(), r.clone());
        self.adopted
            .lock()
            .expect("adopted lock")
            .push(Adopted { r, parsers, from });
        Ok(true)
    }

    /// 다시 붙은 CLI 들의 밀린 줄을 처리하고 이어서 듣는다. 요청을 받기 전에 끝난다.
    pub async fn go_on(self: &Arc<Self>) {
        let all = std::mem::take(&mut *self.adopted.lock().expect("adopted lock"));
        let each = all.into_iter().map(|a| {
            let me = self.clone();
            tokio::spawn(async move {
                let r = a.r.clone();
                if let Err(e) = me.catch_up(a).await {
                    tracing::warn!(session = %r.session_id, error = %e, "missed output not handled");
                }
            })
        });
        for t in each.collect::<Vec<_>>() {
            let _ = t.await;
        }
    }

    async fn catch_up(self: &Arc<Self>, a: Adopted) -> AppResult<()> {
        let Adopted {
            r,
            mut parsers,
            mut from,
        } = a;
        let pool = self.ctx.app_sqlite()?;
        let mut backlog = Vec::new();
        let until = tokio::time::Instant::now() + BACKLOG_WITHIN;
        while backlog.last().map_or(from.acked, |e: &Entry| e.n) < from.head {
            match tokio::time::timeout_at(until, from.entries.recv()).await {
                Ok(Some(e)) => backlog.push(e),
                // 끊겼다. 받은 데까지만 처리하면 `pump` 가 끊긴 것을 알아본다
                _ => break,
            }
        }
        let mut past = Past {
            saved: store::saved_pos(pool, &r.session_id, &r.launch).await?,
            answered: HashSet::new(),
        };
        let mut sent = {
            let st = r.st.lock().expect("st lock");
            st.queue.iter().map(|p| p.seq).fold(st.sent, i64::max)
        };
        for e in &backlog {
            if let EntryKind::In { tag } = &e.kind {
                past.answered
                    .extend(tag["answer"].as_str().map(String::from));
                sent = sent.max(tag["prompt"].as_i64().unwrap_or(0));
            }
        }
        // 저장만 하고 CLI 에 건네지 못한 말
        for (seq, text, meta) in store::said_after(pool, &r.session_id, sent).await? {
            let files = files::in_message(&meta);
            let images = self.images_of(&files);
            match self
                .prompt_for(&r, &r.session_id, seq, &text, &files, images)
                .await
            {
                Ok(p) => r.st.lock().expect("st lock").queue.push_back(p),
                Err(e) => {
                    tracing::warn!(session = %r.session_id, seq, error = %e, "message not delivered");
                }
            }
        }
        let mut seen = from.acked;
        for e in backlog {
            seen = e.n;
            if self.step(&r, &mut parsers, e, &past).await {
                self.gone(&r, seen);
                return Ok(());
            }
        }
        let (next, idle, reconnect) = {
            let mut st = r.st.lock().expect("st lock");
            let next = if st.busy { None } else { st.queue.pop_front() };
            let idle = !st.busy && next.is_none() && st.background == 0;
            (next, idle, idle && st.reconnect)
        };
        // 턴 끝은 저장했지만 문맥을 묻기 전에 앱 서버가 꺼졌을 수 있다
        if idle && !reconnect && r.engine == Engine::Claude {
            self.ask_context(&r);
        }
        if let Some(p) = next {
            store::begin_turn(pool, &r.session_id, p.seq).await?;
            self.dispatch(&r, p);
        } else if reconnect {
            self.reconnect(&r);
        } else if idle && store::is_open(pool, &r.session_id).await? {
            store::end_turn(pool, &r.session_id).await?;
            crate::delegate::on_turn_end(&self.ctx, &r.session_id);
        }
        r.save.notify_one();
        tokio::spawn(self.clone().pump(r, parsers, from.entries, seen));
        Ok(())
    }

    /// 호스트가 죽어 CLI 를 더 움직일 수 없다. 남은 CLI 를 치우고, 앱이 꺼졌다 켜진 때처럼 이어 간다.
    async fn on_host_lost(self: &Arc<Self>, r: &Arc<Running>) {
        self.detach_if_same(r);
        r.st.lock().expect("st lock").waiters.clear();
        if self.hosts.lost(&r.host).await {
            tracing::warn!(session = %r.session_id, "cli host is gone");
            self.settle_usage(r.engine, &r.session_id).await;
            let (cut, moving) = {
                let st = r.st.lock().expect("st lock");
                (st.cut || st.tripped, st.moving)
            };
            // 끊던 것은 이미 하려던 대로 끝난 것이다
            if cut && !moving {
                self.on_exit(r, Exit::default()).await;
            } else if !cut {
                self.pick_up(r).await;
            }
        }
        self.emit(ChatEvent::Closed {
            session_id: r.session_id.clone(),
        });
        self.left(r);
    }

    /// 답이 끝나지 않은 채 CLI 를 잃은 대화를 이어 간다.
    pub(super) async fn pick_up(&self, r: &Arc<Running>) {
        self.detach_if_same(r);
        if let Err(e) = self.try_pick_up(&r.session_id).await {
            tracing::warn!(session = %r.session_id, error = %e, "lost conversation not resumed");
        }
    }

    async fn try_pick_up(&self, id: &str) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let s = store::get(pool, id).await?;
        if s.kind != "app" {
            for h in self.lost.read().expect("lost lock").iter() {
                h(s.clone());
            }
            return Ok(());
        }
        let Some((_, resumes)) = store::cut_off(pool)
            .await?
            .into_iter()
            .find(|(x, _)| x == id)
        else {
            return Ok(());
        };
        if self.settle_one(id, resumes).await? {
            let (me, id) = (engine(&self.ctx), id.to_owned());
            tokio::spawn(async move {
                if let Err(e) = me.resume_turn(&id).await {
                    tracing::warn!(session = %id, error = %e, "resume interrupted answer failed");
                }
            });
        }
        Ok(())
    }

    /// 주인 없는 MCP 설정 폴더를 지운다 (호스트가 갑자기 죽으면 남는다).
    fn clear_mcp_dirs(&self) {
        let used: HashSet<String> = self
            .running
            .lock()
            .expect("running lock")
            .values()
            .map(|r| r.launch.clone())
            .collect();
        let dirs = std::fs::read_dir(self.mcp_dir()).into_iter().flatten();
        for d in dirs.flatten() {
            if !used.contains(d.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_dir_all(d.path());
            }
        }
    }
}

impl Past {
    fn is_answered(&self, x: &Parsed) -> bool {
        match x {
            Parsed::Permission { request_id, .. } | Parsed::OtherControl { request_id, .. } => {
                self.answered.contains(request_id)
            }
            _ => false,
        }
    }

    fn is_answered_acp(&self, x: &AcpIn) -> bool {
        match x {
            AcpIn::Permission { id, .. } | AcpIn::OtherRequest { id, .. } => {
                self.answered.contains(&acp::id_text(id))
            }
            _ => false,
        }
    }
}

/// 이어 갈 수 없는 CLI 를 끝내고, 끝난 것까지 본다: 뒤이어 띄우는 CLI 와 겹치지 않는다.
async fn discard(conn: Arc<Conn>, id: String) {
    let Ok(mut from) = conn.attach(&id).await else {
        return;
    };
    conn.kill(&id, DROP_GRACE, Why::Stop);
    let ended = async {
        while let Some(e) = from.entries.recv().await {
            if matches!(e.kind, EntryKind::Exit(_)) {
                return Some(e.n);
            }
        }
        None
    };
    if let Ok(Some(n)) = tokio::time::timeout(DROP_GRACE * 4, ended).await {
        conn.finish(&id, n);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// 자리는 줄 순서, 그 안의 일 순서를 따르고, 일 하나가 두 번 저장해도 다음 일과 겹치지 않는다.
        #[test]
        fn places_follow_the_order_of_the_output(a in (1u64..1 << 40, 0usize..4096), b in (1u64..1 << 40, 0usize..4096)) {
            let (x, y) = (pos_of(a.0, a.1), pos_of(b.0, b.1));
            prop_assert_eq!(a.cmp(&b), x.cmp(&y));
            if a < b {
                prop_assert!(x + 1 < y);
            }
        }
    }

    /// 맡긴 상태는 그대로 돌아온다. 뒷판이 더한 칸이나 옛 판에 없는 칸이 있어도 읽는다.
    #[test]
    fn saved_state_round_trips_and_tolerates_other_versions() {
        let mut st = RunState {
            ready: true,
            busy: true,
            sent: 7,
            turn_text: "쓰던 글".into(),
            next_id: 4,
            prompt_id: Some(4),
            ..Default::default()
        };
        st.queue.push_back(Prompt {
            seq: 9,
            text: "다음 말".into(),
            images: vec![Image {
                mime: "image/png".into(),
                data: "AA==".into(),
            }],
        });
        let pa = PendingApproval {
            request_id: "r1".into(),
            tool: "t".into(),
            input: json!({"a": 1}),
            description: None,
            card: None,
        };
        let pending = Pending::Acp {
            id: json!(3),
            options: json!([]),
        };
        st.approvals.insert("r1".into(), (pending, pa));
        let mut parsers = Parsers::default();
        parsers.claude.background.insert("bg".into(), None);
        let wire =
            json!({"run": st, "parsers": parsers, "guard": LoopGuard::default(), "later": 1});
        let back: Saved = serde_json::from_value(wire.clone()).unwrap();
        let again =
            json!({"run": back.run, "parsers": back.parsers, "guard": back.guard, "later": 1});
        assert_eq!(again, wire);

        let old: Saved = serde_json::from_value(json!({"run": {"busy": true}})).unwrap();
        assert!(old.run.busy && !old.run.ready);
    }
}
