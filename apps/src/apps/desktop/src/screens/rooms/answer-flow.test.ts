import { describe, expect, it } from 'vitest'
import { flowMore, flowOver, flowShown, NO_FLOW } from './answer-flow'

describe('흘러나오는 답 글', () => {
  const before = { items: ['asked'] }
  const after = { items: ['asked', 'answered'] }

  it('오는 대로 이어 붙인다', () => {
    const f = flowMore(flowMore(NO_FLOW, 'On it. '), 'I will post it.')
    expect(flowShown(f, before)).toBe('On it. I will post it.')
  })

  it('답이 끝나도 기록을 다시 읽을 때까지 그대로 둔다', () => {
    const f = flowOver(flowMore(NO_FLOW, 'On it.'), before)
    expect(flowShown(f, before)).toBe('On it.')
    expect(flowShown(f, after)).toBe('')
  })

  it('기록을 아직 못 받았을 때 끝난 답도 기록이 오면 내린다', () => {
    const f = flowOver(flowMore(NO_FLOW, 'On it.'), undefined)
    expect(flowShown(f, undefined)).toBe('On it.')
    expect(flowShown(f, before)).toBe('')
  })

  it('끝난 글 뒤에 온 글은 새 답이다', () => {
    const f = flowMore(flowOver(flowMore(NO_FLOW, 'First.'), before), 'Second.')
    expect(f.over).toBe(false)
    expect(flowShown(f, before)).toBe('Second.')
    expect(flowShown(f, after)).toBe('Second.')
  })

  it('글 없이 끝난 답은 남기지 않는다', () => {
    expect(flowOver(NO_FLOW, before)).toBe(NO_FLOW)
  })
})
