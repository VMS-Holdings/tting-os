// runs.* · preview.* 고정 자료
import { emitLocal } from '../api'
import type { LiveKind, LiveTask, PreviewComment, Run } from '../api-types'
import { APPROVALS, push, simulateReply } from './chat-data'
import { day, findTask, iso, newId, RUNS, SESSIONS, workspaceOf } from './data'
import { FixtureError, type Handlers } from './types'

const get = (id: string): Run => {
  const r = RUNS.find((x) => x.id === id)
  if (!r) throw new FixtureError('not_found', `Run ${id}`)
  return r
}

function setState(r: Run, state: Run['state']) {
  r.state = state
  r.updated_at = new Date().toISOString()
  if (state === 'done' || state === 'stopped' || state === 'failed') r.finished_at = r.updated_at
  emitLocal({ kind: 'run', data: { run: r.id, task: `#${r.task_id}`, state } })
  emitLocal({ kind: 'changed', data: { scope: 'runs' } })
}

const COMMENTS: PreviewComment[] = [
  {
    id: 'pc1',
    n: 1,
    run_id: 'R4003',
    anchor: 'cvr-card',
    quote: null,
    body: 'Make the conversion rate number bigger and the delta smaller.',
    sent_at: iso(90),
    addressed: true,
    created_at: iso(95),
  },
  {
    id: 'pc2',
    n: 2,
    run_id: 'R4003',
    anchor: null,
    quote: 'vs. last week',
    body: 'Change this to "WoW" so it matches the wording on the other screens.',
    sent_at: null,
    created_at: iso(30),
  },
]

// 디자인 시안 (스크립트 없음, data-anchor · data-addressed). 색은 시안 문서 자체의 값이다.
const PREVIEW_HTML = `<!doctype html><html lang="en"><head><meta charset="utf-8"><style>
body{font-family:-apple-system,"Apple SD Gothic Neo",sans-serif;margin:0;padding:24px;background:#f6f7f9;color:#1d2330;word-break:keep-all}/* tokens-ok: 시안 문서 자체 색 */
h1{font-size:18px;margin:0 0 4px} .sub{color:#5b6372;font-size:13px;margin-bottom:20px}/* tokens-ok: 시안 문서 자체 색 */
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:12px} .card{background:#fff;border:1px solid #e3e6eb;border-radius:12px;padding:16px}/* tokens-ok: 시안 문서 자체 색 */
.label{font-size:12px;color:#5b6372} .big{font-size:32px;font-weight:700;margin:6px 0} .delta{font-size:12px;color:#137a3f}/* tokens-ok: 시안 문서 자체 색 */
.bar{height:120px;display:flex;align-items:flex-end;gap:6px;margin-top:12px} .bar i{flex:1;background:#c9d4ff;border-radius:4px 4px 0 0}/* tokens-ok: 시안 문서 자체 색 */
table{width:100%;border-collapse:collapse;font-size:13px;margin-top:8px} td,th{padding:8px;border-bottom:1px solid #eef0f3;text-align:left}/* tokens-ok: 시안 문서 자체 색 */
[data-addressed]{outline:2px dashed #2f9e62;outline-offset:3px}/* tokens-ok: 시안 문서 자체 색 */
</style></head><body>
<header data-anchor="header"><h1>Campaign performance</h1><div class="sub">December 2026 · All advertisers · compared <span>vs. last week</span></div></header>
<section class="grid" data-anchor="kpi-row">
 <div class="card" data-anchor="cvr-card" data-addressed="c1"><div class="label">Conversion rate</div><div class="big">3.42%</div><div class="delta">▲ 0.31pp vs. last week</div></div>
 <div class="card" data-anchor="cpa-card"><div class="label">Cost per conversion</div><div class="big">$12.48</div><div class="delta">▼ $0.82</div></div>
 <div class="card" data-anchor="spend-card"><div class="label">Ad spend</div><div class="big">$48.1K</div><div class="delta">▲ 4.2%</div></div>
</section>
<section class="card" style="margin-top:12px" data-anchor="trend-chart"><div class="label">Daily conversions</div>
 <div class="bar"><i style="height:40%"></i><i style="height:55%"></i><i style="height:48%"></i><i style="height:70%"></i><i style="height:62%"></i><i style="height:84%"></i><i style="height:76%"></i></div></section>
<section class="card" style="margin-top:12px" data-anchor="top-campaigns"><div class="label">Top campaigns</div>
 <table><tr><th>Campaign</th><th>Conversions</th><th>CVR</th></tr><tr><td>Winter sale retargeting</td><td>1,204</td><td>4.8%</td></tr><tr><td>New sign-up push</td><td>882</td><td>3.1%</td></tr><tr><td>App install campaign</td><td>640</td><td>2.2%</td></tr></table></section>
</body></html>`

const LIVE_STATES: Run['state'][] = ['queued', 'planning', 'working', 'waiting']
const URGENCY: LiveKind[] = ['working', 'result', 'question', 'approval']

/** 서버 `runs.live` 와 같은 규칙: 할 일마다 가장 급한 것 하나, 최근 순 */
function live(workspace: string | undefined): LiveTask[] {
  const by = new Map<string, LiveTask>()
  const put = (l: LiveTask) => {
    if (workspace && workspaceOf(l.ref?.slice(1)) !== workspace) return
    const cur = by.get(l.ref ?? l.session ?? '')
    if (!cur) by.set(l.ref ?? l.session ?? '', l)
    else if (URGENCY.indexOf(l.kind) > URGENCY.indexOf(cur.kind)) by.set(l.ref ?? l.session ?? '', { ...l, at: l.at > cur.at ? l.at : cur.at })
    else if (l.at > cur.at) cur.at = l.at
  }
  for (const r of RUNS) {
    if (!r.pending_result && !LIVE_STATES.includes(r.state)) continue
    const kind: LiveKind = r.pending_result ? 'result' : r.state === 'waiting' ? 'question' : 'working'
    put({ ref: `#${r.task_id}`, title: findTask(r.task_id)?.title ?? null, project: r.project, kind, at: r.updated_at, run: r.id, session: r.session_id, approval: null })
  }
  for (const [sid, asks] of APPROVALS) {
    const s = SESSIONS.find((x) => x.id === sid)
    const a = asks[0]
    if (!s || !a) continue
    const title = s.task_id ? (findTask(s.task_id)?.title ?? s.title) : s.title
    put({ ref: s.task_ref ?? null, title, project: null, kind: 'approval', at: new Date().toISOString(), run: null, session: sid, approval: { session: sid, ...a, description: a.description ?? null } })
  }
  return [...by.values()].sort((a, b) => b.at.localeCompare(a.at))
}

export default {
  'runs.live': ({ workspace }) => ({ items: live(workspace) }),
  'runs.list': ({ task, state, limit = 100 }) => {
    let items = RUNS
    if (task) items = items.filter((r) => `#${r.task_id}` === task || r.task_id === task)
    if (state) items = items.filter((r) => r.state === state)
    return { items: [...items].sort((a, b) => a.started_at.localeCompare(b.started_at)).slice(0, limit) }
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
      date: day(0),
      title: note.slice(0, 30),
      model: m,
      engine: m.startsWith('agy:') ? 'agy' : 'claude',
      started_at: new Date().toISOString(),
      last_at: new Date().toISOString(),
      turns: 0,
      cost_usd: 0,
      done_at: null,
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
  'runs.reply': ({ run, text }) => {
    const r = get(run)
    if (!r.session_id) throw new FixtureError('conflict', 'Run has no session')
    push(r.session_id, 'user', text)
    if (r.state === 'waiting' || r.state === 'done') setState(r, 'working')
    simulateReply(r.session_id, 'On it. I\'ll post the result again once the changes are done.')
    return { ok: true }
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
  'runs.seen': ({ run }) => {
    get(run).seen_at = new Date().toISOString()
    return { ok: true }
  },
  'preview.comments': ({ run }) => ({ items: COMMENTS.filter((c) => c.run_id === run) }),
  'preview.add': ({ run, anchor, quote, body }) => {
    const r = get(run)
    const n = Math.max(0, ...COMMENTS.filter((c) => RUNS.find((x) => x.id === c.run_id)?.task_id === r.task_id).map((c) => c.n)) + 1
    const c: PreviewComment = { id: newId('PC'), n, run_id: run, anchor: anchor ?? null, quote: quote ?? null, body, sent_at: null, created_at: new Date().toISOString() }
    COMMENTS.push(c)
    return c
  },
  'preview.send': ({ run }) => {
    const r = get(run)
    const unsent = COMMENTS.filter((c) => c.run_id === run && !c.sent_at)
    if (!unsent.length) throw new FixtureError('invalid', 'No comments to send')
    for (const c of unsent) c.sent_at = new Date().toISOString()
    if (r.session_id) {
      push(r.session_id, 'user', unsent.map((c) => `c${c.n} ${c.anchor ? `[${c.anchor}]` : `"${c.quote}"`}: ${c.body}`).join('\n'))
      setState(r, 'working')
      simulateReply(r.session_id, `Got ${unsent.length} comment(s). I'll apply them and post the mockup again.`)
    }
    return { ok: true }
  },
  'preview.html': ({ run }) => {
    const r = get(run)
    if (!r.preview) throw new FixtureError('not_found', 'Run has no mockup')
    return { html: PREVIEW_HTML }
  },
} satisfies Handlers
