import { describe, expect, it } from 'vitest'
import type { Message } from '../../api-types'
import { blocksOf, cardSlots, firstLine, FRONT, lastReport, resultPlace, seqAt } from './blocks'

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

describe('결과가 나온 자리', () => {
  type Row = [tool: string | null, where: 'window' | 'before_window' | 'failed_only', after: 'nothing' | 'answer' | 'user' | 'user_then_answer', seq: number, past: boolean]
  // pairwise: 보고 도구 × 있는 곳 × 그 뒤의 말. 기록은 1 내 말 · 2 보고 · 3~ 그 뒤
  it.each<Row>([
    ['run_done', 'window', 'nothing', 2, false],
    ['run_done', 'before_window', 'answer', FRONT, true],
    ['run_done', 'failed_only', 'user', 2, true],
    ['run_draft', 'window', 'answer', 2, false],
    ['run_draft', 'before_window', 'user_then_answer', FRONT, true],
    ['run_draft', 'failed_only', 'nothing', 2, false],
    ['run_ask', 'window', 'user', 2, true],
    ['run_ask', 'failed_only', 'answer', 2, false],
    [null, 'window', 'user_then_answer', FRONT, false],
    [null, 'before_window', 'user', FRONT, true],
    ['run_done', 'failed_only', 'user_then_answer', 2, true],
    ['run_draft', 'window', 'user', 2, true],
    ['run_ask', 'window', 'user_then_answer', 2, true],
    [null, 'window', 'answer', FRONT, false],
  ])('%s · %s · %s', (name, where, after, seq, past) => {
    const rest = { nothing: [], answer: [ai], user: [me], user_then_answer: [me, ai] }[after]
    const all = lines(me, name ? tool(name, where === 'failed_only') : tool('Bash'), ai, ...rest)
    expect(resultPlace(where === 'before_window' ? all.slice(2) : all)).toEqual({ seq, past })
  })

  it('질문만 한 단계도 결과다', () => {
    expect(lastReport(lines(me, tool('mcp__tting-task-manager__run_ask'), ai, me))).toMatchObject({ seq: 2, past: true })
  })
  it('기록이 없으면 지난 결과가 아니다', () => {
    expect(resultPlace([])).toEqual({ seq: FRONT, past: false })
  })
  it('앞줄이 잘린 기록에 실패로 적힌 보고만 남았으면 그 자리다: 새 결과를 지난 것으로 접지 않는다', () => {
    const all = lines(me, tool('run_done'), me, tool('run_done', true), ai)
    expect(resultPlace(all)).toEqual({ seq: 2, past: true })
    expect(resultPlace(all.slice(2))).toEqual({ seq: 4, past: false })
  })
  it('맨 앞 자리는 첫 말보다 위다', () => {
    expect([...cardSlots(blocksOf(lines(me, ai)), [{ id: 'r', seq: FRONT }]).keys()]).toEqual([-1])
  })
  it('서브에이전트 안의 단계는 그 묶음 아래에 둔다', () => {
    const all = lines(me, tool('Agent'), tool('run_done'), me, tool('Bash'))
    ;(all[2]!.meta.tool as Record<string, unknown>).parent = 't2'
    expect([...cardSlots(blocksOf(all), [{ id: 'r', seq: 3 }]).keys()]).toEqual([1])
  })
})

describe('순번을 모르는 결과물의 자리', () => {
  const at = (n: number) => `2026-12-21T09:0${n}:30Z`
  it('만든 뒤에 내 말이 없으면 맨 끝, 있으면 만든 때의 덩이 아래', () => {
    const all = lines(me, tool('Bash'), ai, me, ai)
    expect(seqAt(all.slice(0, 3), at(2))).toBeNull()
    expect(seqAt(all, at(4))).toBeNull()
    expect(seqAt(all, at(2))).toBe(2)
    const slot = (n: number) => [...cardSlots(blocksOf(all), [{ id: 'f', seq: seqAt(all, at(n)) }]).keys()]
    expect([slot(2), slot(3), slot(4)]).toEqual([[2], [2], [4]])
  })
  it('받아 온 기록보다 먼저 만들었으면 맨 앞', () => {
    expect(seqAt(lines(me, ai), '2026-12-21T08:00:00.123456+00:00')).toBe(FRONT)
  })
})

describe('자리의 속성', () => {
  const KINDS = [me, ai, tool('Bash'), tool('run_done'), tool('run_ask'), tool('run_draft', true)]
  const logs = Array.from({ length: 300 }, (_, i) => {
    let s = i + 1
    const d = (n: number) => ((s = (s * 1103515245 + 12345) % 2147483648), Math.floor((s / 2147483648) * n))
    return lines(me, ...Array.from({ length: d(14) }, () => KINDS[d(KINDS.length)]!))
  })
  const slotOf = (all: Message[], seq: number | null) => [...cardSlots(blocksOf(all), [{ id: 'r', seq }]).keys()]

  it('불변식: 카드는 꼭 한 자리에 있고 기록 밖으로 나가지 않는다', () => {
    for (const all of logs)
      for (const at of [null, FRONT, ...all.map((m) => m.seq)]) {
        const [i, ...more] = slotOf(all, at)
        expect(more).toEqual([])
        expect(i).toBeGreaterThanOrEqual(at === FRONT ? -1 : 0)
        expect(i).toBeLessThan(blocksOf(all).length)
      }
  })
  it('불변식: 지난 결과는 보고 뒤에 한 내 말보다 위에 있고, 말이 더 늘어도 그 자리다', () => {
    for (const all of logs) {
      const { seq, past } = resultPlace(all)
      if (!past) continue
      const [i] = slotOf(all, seq)
      const next = blocksOf(all).findIndex((b) => b.kind === 'msg' && b.m.role === 'user' && b.m.seq > seq)
      expect(i).toBeLessThan(next)
      const at = all.length
      const more = [...all, { ...all[0]!, seq: at + 1 }, { ...all[0]!, seq: at + 2, role: 'assistant' }]
      expect(resultPlace(more)).toEqual({ seq, past })
      expect(slotOf(more, seq)).toEqual([i])
    }
  })
  it('멱등: 앞줄이 잘려 보고가 빠지면 몇 줄이 잘리든 맨 앞이다', () => {
    for (const all of logs) {
      const { seq } = resultPlace(all)
      // 실패로 적힌 보고가 뒤에 남은 기록은 아래 시험이 본다
      const last = all.findLast((m) => m.role === 'tool' && /run_(done|ask|draft)$/.test((m.meta.tool as { name: string }).name))
      if (last && last.seq !== seq) continue
      for (let n = seq; seq && n < all.length; n++) {
        const cut = resultPlace(all.slice(n))
        expect(cut).toEqual({ seq: FRONT, past: true })
        expect(slotOf(all.slice(n), cut.seq)).toEqual([-1])
      }
    }
  })
})
