import { describe, expect, it } from 'vitest'
import { flowCut, flowMore, flowOver, flowShown, flowWritten, NO_FLOW } from './answer-flow'

describe('흘러나오는 답 글', () => {
  const before = { items: ['asked'] }
  const after = { items: ['asked', 'answered'] }

  it('오는 대로 이어 붙인다', () => {
    const f = flowMore(flowMore(NO_FLOW, 'On it. ', 3), 'I will post it.', 9)
    expect(flowShown(f, before, [])).toBe('On it. I will post it.')
    expect(f.from).toBe(3)
  })

  it('답이 끝나도 기록을 다시 읽을 때까지 그대로 둔다', () => {
    const f = flowOver(flowMore(NO_FLOW, 'On it.', 3), before)
    expect(flowShown(f, before, [])).toBe('On it.')
    expect(flowShown(f, after, ['On it.'])).toBe('')
  })

  it('기록을 아직 못 받았을 때 끝난 답도 기록이 오면 내린다', () => {
    const f = flowOver(flowMore(NO_FLOW, 'On it.', -1), undefined)
    expect(flowShown(f, undefined, [])).toBe('On it.')
    expect(flowShown(f, before, [])).toBe('')
  })

  it('끝난 글 뒤에 온 글은 새 답이다', () => {
    const f = flowMore(flowOver(flowMore(NO_FLOW, 'First.', 3), before), 'Second.', 5)
    expect(f).toMatchObject({ over: false, parts: [], from: 5 })
    expect(flowShown(f, before, [])).toBe('Second.')
    expect(flowShown(f, after, [])).toBe('Second.')
  })

  it('글 없이 끝난 답은 남기지 않는다', () => {
    expect(flowOver(NO_FLOW, before)).toBe(NO_FLOW)
  })
})

describe('답 도중에 기록된 문단', () => {
  const data = { items: [] }
  const alpha = 'Alpha shipped 412 containers.'
  const beta = 'Beta picked 97 crates.'
  /** 문단을 쓰고 도구를 쓴 뒤 다음 문단을 쓰는 중 */
  const mid = flowMore(flowCut(flowMore(NO_FLOW, alpha, 3)), 'Beta picked', 3)

  it('도구를 쓰기 전의 글은 기록을 읽을 때까지 그대로 보인다', () => {
    expect(flowShown(flowCut(flowMore(NO_FLOW, alpha, 3)), data, [])).toBe(alpha)
    expect(flowShown(mid, data, [])).toBe(`${alpha}Beta picked`)
  })

  it('기록에 보이면 그 문단을 빼고 쓰고 있는 글만 둔다', () => {
    expect(flowShown(mid, data, [alpha])).toBe('Beta picked')
    expect(flowShown(flowCut(flowMore(NO_FLOW, alpha, 3)), data, [`${alpha}\n`])).toBe('')
  })

  it('도중에 열어 뒷부분만 받은 문단도 기록의 끝과 같으면 뺀다', () => {
    const f = flowMore(flowCut(flowMore(NO_FLOW, '412 containers.', 3)), beta, 3)
    expect(flowShown(f, data, [alpha])).toBe(beta)
  })

  it('기록에 없는 문단은 남긴다 (답이 끝나야 한꺼번에 기록하는 엔진)', () => {
    const f = flowMore(flowCut(mid), 'Gamma lent', 3)
    expect(flowShown(f, data, [])).toBe(`${alpha}Beta pickedGamma lent`)
    expect(flowShown(flowOver(f, data), { items: [] }, [`${alpha}Beta pickedGamma lent books.`])).toBe('')
  })

  it('도구 없이 이어 쓴 문단도 기록된 만큼 뺀다', () => {
    const f = flowMore(NO_FLOW, `${alpha}\n\n${beta}\n\nGamma lent`, 3)
    expect(flowShown(f, data, [alpha, beta])).toBe('Gamma lent')
    expect(flowShown(f, data, [beta])).toBe(`${alpha}\n\n${beta}\n\nGamma lent`)
  })

  it('같은 글을 두 번 쓴 답은 기록된 수만큼만 뺀다', () => {
    const f = flowMore(flowCut(flowMore(flowCut(flowMore(NO_FLOW, 'Checking.', 3)), 'Checking.', 3)), 'Done', 3)
    expect(flowShown(f, data, ['Checking.'])).toBe('Checking.Done')
    expect(flowShown(f, data, ['Checking.', 'Checking.'])).toBe('Done')
  })

  it('글이 없는 도구 시작은 끊지 않는다', () => {
    expect(flowCut(NO_FLOW)).toBe(NO_FLOW)
    const f = flowCut(flowMore(NO_FLOW, alpha, 3))
    expect(flowCut(f)).toBe(f)
  })

  it('이 답이 시작된 뒤의 답 기록만 견준다', () => {
    const rows = [
      { role: 'assistant', seq: 3, text: alpha },
      { role: 'user', seq: 4, text: alpha },
      { role: 'tool', seq: 5, text: 'Read' },
      { role: 'assistant', seq: 6, text: alpha },
      { role: 'assistant', seq: 7, text: null },
    ]
    expect(flowWritten(mid, rows)).toEqual([alpha])
    expect(flowWritten(NO_FLOW, rows)).toEqual([])
  })
})
