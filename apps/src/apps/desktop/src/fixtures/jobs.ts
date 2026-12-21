// 예약 프롬프트 작업(jobs.*) · 여러 할 일에 Run 시작(runs.start_many) 고정 자료
import { emitLocal } from '../api'
import type { BatchJob, BatchJobRun, Recur } from '../api-types'
import { iso, newId, RUNS, TASKS } from './data'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'


const LIVE = ['queued', 'planning', 'working', 'waiting']
const START_LIMIT_MAX = 50

function nextAt(r: Recur, enabled: boolean): string | null {
  if (!enabled) return null
  const now = Date.now()
  if (r.kind === 'every') return new Date(now + r.minutes * 60000).toISOString()
  if (r.kind === 'cron') return new Date(now + 26 * 3600000).toISOString()
  for (let i = 0; i < 8; i++) {
    const d = new Date(now + i * 86400000)
    const at = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 0, r.at_minute))
    if (r.weekdays.includes(at.getUTCDay()) && at.getTime() > now) return at.toISOString()
  }
  return null
}

const BRIEF = `## Look at these first today

1. **#T1003 Ad billing report** — Yesterday's Run opened a PR and 2 review requests are still open.
2. **#T1011 Payment webhook retries** — Watch caught a Linear status change. Decide whether to move it to Review.
3. **Question from Sarah Brooks** — she asked about the billing cutoff date in the #ads-report thread (no reply for 14 hours).

> 4 tasks finished yesterday · 2 open Runs · 3 new knowledge candidates`

export const SEEN_JOBS = new Set<string>()

export const HISTORY: BatchJobRun[] = [
  { id: 'JR701', job_id: 'J701', state: 'done', origin: 'schedule', output: BRIEF, error: null, cost_usd: 0.042, started_at: iso(60 * 7), finished_at: iso(60 * 7 - 1) },
  { id: 'JR702', job_id: 'J701', state: 'skipped', origin: 'schedule', output: null, error: 'The Mac was asleep, so it didn\'t run on time', cost_usd: null, started_at: iso(60 * 31), finished_at: iso(60 * 31) },
  { id: 'JR703', job_id: 'J702', state: 'failed', origin: 'schedule', output: null, error: 'claude CLI didn\'t finish within 15 minutes (timeout)', cost_usd: 0.31, started_at: iso(60 * 50), finished_at: iso(60 * 50 - 15) },
]

const job = (j: Omit<BatchJob, 'next_at' | 'last' | 'created_at'>): BatchJob => ({
  ...j,
  next_at: nextAt(j.recur, j.enabled),
  last: HISTORY.find((r) => r.job_id === j.id) ?? null,
  created_at: iso(60 * 24 * 9),
})

export const JOBS: BatchJob[] = [
  job({
    id: 'J701',
    title: 'Morning briefing',
    prompt: 'Go over yesterday\'s finished tasks, open Runs, and unanswered questions, and list the three things I should look at first today.',
    // 서울 평일 08:30 = UTC 일~목 23:30
    recur: { kind: 'weekly', weekdays: [0, 1, 2, 3, 4], at_minute: 23 * 60 + 30 },
    model: null,
    effort: null,
    tools: 'read',
    notify: true,
    enabled: true,
  }),
  job({
    id: 'J702',
    title: 'Weekly knowledge roundup',
    prompt: 'Group this week\'s new knowledge and conflicts by topic, and put anything that needs confirming in a table.',
    recur: { kind: 'cron', expr: '0 18 * * 5' },
    model: 'claude-opus-5-5',
    effort: 'high',
    tools: 'read',
    notify: true,
    enabled: true,
  }),
  job({
    id: 'J703',
    title: 'Ad copy ideas',
    prompt: 'Write 10 short ad copy lines using this quarter\'s campaign keywords.',
    recur: { kind: 'every', minutes: 240 },
    model: 'claude-haiku-5-5',
    effort: null,
    tools: 'none',
    notify: false,
    enabled: false,
  }),
]

const find = (id: string) => {
  const j = JOBS.find((x) => x.id === id)
  if (!j) throw new FixtureError('not_found', `scheduled job ${id}`)
  return j
}

const refresh = (j: BatchJob) => {
  j.next_at = nextAt(j.recur, j.enabled)
  j.last = HISTORY.find((r) => r.job_id === j.id) ?? null
}

export default {
  'jobs.list': () => ({ items: JOBS }),
  'jobs.save': (a) => {
    if (!a.title.trim()) throw new FixtureError('invalid', 'Title is required')
    if (!a.prompt.trim()) throw new FixtureError('invalid', 'Instructions are required')
    if (a.recur.kind === 'cron' && a.recur.expr.trim().split(/\s+/).length !== 5) throw new FixtureError('invalid', 'cron needs five fields')
    const prev = a.id ? find(a.id) : undefined
    const fields = {
      title: a.title.trim(),
      prompt: a.prompt.trim(),
      recur: a.recur,
      model: a.model || null,
      effort: a.effort || null,
      tools: a.tools,
      notify: a.notify,
      enabled: a.enabled,
    }
    const j = prev ? Object.assign(prev, fields) : job({ id: newId('J'), ...fields })
    if (!prev) JOBS.push(j)
    refresh(j)
    changed('jobs', 30)
    return j
  },
  'jobs.delete': ({ id }) => {
    const i = JOBS.findIndex((x) => x.id === id)
    if (i >= 0) JOBS.splice(i, 1)
    changed('jobs', 30)
    return { ok: true }
  },
  'jobs.run_now': ({ id }) => {
    const j = find(id)
    if (HISTORY.some((r) => r.job_id === id && r.state === 'running')) throw new FixtureError('conflict', 'Already running')
    const run: BatchJobRun = { id: newId('JR'), job_id: id, state: 'running', origin: 'manual', output: null, error: null, cost_usd: null, started_at: new Date().toISOString(), finished_at: null }
    HISTORY.unshift(run)
    refresh(j)
    changed('jobs', 30)
    setTimeout(() => {
      run.state = 'done'
      run.output = `**${j.title}** result (fixture)\n\n- Ran once with the given instructions.\n- Tools: ${j.tools === 'read' ? 'read' : 'none'}`
      run.cost_usd = 0.018
      run.finished_at = new Date().toISOString()
      refresh(j)
      changed('jobs', 30)
      if (j.notify) emitLocal({ kind: 'notice', data: { key: 'server.notice.job_done', vars: { title: j.title }, level: 'ok' } })
    }, 1800)
    return run
  },
  'jobs.seen': ({ id }) => {
    SEEN_JOBS.add(id)
    changed('jobs')
    return { ok: true }
  },
  'jobs.history': ({ id, limit = 20 }) => ({ items: HISTORY.filter((r) => r.job_id === id).slice(0, limit) }),
  'runs.start_many': ({ status = 'open', topic, q, refs, note, limit = 20 }) => {
    if (!note.trim()) throw new FixtureError('invalid', 'Instruction (note) is empty')
    const cap = Math.min(Math.max(limit, 1), START_LIMIT_MAX)
    let tasks = TASKS.filter((t) => t.kind === 'task')
    if (refs?.length) tasks = tasks.filter((t) => refs.includes(t.ref) || refs.includes(t.id))
    else {
      tasks = tasks.filter((t) => (status === 'open' ? t.status !== 'done' : status === 'all' || t.status === status))
      if (topic) tasks = tasks.filter((t) => t.meta.topic === topic || t.tags.includes(topic))
      if (q) tasks = tasks.filter((t) => (t.title ?? '').includes(q) || (t.body ?? '').includes(q))
    }
    const started: { ref: string; run: string }[] = []
    const skipped: { ref: string; reason: string }[] = []
    for (const t of tasks.slice(0, cap)) {
      if (t.status === 'done') skipped.push({ ref: t.ref, reason: 'Task is closed' })
      else if (RUNS.some((r) => r.task_id === t.id && LIVE.includes(r.state))) skipped.push({ ref: t.ref, reason: 'A Run is already in progress' })
      else started.push({ ref: t.ref, run: newId('R') })
    }
    changed('runs', 30)
    return { started, skipped }
  },
} satisfies Handlers
