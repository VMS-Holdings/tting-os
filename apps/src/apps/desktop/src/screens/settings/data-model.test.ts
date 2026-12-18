import { describe, expect, it } from 'vitest'
import type { DataTally } from '../../api-types'
import { nothingToDo, totals } from './data-model'

const tally = (o: Partial<DataTally>): DataTally => ({ counts: {}, invalid: 0, problems: [], warned: 0, warnings: [], dry_run: true, ...o })
const counts = (created: number, updated: number, unchanged: number, conflicts = 0, failed = 0) => ({ created, updated, unchanged, conflicts, failed })

describe('가져오기 합계', () => {
  it('종류를 더하고, 읽지 못한 줄은 실패에 넣는다', () => {
    expect(totals(tally({ counts: { task: counts(2, 1, 0), chat: counts(0, 0, 3, 1, 1) }, invalid: 2 }))).toEqual({ created: 2, updated: 1, unchanged: 3, conflicts: 1, failed: 3 })
  })
  it('새로 넣거나 고칠 것이 없으면 가져오기를 막는다', () => {
    expect(nothingToDo(tally({ counts: { task: counts(0, 0, 5) } }))).toBe(true)
    expect(nothingToDo(tally({ counts: { task: counts(0, 1, 5) } }))).toBe(false)
    expect(nothingToDo(tally({}))).toBe(true)
  })
})
