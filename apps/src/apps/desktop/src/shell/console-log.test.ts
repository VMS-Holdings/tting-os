import { describe, expect, it } from 'vitest'
import { type LogRun, trim } from './console-log'

const run = (id: number, n: number): LogRun => ({
  id,
  command: `c${id}`,
  at: '',
  lines: Array.from({ length: n }, (_, i) => ({ stream: 'out' as const, text: `${id}.${i}` })),
  running: false,
  code: 0,
  cancelled: false,
})
const shape = (runs: LogRun[]) => runs.map((r) => [r.id, r.lines.length, r.lines[0]?.text])

describe('콘솔 기록의 한도', () => {
  it('한도 안이면 그대로 둔다', () => {
    const runs = [run(1, 3), run(2, 2)]
    expect(trim(runs, 5)).toEqual({ runs, trimmed: false })
  })
  it('오래된 줄부터 지우고, 다 지워진 명령은 뺀다', () => {
    expect(shape(trim([run(1, 3), run(2, 4), run(3, 2)], 5).runs)).toEqual([
      [2, 3, '2.1'],
      [3, 2, '3.0'],
    ])
    expect(shape(trim([run(1, 3), run(2, 2)], 2).runs)).toEqual([[2, 2, '2.0']])
  })
  it('마지막 명령은 혼자 한도를 넘어도 남는다', () => {
    expect(shape(trim([run(1, 1), run(2, 9)], 4).runs)).toEqual([[2, 4, '2.5']])
    expect(shape(trim([run(1, 4), run(2, 0)], 0).runs)).toEqual([[2, 0, undefined]])
  })
  it('출력이 없는 명령도 한도 안이면 남는다', () => {
    expect(shape(trim([run(1, 0), run(2, 3), run(3, 2)], 5).runs)).toHaveLength(3)
  })
})
