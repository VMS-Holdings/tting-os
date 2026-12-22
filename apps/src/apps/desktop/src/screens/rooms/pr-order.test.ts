import { describe, expect, it } from 'vitest'
import type { PrState, Run } from '../../api-types'
import { prLabel, prPending, runPrs, sortRuns } from './prs'

const at = (minAgo: number) => new Date(Date.UTC(2026, 11, 22, 12, 0) - minAgo * 60000).toISOString()
const run = (id: string, minAgo: number, states: (PrState | null)[], extra: Partial<Run> = {}): Run =>
  ({
    id,
    state: 'done',
    updated_at: at(minAgo),
    pr_url: states.length ? `https://github.com/o/r/pull/${states.length}` : null,
    prs: states.map((state, i) => ({ url: `https://github.com/o/r/pull/${i + 1}`, state })),
    ...extra,
  }) as Run

describe('Run 목록 순서와 PR', () => {
  const merged = run('merged', 1, ['merged'])
  const none = run('none', 2, [])
  const unknown = run('unknown', 3, [null])
  const closed = run('closed', 4, ['closed'])
  const draft = run('draft', 50, ['merged', 'draft'])
  const open = run('open', 90, ['open'])
  const all = [merged, open, none, closed, draft, unknown]

  it('「완료」 묶음에서는 머지되지 않은 PR 이 있는 Run 이 먼저이고, 그 안에서는 마지막으로 바뀐 순이다', () => {
    expect(sortRuns(all, 'done').map((r) => r.id)).toEqual(['draft', 'open', 'merged', 'none', 'unknown', 'closed'])
  })

  it('다른 묶음은 마지막으로 바뀐 순 그대로다', () => {
    for (const g of ['live', 'check', 'stopped'] as const) expect(sortRuns(all, g).map((r) => r.id)).toEqual(['merged', 'none', 'unknown', 'closed', 'draft', 'open'])
  })

  it('PR 이 여럿이면 하나라도 머지되지 않았을 때 남은 것이다. 닫힌 PR 과 상태를 읽지 못한 PR 은 남은 것이 아니다', () => {
    expect(prPending(draft)).toBe(true)
    expect(prPending(run('x', 0, ['merged', 'merged']))).toBe(false)
    expect(prPending(closed)).toBe(false)
    expect(prPending(unknown)).toBe(false)
  })

  it('`prs` 를 모르는 서버의 Run 은 마지막 PR 하나를 보인다', () => {
    const old = run('old', 0, [], { pr_url: 'https://github.com/o/r/pull/49', prs: undefined })
    expect(runPrs(old)).toEqual([{ url: 'https://github.com/o/r/pull/49', state: null }])
    expect(prLabel(old.pr_url!)).toBe('PR #49')
    expect(prLabel('https://example.com/x')).toBe('PR')
  })
})
