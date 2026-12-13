// 예약 프롬프트 작업(jobs.*) · 여러 할 일에 Run 시작(runs.start_many) 고정 자료
import { emitLocal } from '../api'
import type { BatchJob, BatchJobRun, Recur } from '../api-types'
import { iso, newId, RUNS, TASKS } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 30)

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

const BRIEF = `## 오늘 먼저 볼 것

1. **#T1003 광고 정산 리포트** — 어제 Run 이 PR 을 열었고 리뷰 요청이 2건 남았어요.
2. **#T1011 결제 웹훅 재시도** — Watch 가 Linear 상태 변경을 잡았어요. Review 로 옮길지 봐 주세요.
3. **이서연님 질문** — #ads-report 스레드에서 정산 기준일을 물었어요 (답 없음, 14시간).

> 어제 끝난 할 일 4개 · 열린 Run 2개 · 새 지식 후보 3개`

const HISTORY: BatchJobRun[] = [
  { id: 'JR701', job_id: 'J701', state: 'done', origin: 'schedule', output: BRIEF, error: null, cost_usd: 0.042, started_at: iso(60 * 7), finished_at: iso(60 * 7 - 1) },
  { id: 'JR702', job_id: 'J701', state: 'skipped', origin: 'schedule', output: null, error: '맥이 잠자고 있어 제때 돌지 못했어요', cost_usd: null, started_at: iso(60 * 31), finished_at: iso(60 * 31) },
  { id: 'JR703', job_id: 'J702', state: 'failed', origin: 'schedule', output: null, error: 'claude CLI 가 15분 안에 끝나지 않았어요 (timeout)', cost_usd: 0.31, started_at: iso(60 * 50), finished_at: iso(60 * 50 - 15) },
]

const job = (j: Omit<BatchJob, 'next_at' | 'last' | 'created_at'>): BatchJob => ({
  ...j,
  next_at: nextAt(j.recur, j.enabled),
  last: HISTORY.find((r) => r.job_id === j.id) ?? null,
  created_at: iso(60 * 24 * 9),
})

const JOBS: BatchJob[] = [
  job({
    id: 'J701',
    title: '아침 브리핑',
    prompt: '어제 끝난 할 일과 열린 Run, 답하지 않은 질문을 훑고 오늘 먼저 볼 것 세 가지를 적어 줘.',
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
    title: '주간 지식 정리',
    prompt: '이번 주 새로 쌓인 지식과 충돌을 주제별로 묶고, 확인이 필요한 것을 표로 정리해 줘.',
    recur: { kind: 'cron', expr: '0 18 * * 5' },
    model: 'claude-opus-5-5',
    effort: 'high',
    tools: 'read',
    notify: true,
    enabled: true,
  }),
  job({
    id: 'J703',
    title: '광고 카피 아이디어',
    prompt: '이번 분기 캠페인 키워드로 짧은 광고 카피 10개를 써 줘.',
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
  if (!j) throw new FixtureError('not_found', `예약 작업 ${id}`)
  return j
}

const refresh = (j: BatchJob) => {
  j.next_at = nextAt(j.recur, j.enabled)
  j.last = HISTORY.find((r) => r.job_id === j.id) ?? null
}

export default {
  'jobs.list': () => ({ items: JOBS }),
  'jobs.save': (a) => {
    if (!a.title.trim()) throw new FixtureError('invalid', '제목이 필요해요')
    if (!a.prompt.trim()) throw new FixtureError('invalid', '지침이 필요해요')
    if (a.recur.kind === 'cron' && a.recur.expr.trim().split(/\s+/).length !== 5) throw new FixtureError('invalid', 'cron 은 다섯 칸')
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
    changed('jobs')
    return j
  },
  'jobs.delete': ({ id }) => {
    const i = JOBS.findIndex((x) => x.id === id)
    if (i >= 0) JOBS.splice(i, 1)
    changed('jobs')
    return { ok: true }
  },
  'jobs.run_now': ({ id }) => {
    const j = find(id)
    if (HISTORY.some((r) => r.job_id === id && r.state === 'running')) throw new FixtureError('conflict', '이미 도는 중이에요')
    const run: BatchJobRun = { id: newId('JR'), job_id: id, state: 'running', origin: 'manual', output: null, error: null, cost_usd: null, started_at: new Date().toISOString(), finished_at: null }
    HISTORY.unshift(run)
    refresh(j)
    changed('jobs')
    setTimeout(() => {
      run.state = 'done'
      run.output = `**${j.title}** 결과 (고정 자료)\n\n- 지침을 받아 한 번 돌렸어요.\n- 도구: ${j.tools === 'read' ? '읽기' : '없음'}`
      run.cost_usd = 0.018
      run.finished_at = new Date().toISOString()
      refresh(j)
      changed('jobs')
      if (j.notify) emitLocal({ kind: 'notice', data: { key: 'server.notice.job_done', vars: { title: j.title }, level: 'ok' } })
    }, 1800)
    return run
  },
  'jobs.history': ({ id, limit = 20 }) => ({ items: HISTORY.filter((r) => r.job_id === id).slice(0, limit) }),
  'runs.start_many': ({ status = 'open', topic, q, refs, note, limit = 20 }) => {
    if (!note.trim()) throw new FixtureError('invalid', '지시(note)가 비었어요')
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
      if (t.status === 'done') skipped.push({ ref: t.ref, reason: '닫힌 할 일' })
      else if (RUNS.some((r) => r.task_id === t.id && LIVE.includes(r.state))) skipped.push({ ref: t.ref, reason: '이미 도는 Run 이 있어요' })
      else started.push({ ref: t.ref, run: newId('R') })
    }
    changed('runs')
    return { started, skipped }
  },
} satisfies Handlers
