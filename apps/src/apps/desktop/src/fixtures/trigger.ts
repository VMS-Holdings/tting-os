// watch.* · schedules.* 고정 자료
import { emitLocal } from '../api'
import type { Recur, Schedule, WatchWithTask } from '../api-types'
import { findTask, iso, newId } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 30)

const watch = (
  id: string,
  taskId: string,
  state: WatchWithTask['state'],
  refs: { url: string; kind: string }[],
  o: Partial<WatchWithTask> = {},
): WatchWithTask => ({
  id,
  task_id: taskId,
  schedule: 'hourly',
  state,
  auto: true,
  next_due: state === 'wait' ? new Date(Date.now() + 40 * 60000).toISOString() : null,
  last_checked: iso(20),
  last_changed: iso(60 * 26),
  last_error: null,
  created_at: iso(60 * 24 * 5),
  task: findTask(taskId) ?? null,
  refs,
  ...o,
})

const WATCHES: WatchWithTask[] = [
  watch('W5001', 'T1020', 'wait', [{ url: 'https://acme.slack.com/archives/C04PARTNER/p1733812000', kind: 'slack' }], { last_changed: iso(60 * 50) }),
  watch('W5002', 'T1021', 'wait', [{ url: 'https://github.com/acme/web/pull/1882', kind: 'github' }], { schedule: 'every 30m', last_changed: iso(120) }),
  watch('W5003', 'T1003', 'wait', [{ url: 'https://acme.slack.com/archives/C01/p1700000', kind: 'slack' }], {
    last_error: 'Slack API 429 — will check again shortly',
  }),
  watch('W5004', 'T1014', 'pause', [{ url: 'https://linear.app/acme/issue/SEC-88', kind: 'linear' }], { auto: false, last_checked: iso(60 * 30) }),
  watch('W5005', 'T1011', 'done', [{ url: 'https://linear.app/acme/issue/ADS-398', kind: 'linear' }], { last_checked: iso(60 * 3), last_changed: iso(60 * 3) }),
  watch('W5006', 'T1013', 'done', [{ url: 'https://github.com/acme/ads-billing/issues/214', kind: 'github' }], { last_checked: iso(60 * 26) }),
]

/** 고정 자료용 다음 회차 (weekly 는 UTC 요일 · 분, every 는 지금부터, cron 은 내일 아침으로 흉내) */
function nextAt(r: Recur, enabled = true): string | null {
  if (!enabled) return null
  const now = new Date()
  if (r.kind === 'every') return new Date(now.getTime() + r.minutes * 60000).toISOString()
  if (r.kind === 'cron') {
    const d = new Date(now.getTime() + 86400000)
    d.setHours(9, 0, 0, 0)
    return d.toISOString()
  }
  for (let i = 0; i < 8; i++) {
    const d = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + i, 0, r.at_minute))
    if (r.weekdays.includes(d.getUTCDay()) && d > now) return d.toISOString()
  }
  return null
}

const schedule = (s: Omit<Schedule, 'next_at'>): Schedule => ({ ...s, next_at: nextAt(s.recur, s.enabled) })

const SCHEDULES: Schedule[] = [
  schedule({ id: 'SC601', title: 'Morning billing check', note: 'Check the results of yesterday\'s billing batch and post a summary to #ads-report if anything looks off.', recur: { kind: 'weekly', weekdays: [1, 2, 3, 4, 5], at_minute: 8 * 60 + 40 }, enabled: true, role: 'pm', model: 'claude-sonnet-5-5', last_fired: iso(60 * 4).slice(0, 10) }),
  schedule({ id: 'SC602', title: 'Weekly ad performance draft', note: 'Aggregate last week\'s campaign performance and draft the weekly email.', recur: { kind: 'weekly', weekdays: [1], at_minute: 9 * 60 + 30 }, enabled: true, role: 'pm', model: 'claude-opus-5-5', last_fired: iso(60 * 24 * 4).slice(0, 10) }),
  schedule({ id: 'SC603', title: 'Dependency security audit', note: 'Audit acme/web and acme/ads-billing dependencies for vulnerabilities and open a PR.', recur: { kind: 'weekly', weekdays: [3], at_minute: 14 * 60 }, enabled: false, role: 'developer', model: 'agy:gemini-4-neon-high', last_fired: null }),
  schedule({ id: 'SC604', title: 'Open PR review roundup', note: 'Collect PRs waiting on review, group them by reviewer, and ping on overdue ones.', recur: { kind: 'every', minutes: 120 }, enabled: true, role: 'reviewer', model: null, last_fired: iso(90).slice(0, 10) }),
  schedule({ id: 'SC605', title: 'Start-of-month cost reconciliation', note: 'Gather last month\'s ad spend by account and fill in the billing sheet.', recur: { kind: 'cron', expr: '0 10 1 * *' }, enabled: true, role: null, model: 'claude-opus-5-5', last_fired: null }),
]

export default {
  'watch.list': ({ state }) => ({ items: WATCHES.filter((w) => !state || w.state === state) }),
  'watch.set': ({ ref, state }) => {
    const id = ref.replace(/^#/, '')
    const i = WATCHES.findIndex((w) => w.id === id || w.task_id === id)
    if (i < 0) throw new FixtureError('not_found', `watch ${ref}`)
    if (state === 'delete') WATCHES.splice(i, 1)
    else WATCHES[i]!.state = state
    changed('watch')
    return { ok: true }
  },
  'watch.add': ({ ref, url }) => {
    const id = ref.replace(/^#/, '')
    const task = findTask(id)
    if (!task) throw new FixtureError('not_found', `task ${ref}`)
    const kind = /github/.test(url) ? 'github' : /linear/.test(url) ? 'linear' : /slack/.test(url) ? 'slack' : 'web'
    const ex = WATCHES.find((w) => w.task_id === id)
    if (ex) ex.refs.push({ url, kind })
    else WATCHES.unshift(watch(newId('W'), id, 'wait', [{ url, kind }], { last_checked: null, last_changed: null }))
    changed('watch')
    return { ok: true }
  },
  'watch.check_now': ({ id }) => {
    const w = WATCHES.find((x) => x.id === id)
    if (!w) throw new FixtureError('not_found', `watch ${id}`)
    w.last_checked = new Date().toISOString()
    w.last_error = null
    changed('watch')
    return { watch: id, changed: 0, comments: 0, skipped: [], errors: [], model_calls: 0 }
  },
  'schedules.list': () => ({ items: SCHEDULES }),
  'schedules.save': (a) => {
    if (!a.title.trim()) throw new FixtureError('invalid', 'Title is required')
    const prev = a.id ? SCHEDULES.find((s) => s.id === a.id) : undefined
    const recur = a.recur
    if (recur.kind === 'weekly' && !recur.weekdays.length) throw new FixtureError('invalid', 'Pick at least one weekday')
    if (recur.kind === 'every' && (recur.minutes < 5 || recur.minutes > 10080)) throw new FixtureError('invalid', 'Interval must be 5–10080 minutes')
    if (recur.kind === 'cron' && recur.expr.trim().split(/\s+/).length !== 5) throw new FixtureError('invalid', 'cron needs five fields')
    const next = schedule({
      id: a.id ?? newId('SC'),
      title: a.title,
      note: a.note,
      recur,
      enabled: a.enabled,
      role: a.role ?? null,
      model: a.model ?? null,
      last_fired: prev?.last_fired ?? null,
    })
    if (prev) Object.assign(prev, next)
    else SCHEDULES.push(next)
    changed('schedules')
    return next
  },
  'schedules.delete': ({ id }) => {
    const i = SCHEDULES.findIndex((s) => s.id === id)
    if (i >= 0) SCHEDULES.splice(i, 1)
    changed('schedules')
    return { ok: true }
  },
} satisfies Handlers
