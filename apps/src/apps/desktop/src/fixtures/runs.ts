// runs.* 고정 자료 (preview.* 는 previews.ts)
import { emitLocal } from '../api'
import type { LiveGroup, LiveItem, LiveKind, LiveTask, Run, TurnItem, TurnKind } from '../api-types'
import './asks'
import { ANSWERING, APPROVALS, MESSAGES, push, simulateReply, UNSEEN } from './chat-data'
import { HISTORY, JOBS, SEEN_JOBS } from './jobs'
import { madeBy } from './topics'
import { connections, toConfirm } from './accounts'
import { CONFLICTS, requestsIn } from './app'
import { day, EMPTY, findTask, iso, newId, PR_STATES, RUNS, SESSIONS, stopRun, taskOf, TASKS, workspaceOf } from './data'
import { sendFiles } from './files'
import { waitingMails } from './mail'
import { waitingMessages } from './messenger'
import { NO_TOKENS } from './tokens'
import { FixtureError, type Handlers } from './types'

const get = (id: string): Run => {
  const r = RUNS.find((x) => x.id === id)
  if (!r) throw new FixtureError('not_found', `Run ${id}`)
  return r
}

const DELETED = new Map<string, Run>()

/** 세션에서 마지막으로 잰 문맥의 크기와 한도. 한도를 모르면 없다 */
const sizeOf = (session: string | null): Run['context'] => {
  const c = SESSIONS.find((s) => s.id === session)?.context
  return c?.max ? { tokens: c.tokens, max: c.max } : null
}

function announce(r: Run, state: Run['state'] | 'deleted' | 'restored') {
  emitLocal({ kind: 'run', data: { run: r.id, task: `#${r.task_id}`, state: state as Run['state'] } })
  emitLocal({ kind: 'changed', data: { scope: 'runs' } })
}

function setState(r: Run, state: Run['state']) {
  r.state = state
  r.updated_at = new Date().toISOString()
  if (state === 'done' || state === 'stopped' || state === 'failed') r.finished_at = r.updated_at
  announce(r, state)
}



/** 합치기 전의 한 줄 (서버 live.rs 의 `Live`) */
type LiveRow = Omit<LiveTask, 'review' | 'working'>

const LIVE_STATES: Run['state'][] = ['queued', 'planning', 'working', 'waiting']
const URGENCY: LiveKind[] = ['working', 'answered', 'interrupted', 'result', 'question', 'approval']

/** 서버 live.rs 의 `Kind::of_run` */
function kindOf(r: Run, asking: boolean): LiveKind | null {
  if (asking) return 'approval'
  if (r.pending_result || (r.state === 'waiting' && r.waiting_for === 'draft')) return 'result'
  return r.state === 'waiting' ? 'question' : LIVE_STATES.includes(r.state) ? 'working' : null
}

/** 살아 있는 Run 과 기다리는 승인 전부 (서버 live.rs 의 rows) */
function liveRows(workspace: string | undefined): LiveRow[] {
  const out: LiveRow[] = []
  for (const r of RUNS) {
    const kind = kindOf(r, false)
    if (!kind) continue
    out.push({ ref: `#${r.task_id}`, title: findTask(r.task_id)?.title ?? null, project: r.project, kind, at: r.updated_at, since: r.started_at, model: r.model, run: r.id, session: r.session_id, approval: null })
  }
  for (const [sid, asks] of APPROVALS) {
    const s = SESSIONS.find((x) => x.id === sid)
    const a = asks[0]
    if (!s || !a) continue
    const title = s.task_id ? (findTask(s.task_id)?.title ?? s.title) : s.title
    out.push({ ref: s.task_ref ?? null, title, project: null, kind: 'approval', at: s.last_at, since: null, model: s.model, run: null, session: sid, approval: { session: sid, ...a, description: a.description ?? null } })
  }
  return out.filter((l) => !workspace || workspaceOf(l.ref?.slice(1)) === workspace)
}

/** 지금 답하고 있는 방의 대화 (서버 live.rs 의 chatting) */
const chatting = (workspace: string | undefined): LiveRow[] =>
  [...ANSWERING].flatMap((sid) => {
    const s = SESSIONS.find((x) => x.id === sid)
    if (!s || s.kind === 'run' || APPROVALS.get(sid)?.length || (workspace && workspaceOf(s.task_id) !== workspace)) return []
    return [{ ref: s.task_ref ?? null, title: (s.task_id && findTask(s.task_id)?.title) || s.title, project: null, kind: 'working' as const, at: s.last_at, since: s.last_at, model: s.model, run: null, session: sid, approval: null }]
  })

/** 안 읽은 답이 있는 대화 (서버 live.rs 의 answered). 답하고 있거나 승인을 기다리는 방은 뺀다 */
const answered = (workspace: string | undefined): LiveRow[] =>
  [...UNSEEN].flatMap((sid) => {
    const s = SESSIONS.find((x) => x.id === sid)
    const task = s?.task_id ? findTask(s.task_id) : undefined
    if (s?.kind !== 'app' || ANSWERING.has(sid) || APPROVALS.get(sid)?.length || (workspace && workspaceOf(s.task_id) !== workspace)) return []
    return [{ ref: task?.ref ?? null, title: task?.title ?? s.title, project: null, kind: 'answered' as const, at: s.last_at, since: null, model: s.model, run: null, session: sid, approval: null }]
  })

/** 답이 끊긴 대화 (서버 live.rs 의 interrupted) */
const interrupted = (workspace: string | undefined): LiveRow[] =>
  SESSIONS.filter((s) => s.interrupted_at && !ANSWERING.has(s.id) && (!workspace || workspaceOf(s.task_id) === workspace)).map((s) => ({
    ref: s.task_ref ?? null,
    title: (s.task_id && findTask(s.task_id)?.title) || s.title,
    project: null,
    kind: 'interrupted' as const,
    at: s.interrupted_at!,
    since: null,
    model: s.model,
    run: null,
    session: s.id,
    approval: null,
  }))

/** 서버 `runs.live` 와 같은 규칙: 할 일마다 가장 급한 것 하나, 최근 순 */
function live(workspace: string | undefined): LiveTask[] {
  const by = new Map<string, LiveRow>()
  const rows = [...liveRows(workspace), ...chatting(workspace), ...answered(workspace), ...interrupted(workspace)]
  const review = new Set(rows.filter((l) => l.kind === 'approval' || l.kind === 'result').map((l) => l.ref))
  const working = new Set(rows.filter((l) => l.kind === 'working').map((l) => l.ref ?? l.session ?? ''))
  for (const l of rows) {
    const key = l.ref ?? l.session ?? ''
    const cur = by.get(key)
    if (!cur) by.set(key, { ...l })
    else if (URGENCY.indexOf(l.kind) > URGENCY.indexOf(cur.kind)) by.set(key, { ...l, at: l.at > cur.at ? l.at : cur.at })
    else if (l.at > cur.at) cur.at = l.at
  }
  return [...by.values()].map((l) => ({ ...l, review: !!l.ref && review.has(l.ref), working: working.has(l.ref ?? l.session ?? '') })).sort((a, b) => b.at.localeCompare(a.at))
}

const roomOf = (l: LiveRow): LiveItem['route'] =>
  l.ref ? { screen: 'rooms', task: l.ref, ...(l.run ? { run: l.run } : {}) } : { screen: 'chats', session: l.session ?? undefined }

const GROUPS: LiveGroup[] = ['mine', 'broken', 'done', 'working', 'seen']
const groupOf = (k: LiveKind): LiveGroup => (k === 'working' ? 'working' : k === 'interrupted' ? 'broken' : k === 'answered' ? 'done' : 'mine')

const nowOf = (l: LiveRow): string | null => {
  if (l.approval) return l.approval.description ?? l.approval.tool
  const r = l.run ? RUNS.find((x) => x.id === l.run) : undefined
  if (l.kind === 'question') return r?.questions[0]?.question ?? null
  if (l.kind === 'result') return r?.summary ?? null
  return l.kind === 'working' && l.session ? ((MESSAGES[l.session] ?? []).filter((m) => m.role === 'tool').at(-1)?.text ?? null) : null
}

const lineOf = (kind: LiveItem['kind'], l: LiveRow, more: Partial<LiveItem> = {}): LiveItem => ({
  kind,
  state: l.kind,
  group: groupOf(l.kind),
  title: l.title,
  model: l.model,
  at: l.kind === 'working' && kind === 'run' ? (l.since ?? l.at) : l.at,
  run: l.run,
  session: l.session,
  job: null,
  parent: SESSIONS.find((s) => s.id === l.session)?.parent_session_id ?? null,
  now: nowOf(l),
  output: madeBy(l.session),
  finished_at: null,
  route: roomOf(l),
  ...more,
})

/** 끝난 일: 안 읽은 답 · 끝난 예약 실행 · 끝난 Run (서버 live.rs 의 ended) */
function endedWork(workspace: string | undefined, since: string): LiveItem[] {
  const out = answered(workspace).map((l) => lineOf('chat', l, { state: 'finished', finished_at: l.at }))
  for (const j of HISTORY.filter((r) => r.finished_at && r.finished_at.slice(0, 10) >= since)) {
    const failed = j.state !== 'done'
    const base = { ref: null, title: JOBS.find((x) => x.id === j.job_id)?.title ?? null, project: null, kind: 'answered' as const, at: j.finished_at!, since: null, model: null, run: null, session: null, approval: null }
    const group = SEEN_JOBS.has(j.id) || j.finished_at! < iso(60 * 24) ? 'seen' : failed ? 'broken' : 'done'
    out.push(lineOf('job', base, { state: failed ? 'failed' : 'finished', group, job: j.id, now: j.error, finished_at: j.finished_at, route: { screen: 'trigger', tab: 'scheduler' } }))
  }
  for (const r of RUNS.filter((x) => ['done', 'failed', 'stopped'].includes(x.state) && !x.pending_result && (x.finished_at ?? '').slice(0, 10) >= since)) {
    const failed = r.state === 'failed' || (r.state === 'stopped' && !!r.last_error)
    const l = { ref: `#${r.task_id}`, title: findTask(r.task_id)?.title ?? null, project: r.project, kind: 'answered' as const, at: r.finished_at!, since: null, model: r.model, run: r.id, session: r.session_id, approval: null }
    const seen = !!r.seen_at && r.seen_at >= r.finished_at!
    out.push(lineOf('run', l, { state: failed ? 'failed' : 'finished', group: seen ? 'seen' : failed ? 'broken' : 'done', now: failed ? r.last_error : null, finished_at: r.finished_at }))
  }
  return out
}

function asked(workspace: string | undefined): LiveItem[] {
  const base = { state: 'asked' as const, group: 'mine' as const, model: null, run: null, session: null, job: null, parent: null, now: null, output: null, finished_at: null }
  const out: LiveItem[] = myTurn(workspace)
    .filter((i) => !['approval', 'question', 'result'].includes(i.kind))
    .map((i) => ({ ...base, kind: i.kind, title: i.title, at: i.at, route: i.route, turn: i }))
  const conflicts = Math.min(CONFLICTS.length, 2)
  if (conflicts) out.push({ ...base, kind: 'knowledge', title: null, at: null, route: { screen: 'today' }, knowledge: { conflicts } })
  return out
}

/** 서버 `app.live`: 급한 순. Run · 승인 · 대화마다 한 줄 + 앱 전체의 수집 · 예약 실행. `since` 를 주면 끝난 일도 */
function liveWork(workspace: string | undefined, since: string | undefined): LiveItem[] {
  const items = [...liveRows(workspace).map((l) => lineOf('run', l)), ...chatting(workspace).map((l) => lineOf('chat', l)), ...interrupted(workspace).map((l) => lineOf('chat', l))]
  if (!EMPTY) {
    const wide = (title: string, model: string | null, at: string) => ({ ref: null, title, project: null, kind: 'working' as const, at, since: null, model, run: null, session: null, approval: null })
    items.push(lineOf('collect', wide('Notion', null, iso(3)), { route: { screen: 'graph' } }))
    items.push(lineOf('job', wide('Morning summary', 'claude-haiku-5-5', iso(1)), { route: { screen: 'trigger', tab: 'scheduler' } }))
  }
  if (since) items.push(...endedWork(workspace, since))
  items.push(...asked(workspace))
  const turn = (i: LiveItem) => (i.group === 'mine' ? (TURN_ORDER.indexOf((i.turn?.kind ?? i.state) as TurnKind) + 1 || TURN_ORDER.length + 1) : 0)
  return items.sort((a, b) => GROUPS.indexOf(a.group) - GROUPS.indexOf(b.group) || turn(a) - turn(b) || (b.at ?? '').localeCompare(a.at ?? ''))
}

const TURN_ORDER: TurnKind[] = ['approval', 'question', 'result', 'finish', 'mail', 'message', 'reauth', 'request', 'intake']

/** 서버 `app.my_turn`: heading 과 같은 줄(liveRows)의 기다리는 것 + 끝낼지 묻는 할 일 · 메일 초안 · 보낼 카카오톡 글 · 다시 로그인 · 받은 요청 */
function myTurn(workspace: string | undefined): TurnItem[] {
  const room = (ref: string) => ({ screen: 'rooms' as const, task: ref })
  const items: TurnItem[] = liveRows(workspace)
    .filter((l) => l.kind !== 'working')
    .map((l) => ({
      kind: l.kind as TurnKind,
      subject: l.kind === 'approval' ? `approval:${l.session}:${l.approval?.request_id}` : `run:${l.run}:${l.kind === 'result' ? 'result' : 'waiting'}`,
      title: l.title,
      task: l.ref,
      detail: l.approval ? (l.approval.description ?? l.approval.tool) : null,
      at: l.at,
      route: roomOf(l),
    }))
  const mine = TASKS.filter((t) => !workspace || t.workspace === workspace)
  for (const t of mine.filter((x) => x.status === 'in_review' && x.meta.finish_ask))
    items.push({ kind: 'finish', subject: `task:${t.id}:finish`, title: t.title, task: t.ref, detail: null, at: t.updated_at, route: room(t.ref) })
  for (const m of waitingMails())
    items.push({
      kind: 'mail',
      subject: `mail:${m.id}`,
      title: m.subject || null,
      task: m.task_id ? `#${m.task_id}` : null,
      detail: m.to.map((a) => a.name ?? a.email).join(', ') || null,
      author: m.author,
      ...(m.uncertain ? { uncertain: true } : {}),
      at: m.created_at,
      route: { screen: 'mail' },
    })
  items.push(...waitingMessages())
  for (const c of connections().filter((x) => x.status === 'needs_reauth' || x.status === 'expired'))
    items.push({ kind: 'reauth', subject: `account:${c.key}:reauth`, title: c.name, task: null, detail: c.provider, at: null, route: { screen: 'settings', tab: 'connections' } })
  for (const t of requestsIn(workspace))
    items.push({ kind: 'request', subject: `request:${t.id}`, title: t.title, task: t.ref, detail: t.source, at: t.created_at, route: room(t.ref) })
  for (const r of toConfirm())
    items.push({ kind: 'intake', subject: `intake:${r.id}`, title: r.title, task: null, detail: r.source, from: r.from ?? undefined, at: r.at, route: { screen: 'settings', tab: 'connections' } })
  return items.sort((a, b) => TURN_ORDER.indexOf(a.kind) - TURN_ORDER.indexOf(b.kind) || (b.at ?? '').localeCompare(a.at ?? ''))
}

export default {
  'runs.live': ({ workspace }) => ({ items: live(workspace) }),
  'app.live': ({ workspace, since }) => ({ items: liveWork(workspace, since), next: EMPTY ? null : { kind: 'schedule', title: 'Weekly billing summary', at: iso(-60 * 20) } }),
  'app.my_turn': ({ workspace }) => ({ items: myTurn(workspace) }),
  'runs.list': ({ task, state, limit = 100 }) => {
    let items = RUNS
    if (task) items = items.filter((r) => `#${r.task_id}` === task || r.task_id === task)
    if (state) items = items.filter((r) => r.state === state)
    return {
      items: [...items]
        .sort((a, b) => a.started_at.localeCompare(b.started_at))
        .slice(0, limit)
        .map((r) => ({ ...r, task_status: findTask(r.task_id)?.status ?? null, live: kindOf(r, !!APPROVALS.get(r.session_id ?? '')?.length), context: sizeOf(r.session_id) })),
    }
  },
  'runs.read_prs': ({ task }) => {
    let changed = 0
    for (const r of RUNS.filter((r) => `#${r.task_id}` === task || r.task_id === task))
      for (const p of r.prs ?? []) {
        const state = PR_STATES[p.url]
        if (!state || p.state === state) continue
        p.state = state
        changed += 1
      }
    if (changed) emitLocal({ kind: 'changed', data: { scope: 'runs' } })
    return { changed }
  },
  'runs.start': ({ task, note, role, model }) => {
    const tid = task.replace(/^#/, '')
    const t = findTask(tid)
    if (!t) throw new FixtureError('not_found', `task ${task}`)
    if (!note.trim()) throw new FixtureError('invalid', 'Spec (note) is empty')
    const sid = newId('S')
    const m = model ?? 'claude-opus-5-5'
    SESSIONS.push({
      id: sid,
      kind: 'run',
      task_id: tid,
      task_ref: `#${tid}`,
      ...taskOf(tid),
      date: day(0),
      title: note.slice(0, 30),
      model: m,
      engine: m.startsWith('agy:') ? 'agy' : 'claude',
      started_at: new Date().toISOString(),
      last_at: new Date().toISOString(),
      turns: 0,
      cost_usd: 0,
      done_at: null,
      ...NO_TOKENS,
    })
    const r: Run = {
      ...RUNS[0]!,
      id: newId('R'),
      task_id: tid,
      task_ref: `#${tid}`,
      task_title: t.title,
      session_id: sid,
      state: 'queued',
      note,
      model: m,
      role: (role as Run['role']) ?? 'developer',
      plan: null,
      branch: null,
      summary: null,
      questions: [],
      pending_result: false,
      last_error: null,
      started_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
      finished_at: null,
      seen_at: null,
    }
    RUNS.push(r)
    push(sid, 'user', note)
    setTimeout(() => setState(r, 'working'), 800)
    simulateReply(sid, 'Got the spec. I\'ll put together a plan and start right away.')
    emitLocal({ kind: 'changed', data: { scope: 'runs' } })
    return r
  },
  'runs.reply': ({ run, text, files }) => {
    const r = get(run)
    if (!r.session_id) throw new FixtureError('conflict', 'Run has no session')
    const sent = sendFiles(r.session_id, files)
    push(r.session_id, 'user', text, sent.length ? { files: sent } : {})
    r.pending_result = false
    if (r.state === 'waiting' || r.state === 'done') setState(r, 'working')
    simulateReply(r.session_id, 'On it. I\'ll post the result again once the changes are done.')
    return { ok: true }
  },
  'runs.set_note': ({ run, note }) => {
    if (!note.trim()) throw new FixtureError('invalid', 'the goal is empty')
    const r = get(run)
    r.note = note.trim()
    r.updated_at = new Date().toISOString()
    emitLocal({ kind: 'changed', data: { scope: 'runs' } })
    return r
  },
  'runs.set_model': ({ run, model }) => {
    const r = get(run)
    r.model = model
    r.updated_at = new Date().toISOString()
    emitLocal({ kind: 'changed', data: { scope: 'runs' } })
    return r
  },
  'runs.stop': ({ run }) => (setState(get(run), 'stopped'), { ok: true }),
  'runs.restart': ({ run }) => {
    const r = get(run)
    r.last_error = null
    setState(r, 'working')
    return { ok: true }
  },
  'runs.restart_session': ({ run }) => {
    const r = get(run)
    r.last_error = null
    r.branch = `${r.branch ?? 'run/retry'}-2`
    setState(r, 'planning')
    return { ok: true }
  },
  'runs.accept': ({ run }) => {
    const r = get(run)
    r.pending_result = false
    setState(r, 'done')
    return { ok: true }
  },
  'runs.discard': ({ run }) => {
    const r = get(run)
    r.pending_result = false
    setState(r, 'stopped')
    return { ok: true }
  },
  'runs.delete': ({ run }) => {
    const r = get(run)
    stopRun(r)
    DELETED.set(run, r)
    RUNS.splice(RUNS.indexOf(r), 1)
    announce(r, 'deleted')
    return { ok: true }
  },
  'runs.undelete': ({ run }) => {
    const r = DELETED.get(run)
    if (!r) throw new FixtureError('not_found', `Run ${run}`)
    DELETED.delete(run)
    RUNS.push(r)
    announce(r, 'restored')
    return r
  },
  'runs.seen': ({ run }) => {
    get(run).seen_at = new Date().toISOString()
    return { ok: true }
  },
} satisfies Handlers
