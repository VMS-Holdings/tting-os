// watch.* · schedules.* 고정 자료
import { emitLocal } from '../api'
import type { Recur, Schedule, WatchWithTask } from '../api-types'
import { findTask, iso, newId } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 30)

const watch = (
  id: string,
  taskId: string,
  state: string,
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
  watch('W5001', 'T1020', 'wait', [{ url: 'https://mail.google.com/mail/u/0/#inbox/18c2f0a1', kind: 'gmail' }], { last_changed: iso(60 * 50) }),
  watch('W5002', 'T1021', 'wait', [{ url: 'https://github.com/acme/web/pull/1882', kind: 'github' }], { schedule: 'every 30m', last_changed: iso(120) }),
  watch('W5003', 'T1003', 'wait', [{ url: 'https://acme.slack.com/archives/C01/p1700000', kind: 'slack' }], {
    last_error: 'Slack API 429 — 잠시 뒤 다시 확인합니다',
  }),
  watch('W5004', 'T1014', 'pause', [{ url: 'https://linear.app/acme/issue/SEC-88', kind: 'linear' }], { auto: false, last_checked: iso(60 * 30) }),
  watch('W5005', 'T1011', 'done', [{ url: 'https://linear.app/acme/issue/ADS-398', kind: 'linear' }], { last_checked: iso(60 * 3), last_changed: iso(60 * 3) }),
  watch('W5006', 'T1013', 'done', [{ url: 'https://mail.google.com/mail/u/0/#inbox/18c1aa02', kind: 'gmail' }], { last_checked: iso(60 * 26) }),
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

const schedule = (s: Omit<Schedule, 'recur' | 'next_at'> & { recur?: Recur }): Schedule => {
  const recur: Recur = s.recur ?? { kind: 'weekly', weekdays: s.weekdays, at_minute: s.at_minute }
  return { ...s, recur, next_at: nextAt(recur, s.enabled) }
}

const SCHEDULES: Schedule[] = [
  schedule({ id: 'SC601', title: '아침 정산 점검', note: '어제 정산 배치 결과를 확인하고 이상치가 있으면 #ads-report 에 요약한다.', weekdays: [1, 2, 3, 4, 5], at_minute: 8 * 60 + 40, enabled: true, role: 'pm', model: 'claude-sonnet-5-5', last_fired: iso(60 * 4).slice(0, 10) }),
  schedule({ id: 'SC602', title: '주간 광고 성과 초안', note: '지난주 캠페인 성과를 집계해 주간 메일 초안을 만든다.', weekdays: [1], at_minute: 9 * 60 + 30, enabled: true, role: 'pm', model: 'claude-opus-5-5', last_fired: iso(60 * 24 * 4).slice(0, 10) }),
  schedule({ id: 'SC603', title: '의존성 보안 점검', note: 'acme/web, acme/ads-billing 의존성 취약점을 점검하고 PR 을 만든다.', weekdays: [3], at_minute: 14 * 60, enabled: false, role: 'developer', model: 'agy:gemini-4-neon-high', last_fired: null }),
  schedule({ id: 'SC604', title: '열린 PR 리뷰 요청 정리', note: '리뷰를 기다리는 PR 을 모아 리뷰어별로 정리하고 늦은 것은 알린다.', weekdays: [], at_minute: 0, recur: { kind: 'every', minutes: 120 }, enabled: true, role: 'reviewer', model: null, last_fired: iso(90).slice(0, 10) }),
  schedule({ id: 'SC605', title: '월초 비용 정산', note: '지난달 광고 비용을 계정별로 모아 정산 시트를 채운다.', weekdays: [], at_minute: 0, recur: { kind: 'cron', expr: '0 10 1 * *' }, enabled: true, role: null, model: 'claude-opus-5-5', last_fired: null }),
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
    if (!task) throw new FixtureError('not_found', `할 일 ${ref}`)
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
    return { ok: true }
  },
  'schedules.list': () => ({ items: SCHEDULES }),
  'schedules.save': (a) => {
    if (!a.title.trim()) throw new FixtureError('invalid', '제목이 필요해요')
    const prev = a.id ? SCHEDULES.find((s) => s.id === a.id) : undefined
    const recur: Recur = a.recur ?? { kind: 'weekly', weekdays: a.weekdays, at_minute: a.at_minute }
    if (recur.kind === 'weekly' && !recur.weekdays.length) throw new FixtureError('invalid', '요일을 하나 이상 골라요')
    if (recur.kind === 'every' && (recur.minutes < 5 || recur.minutes > 10080)) throw new FixtureError('invalid', '반복 간격은 5분 ~ 10080분')
    if (recur.kind === 'cron' && recur.expr.trim().split(/\s+/).length !== 5) throw new FixtureError('invalid', 'cron 은 다섯 칸')
    const next = schedule({
      id: a.id ?? newId('SC'),
      title: a.title,
      note: a.note,
      weekdays: recur.kind === 'weekly' ? recur.weekdays : [],
      at_minute: recur.kind === 'weekly' ? recur.at_minute : 0,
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
