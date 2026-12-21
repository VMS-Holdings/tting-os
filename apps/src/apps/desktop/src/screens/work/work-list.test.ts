// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import type { LiveItem } from '../../api-types'
import { dayOf } from '../../i18n'
import { dayBefore, keyed, seenByDay } from './work-list'

const item = (more: Partial<LiveItem>) => ({ kind: 'chat', title: 't', run: null, session: null, job: null, at: '2026-12-21T03:00:00Z', finished_at: null, ...more }) as LiveItem

describe('작업 현황 목록', () => {
  it('승인해서 도는 중으로 옮겨 가도 같은 대화면 열쇠가 같다', () => {
    const [asking] = keyed([item({ kind: 'run', state: 'approval', session: 'S1' })])
    const [working] = keyed([item({ state: 'working', session: 'S1' })])
    expect(asking!.key).toBe(working!.key)
  })
  it('같은 Run 이 두 줄이면 열쇠를 가른다', () => {
    expect(keyed([item({ run: 'R1' }), item({ run: 'R1' }), item({ title: 'Notion' })]).map((r) => r.key)).toEqual(['R1', 'R1:2', 'chat:Notion'])
  })
  it('본 것은 끝난 날마다, 새 날부터', () => {
    const [a, b, c] = ['2026-12-20T12:00:00', '2026-12-21T09:00:00', '2026-12-21T11:00:00'].map((d) => new Date(d).toISOString())
    const days = seenByDay(keyed([item({ run: '1', finished_at: a }), item({ run: '2', finished_at: b }), item({ run: '3', finished_at: c })]))
    expect(days.map((d) => [d.day, d.rows.length])).toEqual([
      [dayOf(b!), 2],
      [dayOf(a!), 1],
    ])
  })
  it('하루 전 날짜는 달과 해를 넘는다', () => {
    expect(dayBefore('2026-12-21')).toBe('2026-12-20')
    expect(dayBefore('2027-01-01')).toBe('2026-12-31')
  })
})
