// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import type { LiveItem } from '../../api-types'
import { dayOf } from '../../i18n'
import { dayBefore, headRows, keyed, seenByDay } from './work-list'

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
  it('내 차례가 많아도 heading 에는 도는 일 둘이 함께 보이고, 도는 일이 적으면 내 차례가 채운다', () => {
    const mine = Array.from({ length: 9 }, (_, i) => item({ group: 'mine', run: `M${i}` }))
    const work = ['W0', 'W1', 'W2'].map((run) => item({ group: 'working', run }))
    const shown = (items: LiveItem[]) => headRows(items, 5).map((i) => i.run)
    expect(shown([...mine, ...work])).toEqual(['M0', 'M1', 'M2', 'W0', 'W1'])
    expect(shown([...mine, work[0]!])).toEqual(['M0', 'M1', 'M2', 'M3', 'W0'])
    expect(shown([mine[0]!, ...work])).toEqual(['M0', 'W0', 'W1', 'W2'])
    expect(shown(mine)).toHaveLength(5)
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
