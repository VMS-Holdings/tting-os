// runs.* · preview.* 고정 자료
import { emitLocal } from '../api'
import type { PreviewComment, Run } from '../api-types'
import { MESSAGES, push, simulateReply } from './chat-data'
import { day, findTask, iso, newId, RUNS, SESSIONS } from './data'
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
    body: '전환율 숫자를 더 크게, 증감은 작게 해 주세요.',
    sent_at: iso(90),
    addressed: true,
    created_at: iso(95),
  },
  {
    id: 'pc2',
    n: 2,
    run_id: 'R4003',
    anchor: null,
    quote: '지난주 대비',
    body: '"전주 대비" 로 바꿔 주세요. 다른 화면과 용어를 맞춰야 해요.',
    sent_at: null,
    created_at: iso(30),
  },
]

// 디자인 시안 (스크립트 없음, data-anchor · data-addressed). 색은 시안 문서 자체의 값이다.
const PREVIEW_HTML = `<!doctype html><html lang="ko"><head><meta charset="utf-8"><style>
body{font-family:-apple-system,"Apple SD Gothic Neo",sans-serif;margin:0;padding:24px;background:#f6f7f9;color:#1d2330;word-break:keep-all}/* tokens-ok: 시안 문서 자체 색 */
h1{font-size:18px;margin:0 0 4px} .sub{color:#5b6372;font-size:13px;margin-bottom:20px}/* tokens-ok: 시안 문서 자체 색 */
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:12px} .card{background:#fff;border:1px solid #e3e6eb;border-radius:12px;padding:16px}/* tokens-ok: 시안 문서 자체 색 */
.label{font-size:12px;color:#5b6372} .big{font-size:32px;font-weight:700;margin:6px 0} .delta{font-size:12px;color:#137a3f}/* tokens-ok: 시안 문서 자체 색 */
.bar{height:120px;display:flex;align-items:flex-end;gap:6px;margin-top:12px} .bar i{flex:1;background:#c9d4ff;border-radius:4px 4px 0 0}/* tokens-ok: 시안 문서 자체 색 */
table{width:100%;border-collapse:collapse;font-size:13px;margin-top:8px} td,th{padding:8px;border-bottom:1px solid #eef0f3;text-align:left}/* tokens-ok: 시안 문서 자체 색 */
[data-addressed]{outline:2px dashed #2f9e62;outline-offset:3px}/* tokens-ok: 시안 문서 자체 색 */
</style></head><body>
<header data-anchor="header"><h1>캠페인 성과</h1><div class="sub">2026년 12월 · 전체 광고주 · <span>지난주 대비</span> 비교</div></header>
<section class="grid" data-anchor="kpi-row">
 <div class="card" data-anchor="cvr-card" data-addressed="c1"><div class="label">전환율</div><div class="big">3.42%</div><div class="delta">▲ 0.31%p 지난주 대비</div></div>
 <div class="card" data-anchor="cpa-card"><div class="label">전환당 비용</div><div class="big">₩12,480</div><div class="delta">▼ ₩820</div></div>
 <div class="card" data-anchor="spend-card"><div class="label">광고비</div><div class="big">₩48.1M</div><div class="delta">▲ 4.2%</div></div>
</section>
<section class="card" style="margin-top:12px" data-anchor="trend-chart"><div class="label">일별 전환 추이</div>
 <div class="bar"><i style="height:40%"></i><i style="height:55%"></i><i style="height:48%"></i><i style="height:70%"></i><i style="height:62%"></i><i style="height:84%"></i><i style="height:76%"></i></div></section>
<section class="card" style="margin-top:12px" data-anchor="top-campaigns"><div class="label">상위 캠페인</div>
 <table><tr><th>캠페인</th><th>전환</th><th>전환율</th></tr><tr><td>겨울 세일 리타겟팅</td><td>1,204</td><td>4.8%</td></tr><tr><td>신규 가입 유도</td><td>882</td><td>3.1%</td></tr><tr><td>앱 설치 캠페인</td><td>640</td><td>2.2%</td></tr></table></section>
</body></html>`

export default {
  'runs.list': ({ task, state, limit = 100 }) => {
    let items = RUNS
    if (task) items = items.filter((r) => `#${r.task_id}` === task || r.task_id === task)
    if (state) items = items.filter((r) => r.state === state)
    return { items: [...items].sort((a, b) => a.started_at.localeCompare(b.started_at)).slice(0, limit) }
  },
  'runs.get': ({ run }) => {
    const r = get(run)
    return { ...r, messages: r.session_id ? (MESSAGES[r.session_id] ?? []) : [] }
  },
  'runs.start': ({ task, note, role, model }) => {
    const tid = task.replace(/^#/, '')
    const t = findTask(tid)
    if (!t) throw new FixtureError('not_found', `할 일 ${task}`)
    if (!note.trim()) throw new FixtureError('invalid', '명세(note)가 비었어요')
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
    simulateReply(sid, '명세를 확인했어요. 계획을 세우고 바로 시작합니다.')
    emitLocal({ kind: 'changed', data: { scope: 'runs' } })
    return r
  },
  'runs.reply': ({ run, text }) => {
    const r = get(run)
    if (!r.session_id) throw new FixtureError('conflict', '세션이 없는 Run')
    push(r.session_id, 'user', text)
    if (r.state === 'waiting' || r.state === 'done') setState(r, 'working')
    simulateReply(r.session_id, '반영할게요. 수정이 끝나면 결과를 다시 올리겠습니다.')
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
    if (!unsent.length) throw new FixtureError('invalid', '보낼 코멘트가 없어요')
    for (const c of unsent) c.sent_at = new Date().toISOString()
    if (r.session_id) {
      push(r.session_id, 'user', unsent.map((c) => `c${c.n} ${c.anchor ? `[${c.anchor}]` : `"${c.quote}"`}: ${c.body}`).join('\n'))
      setState(r, 'working')
      simulateReply(r.session_id, `코멘트 ${unsent.length}건을 받았어요. 반영 후 시안을 다시 올릴게요.`)
    }
    return { ok: true }
  },
  'preview.html': ({ run }) => {
    const r = get(run)
    if (!r.preview) throw new FixtureError('not_found', '시안이 없는 Run')
    return { html: PREVIEW_HTML }
  },
} satisfies Handlers
