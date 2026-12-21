import { describe, expect, it } from 'vitest'
import type { Message } from '../../api-types'
import { blocksOf, cardSlots, firstLine, lastReport } from './blocks'

let seq = 0
const line = (role: string, name?: string, isError = false): Message => ({
  session_id: 'S',
  seq: ++seq,
  role,
  text: '',
  meta: name ? { tool: { id: `t${seq}`, name, isError } } : {},
  at: `2026-12-21T09:0${seq}:00Z`,
})
const lines = (...of: (() => Message)[]) => ((seq = 0), of.map((f) => f()))
const me = () => line('user')
const ai = () => line('assistant')
const tool = (name: string, isError = false) => () => line('tool', name, isError)

describe('Run 이 마지막으로 낸 결과', () => {
  it('보고한 적이 없거나 실패한 보고뿐이면 없다', () => {
    expect(lastReport(lines(me, tool('Bash'), tool('run_done', true), ai))).toBeNull()
  })
  it('보고 뒤에 내 말이 있으면 지난 결과다', () => {
    expect(lastReport(lines(me, tool('mcp__tting-task-manager__run_done'), ai))).toMatchObject({ seq: 2, draft: false, past: false })
    expect(lastReport(lines(me, tool('run_done'), ai, me, tool('Bash')))).toMatchObject({ seq: 2, past: true })
  })
  it('초안은 그것을 낸 차례에만 지금 것이다', () => {
    expect(lastReport(lines(me, tool('run_draft'), tool('run_done')))).toMatchObject({ seq: 3, draft: true })
    expect(lastReport(lines(me, tool('run_draft'), me, tool('run_done')))).toMatchObject({ seq: 4, draft: false })
  })
  it('답 없이 새로 시켰으면 새 답이 아니라 보고한 자리에 붙는다', () => {
    const blocks = blocksOf(lines(me, tool('run_done'), me, ai))
    expect([...cardSlots(blocks, [{ id: 'r', seq: 2 }]).keys()]).toEqual([1])
  })
})

it('마크다운 요약의 첫 줄이 한 줄 제목이 된다', () => {
  expect(firstLine('\n## **두 가지** 안을 [여기](https://a.test)에 `A` 로\n\n- 하나')).toBe('두 가지 안을 여기에 A 로')
  expect(firstLine('- 첫 항목')).toBe('첫 항목')
  expect(firstLine('')).toBe('')
})
